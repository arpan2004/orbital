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

/// Optional parameters of `POST /api/v1/screenings`; omitted fields use defaults.
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
pub struct ScreeningRunRequest {
    pub start_utc: Option<DateTime<Utc>>,
    pub end_utc: Option<DateTime<Utc>>,
    pub step_seconds: Option<i64>,
    pub threshold_km: Option<f64>,
}

/// Metadata for one completed screening run.
#[derive(Debug, Clone, Serialize)]
pub struct ScreeningRunResponse {
    pub id: i64,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub window_start: DateTime<Utc>,
    pub window_end: DateTime<Utc>,
    pub step_seconds: i64,
    pub threshold_km: f64,
    pub algorithm_version: String,
    pub frame: FrameName,
    pub source: String,
    pub objects_screened: i64,
    pub pairs_evaluated: i64,
    pub candidates_found: i64,
    pub status: String,
    pub duration_ms: Option<i64>,
    pub events_truncated: bool,
    pub error_summary: Option<String>,
}

/// One candidate close approach from a screening run. Not a collision probability.
#[derive(Debug, Clone, Serialize)]
pub struct ConjunctionEventResponse {
    pub id: i64,
    pub screening_run_id: i64,
    pub catalog_id_a: u64,
    pub name_a: String,
    pub catalog_id_b: u64,
    pub name_b: String,
    pub time_of_closest_approach: DateTime<Utc>,
    pub min_separation_km: f64,
    pub relative_velocity_km_s: f64,
    pub element_epoch_a: DateTime<Utc>,
    pub element_epoch_b: DateTime<Utc>,
    pub threshold_km: f64,
    pub algorithm_version: String,
    /// True when both objects share one GP element set (e.g. docked spacecraft).
    pub shared_elements: bool,
}
