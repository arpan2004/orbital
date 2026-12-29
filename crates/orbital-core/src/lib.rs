//! Domain types. No HTTP, database or network code belongs here.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// NORAD catalog number. Deliberately not limited to five digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(transparent)]
pub struct CatalogId(pub u64);

/// Reference frame of a state vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    /// True Equator, Mean Equinox: the frame SGP4 outputs.
    Teme,
    /// Earth-fixed: what a globe needs. Requires an explicit transformation.
    Ecef,
}

/// Position and velocity of one object at one instant.
#[derive(Debug, Clone, PartialEq)]
pub struct StateVector {
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
    pub frame: Frame,
    /// Time the state is valid for.
    pub time: DateTime<Utc>,
    /// Epoch of the orbital elements it was derived from.
    pub element_epoch: DateTime<Utc>,
}
