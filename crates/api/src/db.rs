//! Database reads and writes for catalog objects and GP element history.
//!
//! Element history is append-only: an older epoch never replaces a newer one.

use chrono::{DateTime, Utc};
use common::{LatestElementsResponse, ObjectSummary};
use ingestion::gp::GpRecord;
use serde_json::Value;
use sqlx::{FromRow, PgPool, types::Json};
use thiserror::Error;

const SOURCE: &str = "celestrak";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("catalog ID {0} is outside the supported range")]
    CatalogIdOutOfRange(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOutcome {
    Inserted,
    IgnoredOlder,
    AlreadyCurrent,
}

#[derive(FromRow)]
struct ObjectRow {
    catalog_id: i64,
    name: String,
    object_type: Option<String>,
    source: String,
}

impl TryFrom<ObjectRow> for ObjectSummary {
    type Error = StoreError;

    fn try_from(row: ObjectRow) -> Result<Self, Self::Error> {
        Ok(Self {
            catalog_id: u64::try_from(row.catalog_id)
                .map_err(|_| StoreError::CatalogIdOutOfRange(row.catalog_id.to_string()))?,
            name: row.name,
            object_type: row.object_type,
            source: row.source,
        })
    }
}

#[derive(FromRow)]
struct ElementRow {
    catalog_id: i64,
    epoch_utc: DateTime<Utc>,
    retrieved_at: DateTime<Utc>,
    source: String,
    elements: Json<Value>,
}

impl TryFrom<ElementRow> for LatestElementsResponse {
    type Error = StoreError;

    fn try_from(row: ElementRow) -> Result<Self, Self::Error> {
        Ok(Self {
            catalog_id: u64::try_from(row.catalog_id)
                .map_err(|_| StoreError::CatalogIdOutOfRange(row.catalog_id.to_string()))?,
            epoch_utc: row.epoch_utc,
            retrieved_at: row.retrieved_at,
            source: row.source,
            elements: row.elements.0,
        })
    }
}

/// Insert one validated GP record, keeping prior epoch rows intact.
pub async fn store_gp_record(pool: &PgPool, record: &GpRecord) -> Result<StoreOutcome, StoreError> {
    let catalog_id = i64::try_from(record.catalog_id.0)
        .map_err(|_| StoreError::CatalogIdOutOfRange(record.catalog_id.0.to_string()))?;

    let object_id: i64 = sqlx::query_scalar(
        "INSERT INTO objects (catalog_id, name, object_type, source) \
         VALUES ($1, $2, NULL, $3) \
         ON CONFLICT (catalog_id) DO UPDATE SET name = EXCLUDED.name \
         RETURNING id",
    )
    .bind(catalog_id)
    .bind(&record.object_name)
    .bind(SOURCE)
    .fetch_one(pool)
    .await?;

    let latest_epoch: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT MAX(epoch) FROM orbital_elements WHERE object_id = $1 AND source = $2",
    )
    .bind(object_id)
    .bind(SOURCE)
    .fetch_one(pool)
    .await?;
    if latest_epoch.is_some_and(|latest| record.epoch_utc <= latest) {
        return Ok(StoreOutcome::IgnoredOlder);
    }

    let result = sqlx::query(
        "INSERT INTO orbital_elements (object_id, epoch, source, elements) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (object_id, epoch, source) DO NOTHING",
    )
    .bind(object_id)
    .bind(record.epoch_utc)
    .bind(SOURCE)
    .bind(Json(record))
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        Ok(StoreOutcome::AlreadyCurrent)
    } else {
        Ok(StoreOutcome::Inserted)
    }
}

pub async fn list_objects(pool: &PgPool) -> Result<Vec<ObjectSummary>, StoreError> {
    let rows = sqlx::query_as::<_, ObjectRow>(
        "SELECT catalog_id, name, object_type, source FROM objects ORDER BY catalog_id",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(ObjectSummary::try_from).collect()
}

pub async fn latest_elements(
    pool: &PgPool,
    catalog_id: u64,
) -> Result<Option<LatestElementsResponse>, StoreError> {
    let id = i64::try_from(catalog_id)
        .map_err(|_| StoreError::CatalogIdOutOfRange(catalog_id.to_string()))?;
    let row = sqlx::query_as::<_, ElementRow>(
        "SELECT o.catalog_id, e.epoch AS epoch_utc, e.retrieved_at, e.source, e.elements \
         FROM orbital_elements e \
         JOIN objects o ON o.id = e.object_id \
         WHERE o.catalog_id = $1 \
         ORDER BY e.epoch DESC \
         LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    row.map(LatestElementsResponse::try_from).transpose()
}

/// Load the newest stored GP record as typed elements for propagation.
pub async fn latest_gp_record(
    pool: &PgPool,
    catalog_id: u64,
) -> Result<Option<GpRecord>, StoreError> {
    let id = i64::try_from(catalog_id)
        .map_err(|_| StoreError::CatalogIdOutOfRange(catalog_id.to_string()))?;
    let row: Option<(Json<GpRecord>,)> = sqlx::query_as(
        "SELECT e.elements FROM orbital_elements e \
         JOIN objects o ON o.id = e.object_id \
         WHERE o.catalog_id = $1 \
         ORDER BY e.epoch DESC \
         LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(elements,)| elements.0))
}
