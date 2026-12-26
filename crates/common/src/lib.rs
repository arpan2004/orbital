//! Small types shared across crates. Keep this from becoming a catch-all.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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

/// Reference frame requested for API state/trajectory responses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameName {
    #[default]
    Teme,
    Ecef,
}

/// One predicted state at an instant, with element provenance and freshness.
#[derive(Debug, Clone, Serialize)]
pub struct StateResponse {
    pub catalog_id: u64,
    pub frame: FrameName,
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
    /// Instant the state is valid for (UTC, RFC 3339).
    pub time_utc: DateTime<Utc>,
    /// Epoch of the GP elements used (UTC, RFC 3339).
    pub element_epoch_utc: DateTime<Utc>,
    /// Age of the elements relative to the current time, in seconds.
    pub element_age_seconds: i64,
    /// Minutes between element epoch and propagation time.
    pub minutes_since_epoch: f64,
    pub source: String,
}

/// Sampled trajectory for one object.
#[derive(Debug, Serialize)]
pub struct TrajectoryResponse {
    pub catalog_id: u64,
    pub frame: FrameName,
    pub source: String,
    pub step_seconds: i64,
    pub samples: Vec<StateResponse>,
}
