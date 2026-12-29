//! Ingest CelesTrak GP elements into PostgreSQL.
//!
//! Usage: `cargo run -p api --bin ingest_gp [--csv <path> | --group <group> | --catnr <id>]`
//! With no arguments, fetches ISS GP data live (subject to the 2-hour policy).

use std::time::Duration;

use api::db::{self, StoreOutcome};
use chrono::Utc;
use ingestion::{
    client::{CelesTrakClient, MIN_DOWNLOAD_INTERVAL},
    gp::parse_gp_csv,
};
use orbital_core::CatalogId;
use sqlx::{PgPool, postgres::PgPoolOptions};

#[derive(Debug)]
enum Input {
    File(String),
    Catalog(CatalogId),
    Group(String),
}

fn parse_args() -> Result<Input, String> {
    let args: Vec<String> = std::env::args().collect();
    match args.as_slice() {
        [_] => Ok(Input::Catalog(CatalogId(25544))),
        [_, flag, value] if flag == "--csv" => Ok(Input::File(value.clone())),
        [_, flag, value] if flag == "--catnr" => {
            let id = value
                .parse::<u64>()
                .map_err(|_| format!("invalid catalog ID: {value}"))?;
            if id == 0 {
                return Err("catalog ID must be positive".into());
            }
            Ok(Input::Catalog(CatalogId(id)))
        }
        [_, flag, value] if flag == "--group" => Ok(Input::Group(value.clone())),
        _ => Err("usage: ingest_gp [--csv <path> | --group <group> | --catnr <id>]".into()),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let input = parse_args()?;

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;

    // Live downloads also honor the 2-hour interval across CLI restarts by
    // checking the timestamp of the last recorded live ingestion attempt.
    // Rejected attempts must not write a run row, or they would keep pushing
    // that timestamp forward.
    let provider = match &input {
        Input::File(_) => "csv",
        Input::Catalog(_) | Input::Group(_) => "celestrak",
    };
    let client = match &input {
        Input::File(_) => None,
        Input::Catalog(_) | Input::Group(_) => {
            check_download_interval(&pool).await?;
            Some(CelesTrakClient::new()?)
        }
    };
    let run_id: i64 =
        sqlx::query_scalar("INSERT INTO ingestion_runs (provider) VALUES ($1) RETURNING id")
            .bind(provider)
            .fetch_one(&pool)
            .await?;

    match ingest(&pool, &input, client.as_ref()).await {
        Ok((fetched, updated)) => {
            sqlx::query(
                "UPDATE ingestion_runs \
                 SET fetched = $2, accepted = $2, updated = $3, status = 'ok' \
                 WHERE id = $1",
            )
            .bind(run_id)
            .bind(i32::try_from(fetched)?)
            .bind(i32::try_from(updated)?)
            .execute(&pool)
            .await?;
            println!(
                "GP ingestion: {fetched} records, {updated} inserted, {} unchanged",
                fetched - updated
            );
            Ok(())
        }
        Err(err) => {
            let summary = err.to_string();
            sqlx::query(
                "UPDATE ingestion_runs SET status = 'error', error_summary = $2 WHERE id = $1",
            )
            .bind(run_id)
            .bind(summary)
            .execute(&pool)
            .await?;
            Err(err)
        }
    }
}

async fn ingest(
    pool: &PgPool,
    input: &Input,
    client: Option<&CelesTrakClient>,
) -> Result<(usize, usize), Box<dyn std::error::Error>> {
    let csv = match input {
        Input::File(path) => tokio::fs::read_to_string(path).await?,
        Input::Catalog(id) => {
            let client = client.ok_or("live GP client required")?;
            client.fetch_gp(*id).await?
        }
        Input::Group(group) => {
            let client = client.ok_or("live GP client required")?;
            client.fetch_gp_group(group).await?
        }
    };

    let records = parse_gp_csv(&csv)?;
    if records.is_empty() {
        return Err("no GP records in input".into());
    }

    let mut inserted = 0;
    for record in &records {
        if db::store_gp_record(pool, record).await? == StoreOutcome::Inserted {
            inserted += 1;
        }
    }
    Ok((records.len(), inserted))
}

async fn check_download_interval(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let last: Option<chrono::DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(started_at) FROM ingestion_runs WHERE provider = 'celestrak'",
    )
    .fetch_one(pool)
    .await?;
    if let Some(at) = last {
        let elapsed = (Utc::now() - at).to_std().unwrap_or(Duration::ZERO);
        let remaining = MIN_DOWNLOAD_INTERVAL.saturating_sub(elapsed);
        if !remaining.is_zero() {
            return Err(format!(
                "CelesTrak rate limit: retry in {}s (last ingestion run at {at})",
                remaining.as_secs()
            )
            .into());
        }
    }
    Ok(())
}
