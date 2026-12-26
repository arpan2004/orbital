//! Orbit propagation (Phase 2) and frame conversion.
//!
//! SGP4 produces TEME state vectors in km and km/s. We use AFSPC compatibility
//! mode (WGS72), matching CelesTrak GP/TLE element sets and the trusted
//! reference cases in `tests/reference.rs`. Use `frame::teme_to_ecef` for an
//! explicit, tested transformation before displaying Earth-fixed data.

use chrono::{DateTime, TimeZone, Utc};
use orbital_core::{CatalogId, Frame, StateVector};
use sgp4::{Constants, MinutesSinceEpoch};
use thiserror::Error;

pub mod frame;

pub use sgp4::{Classification, Elements};

#[derive(Debug, Error)]
pub enum PropagationError {
    #[error("no orbital elements for catalog object {0}")]
    UnknownObject(u64),
    #[error("invalid propagation window: {0}")]
    InvalidWindow(String),
    #[error("SGP4 failed: {0}")]
    Model(String),
}

/// Anything that can produce an object's state at a given time.
pub trait Propagator {
    fn propagate(
        &self,
        object: CatalogId,
        time: DateTime<Utc>,
    ) -> Result<StateVector, PropagationError>;
}

struct LoadedElements {
    epoch_utc: DateTime<Utc>,
    constants: Constants,
}

/// SGP4 propagator over a set of loaded element records.
///
/// `Constants` are precomputed once per object; propagation itself is cheap.
pub struct Sgp4Propagator {
    objects: std::collections::HashMap<CatalogId, LoadedElements>,
}

impl Sgp4Propagator {
    pub fn from_elements<I>(items: I) -> Result<Self, PropagationError>
    where
        I: IntoIterator<Item = (CatalogId, Elements)>,
    {
        let mut objects = std::collections::HashMap::new();
        for (catalog_id, elements) in items {
            let epoch_utc = Utc.from_utc_datetime(&elements.datetime);
            let constants =
                Constants::from_elements_afspc_compatibility_mode(&elements).map_err(|error| {
                    PropagationError::Model(format!("catalog {}: {error}", catalog_id.0))
                })?;
            objects.insert(
                catalog_id,
                LoadedElements {
                    epoch_utc,
                    constants,
                },
            );
        }
        Ok(Self { objects })
    }

    pub fn contains(&self, object: CatalogId) -> bool {
        self.objects.contains_key(&object)
    }

    /// Sample states from `start` through `end` at `step_seconds` intervals.
    pub fn sample_trajectory(
        &self,
        object: CatalogId,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        step_seconds: i64,
    ) -> Result<Vec<StateVector>, PropagationError> {
        if step_seconds <= 0 {
            return Err(PropagationError::InvalidWindow(
                "step_seconds must be positive".to_owned(),
            ));
        }
        if end < start {
            return Err(PropagationError::InvalidWindow(
                "end must not precede start".to_owned(),
            ));
        }
        let mut states = Vec::new();
        let mut time = start;
        loop {
            states.push(self.propagate(object, time)?);
            match time.checked_add_signed(chrono::Duration::seconds(step_seconds)) {
                Some(next) if next <= end => time = next,
                _ => break,
            }
        }
        Ok(states)
    }
}

impl Propagator for Sgp4Propagator {
    fn propagate(
        &self,
        object: CatalogId,
        time: DateTime<Utc>,
    ) -> Result<StateVector, PropagationError> {
        let loaded = self
            .objects
            .get(&object)
            .ok_or(PropagationError::UnknownObject(object.0))?;
        let minutes = (time - loaded.epoch_utc).num_milliseconds() as f64 / 60_000.0;
        let prediction = loaded
            .constants
            .propagate_afspc_compatibility_mode(MinutesSinceEpoch(minutes))
            .map_err(|error| PropagationError::Model(format!("catalog {}: {error}", object.0)))?;
        Ok(StateVector {
            position_km: prediction.position,
            velocity_km_s: prediction.velocity,
            frame: Frame::Teme,
            time,
            element_epoch: loaded.epoch_utc,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_object_returns_error() -> Result<(), Box<dyn std::error::Error>> {
        let propagator = Sgp4Propagator::from_elements([])?;
        let time = Utc.timestamp_opt(0, 0).single().ok_or("invalid date")?;
        let err = match propagator.propagate(CatalogId(25544), time) {
            Ok(_) => panic!("unknown object must fail"),
            Err(err) => err,
        };
        assert!(matches!(err, PropagationError::UnknownObject(25544)));
        Ok(())
    }

    #[test]
    fn trajectory_rejects_invalid_windows() -> Result<(), Box<dyn std::error::Error>> {
        let propagator = Sgp4Propagator::from_elements([])?;
        let start = Utc.timestamp_opt(0, 0).single().ok_or("invalid date")?;
        let err = match propagator.sample_trajectory(CatalogId(5), start, start, 0) {
            Ok(_) => panic!("zero step must fail"),
            Err(err) => err,
        };
        assert!(matches!(err, PropagationError::InvalidWindow(_)));
        let err = match propagator.sample_trajectory(
            CatalogId(5),
            start,
            start - chrono::Duration::seconds(1),
            60,
        ) {
            Ok(_) => panic!("reversed window must fail"),
            Err(err) => err,
        };
        assert!(matches!(err, PropagationError::InvalidWindow(_)));
        Ok(())
    }
}
