//! Integration test for GP element storage. Requires the local PostGIS DB
//! (`DATABASE_URL` from `.env`); skipped when no database is configured.

use api::db::{self, StoreOutcome};
use ingestion::gp::parse_gp_csv;
use sqlx::postgres::PgPoolOptions;

const ISS_CSV: &str = include_str!("../../ingestion/tests/fixtures/iss_gp.csv");

#[tokio::test]
async fn element_history_never_overwrites_with_older_data() -> Result<(), Box<dyn std::error::Error>>
{
    dotenvy::dotenv().ok();
    let Ok(url) = std::env::var("DATABASE_URL") else {
        return Ok(());
    };
    let pool = PgPoolOptions::new().connect(&url).await?;

    let mut records = parse_gp_csv(ISS_CSV)?;
    let record = records.remove(0);
    let first = db::store_gp_record(&pool, &record).await?;
    assert!(matches!(
        first,
        StoreOutcome::Inserted | StoreOutcome::IgnoredOlder
    ));

    let repeat = db::store_gp_record(&pool, &record).await?;
    assert_eq!(repeat, StoreOutcome::IgnoredOlder);

    let mut older = record.clone();
    older.epoch_utc = record.epoch_utc - chrono::Duration::hours(1);
    let stale = db::store_gp_record(&pool, &older).await?;
    assert_eq!(stale, StoreOutcome::IgnoredOlder);

    let latest = db::latest_elements(&pool, record.catalog_id.0)
        .await?
        .ok_or("ISS elements should be stored")?;
    assert_eq!(latest.epoch_utc, record.epoch_utc);
    assert_eq!(latest.elements["mean_motion_rev_day"], 15.50006571);
    assert_eq!(latest.source, "celestrak");
    Ok(())
}
