//! Small types shared across crates. Keep this from becoming a catch-all.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// Response body for `GET /health`.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub database: &'static str,
}

/// One cataloged object, as returned by `GET /api/v1/objects`.
#[derive(Debug, Serialize)]
pub struct ObjectSummary {
    pub catalog_id: u64,
    pub name: String,
    pub object_type: Option<String>,
    pub source: String,
}

/// Newest stored GP elements for one object, with provenance and freshness.
#[derive(Debug, Serialize)]
pub struct LatestElementsResponse {
    pub catalog_id: u64,
    pub epoch_utc: DateTime<Utc>,
    pub retrieved_at: DateTime<Utc>,
    pub source: String,
    /// Original OMM/GP record stored as JSONB; numeric field names carry units.
    pub elements: serde_json::Value,
}
