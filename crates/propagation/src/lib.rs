//! Orbit propagation. The SGP4 implementation is the Phase 2 exercise.

use chrono::{DateTime, Utc};
use orbital_core::{CatalogId, StateVector};

/// Orbital element record in OMM form, as provided by the `sgp4` crate.
pub use sgp4::Elements;

#[derive(Debug, thiserror::Error)]
pub enum PropagationError {
    #[error("no orbital elements for catalog object {0}")]
    UnknownObject(u64),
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
