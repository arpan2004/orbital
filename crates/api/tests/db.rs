//! Integration test for GP element storage. Requires the local PostGIS DB
//! (`DATABASE_URL` from `.env`); skipped when no database is configured.

use api::db::{self, StoreOutcome};
use ingestion::gp::parse_gp_csv;
use orbital_core::CatalogId;
use sqlx::postgres::PgPoolOptions;

const ISS_CSV: &str = include_str!("../../ingestion/tests/fixtures/iss_gp.csv");
/// Synthetic ID so the test never conflicts with live-ingested objects.
const TEST_CATALOG_ID: u64 = 999_999;

async fn cleanup(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM orbital_elements WHERE object_id IN \
         (SELECT id FROM objects WHERE catalog_id = $1)",
    )
    .bind(TEST_CATALOG_ID as i64)
    .execute(pool)
    .await?;
    sqlx::query("DELETE FROM objects WHERE catalog_id = $1")
        .bind(TEST_CATALOG_ID as i64)
        .execute(pool)
        .await?;
    Ok(())
}

#[tokio::test]
async fn element_history_never_overwrites_with_older_data() -> Result<(), Box<dyn std::error::Error>>
{
    dotenvy::dotenv().ok();
    let Ok(url) = std::env::var("DATABASE_URL") else {
        return Ok(());
    };
    let pool = PgPoolOptions::new().connect(&url).await?;
    cleanup(&pool).await?;

    let mut records = parse_gp_csv(ISS_CSV)?;
    let mut record = records.remove(0);
    record.catalog_id = CatalogId(TEST_CATALOG_ID);
    let first = db::store_gp_record(&pool, &record).await?;
    assert_eq!(first, StoreOutcome::Inserted);

    let repeat = db::store_gp_record(&pool, &record).await?;
    assert_eq!(repeat, StoreOutcome::IgnoredOlder);

    let mut newer = record.clone();
    newer.epoch_utc = record.epoch_utc + chrono::Duration::hours(1);
    newer.mean_motion_rev_day = 15.6;
    assert_eq!(
        db::store_gp_record(&pool, &newer).await?,
        StoreOutcome::Inserted
    );

    let stale = db::store_gp_record(&pool, &record).await?;
    assert_eq!(stale, StoreOutcome::IgnoredOlder);

    let latest = db::latest_elements(&pool, TEST_CATALOG_ID)
        .await?
        .ok_or("test elements should be stored")?;
    assert_eq!(latest.epoch_utc, newer.epoch_utc);
    assert_eq!(latest.elements["mean_motion_rev_day"], 15.6);
    assert_eq!(latest.source, "celestrak");
    cleanup(&pool).await?;
    Ok(())
}
