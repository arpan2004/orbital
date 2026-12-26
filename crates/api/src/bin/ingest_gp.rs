//! Ingest CelesTrak GP elements into PostgreSQL.
//!
//! Usage: `cargo run -p api --bin ingest_gp [--csv <saved-response.csv>]`
//! Without `--csv`, fetches ISS GP data live (subject to the 2-hour policy).

use api::db::{self, StoreOutcome};
use ingestion::{client::CelesTrakClient, gp::parse_gp_csv};
use orbital_core::CatalogId;
use sqlx::{PgPool, postgres::PgPoolOptions};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    let args: Vec<String> = std::env::args().collect();
    let csv = match args.as_slice() {
        [_, flag, path] if flag == "--csv" => tokio::fs::read_to_string(path).await?,
        [_] => CelesTrakClient::new()?.fetch_gp(CatalogId(25544)).await?,
        _ => return Err("usage: ingest_gp [--csv <path>]".into()),
    };
    let records = parse_gp_csv(&csv)?;
    if records.is_empty() {
        return Err("no GP records in input".into());
    }

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&std::env::var("DATABASE_URL")?)
        .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;

    let mut inserted = 0;
    let mut unchanged = 0;
    for record in &records {
        match db::store_gp_record(&pool, record).await? {
            StoreOutcome::Inserted => inserted += 1,
            StoreOutcome::IgnoredOlder | StoreOutcome::AlreadyCurrent => unchanged += 1,
        }
    }
    record_run(&pool, records.len(), inserted).await?;
    println!(
        "GP ingestion: {} records, {inserted} inserted, {unchanged} unchanged",
        records.len()
    );
    Ok(())
}

async fn record_run(
    pool: &PgPool,
    fetched: usize,
    updated: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let fetched = i32::try_from(fetched)?;
    let updated = i32::try_from(updated)?;
    sqlx::query(
        "INSERT INTO ingestion_runs (provider, fetched, accepted, rejected, updated, status) \
         VALUES ('celestrak', $1, $2, $3, $4, 'ok')",
    )
    .bind(fetched)
    .bind(fetched)
    .bind(0)
    .bind(updated)
    .execute(pool)
    .await?;
    Ok(())
}
