//! Propagation service: load stored GP elements and produce state/trajectory DTOs.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use common::{FrameName, StateResponse, TrajectoryResponse};
use ingestion::gp::GpRecord;
use orbital_core::{CatalogId, Frame, StateVector};
use propagation::{
    Classification, Elements, Propagator, Sgp4Propagator,
    frame::{FrameError, convert_to_frame},
};
use sqlx::PgPool;
use thiserror::Error;

use crate::db::{self, StoreError};

pub const MAX_TRAJECTORY_SAMPLES: usize = 1_000;
const SOURCE: &str = "celestrak";

#[derive(Debug, Error)]
pub enum OrbitError {
    #[error("no GP elements for catalog object {0}")]
    UnknownObject(u64),
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("propagation failed: {0}")]
    Propagation(#[from] propagation::PropagationError),
    #[error("frame conversion failed: {0}")]
    Frame(#[from] FrameError),
    #[error("database error: {0}")]
    Database(#[from] StoreError),
}

impl OrbitError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::UnknownObject(_) => StatusCode::NOT_FOUND,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Frame(_) => StatusCode::BAD_REQUEST,
            Self::Propagation(propagation::PropagationError::InvalidWindow(_)) => {
                StatusCode::BAD_REQUEST
            }
            Self::Propagation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

fn frame_of(name: FrameName) -> Frame {
    match name {
        FrameName::Teme => Frame::Teme,
        FrameName::Ecef => Frame::Ecef,
    }
}

fn frame_name(frame: Frame) -> FrameName {
    match frame {
        Frame::Teme => FrameName::Teme,
        Frame::Ecef => FrameName::Ecef,
    }
}

pub(crate) fn elements_from_record(record: &GpRecord) -> Result<Elements, OrbitError> {
    let classification = match record.classification_type.as_str() {
        "U" => Classification::Unclassified,
        "C" => Classification::Classified,
        "S" => Classification::Secret,
        other => {
            return Err(OrbitError::BadRequest(format!(
                "unsupported classification type {other}"
            )));
        }
    };
    Ok(Elements {
        object_name: Some(record.object_name.clone()),
        international_designator: Some(record.object_id.clone()),
        norad_id: record.catalog_id.0,
        classification,
        datetime: record.epoch_utc.naive_utc(),
        mean_motion_dot: record.mean_motion_dot_rev_day2,
        mean_motion_ddot: record.mean_motion_ddot_rev_day3,
        drag_term: record.bstar,
        element_set_number: record.element_set_no,
        inclination: record.inclination_deg,
        right_ascension: record.ra_of_asc_node_deg,
        eccentricity: record.eccentricity,
        argument_of_perigee: record.arg_of_pericenter_deg,
        mean_anomaly: record.mean_anomaly_deg,
        mean_motion: record.mean_motion_rev_day,
        revolution_number: record.rev_at_epoch,
        ephemeris_type: record.ephemeris_type,
    })
}

async fn propagator_for(pool: &PgPool, catalog_id: u64) -> Result<Sgp4Propagator, OrbitError> {
    let record = db::latest_gp_record(pool, catalog_id)
        .await?
        .ok_or(OrbitError::UnknownObject(catalog_id))?;
    let elements = elements_from_record(&record)?;
    Ok(Sgp4Propagator::from_elements([(
        CatalogId(catalog_id),
        elements,
    )])?)
}

fn state_response(state: StateVector, catalog_id: u64, source: &str) -> StateResponse {
    let minutes_since_epoch =
        (state.time - state.element_epoch).num_milliseconds() as f64 / 60_000.0;
    let element_age_seconds = (Utc::now() - state.element_epoch).num_seconds().max(0);
    StateResponse {
        catalog_id,
        frame: frame_name(state.frame),
        position_km: state.position_km,
        velocity_km_s: state.velocity_km_s,
        time_utc: state.time,
        element_epoch_utc: state.element_epoch,
        element_age_seconds,
        minutes_since_epoch,
        source: source.to_owned(),
    }
}

pub async fn get_state(
    pool: &PgPool,
    catalog_id: u64,
    time: DateTime<Utc>,
    frame: FrameName,
) -> Result<StateResponse, OrbitError> {
    let propagator = propagator_for(pool, catalog_id).await?;
    let state = propagator.propagate(CatalogId(catalog_id), time)?;
    let state = convert_to_frame(&state, frame_of(frame))?;
    Ok(state_response(state, catalog_id, SOURCE))
}

pub async fn get_trajectory(
    pool: &PgPool,
    catalog_id: u64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    step_seconds: i64,
    frame: FrameName,
) -> Result<TrajectoryResponse, OrbitError> {
    if step_seconds <= 0 {
        return Err(OrbitError::BadRequest(
            "step_seconds must be positive".to_owned(),
        ));
    }
    if end < start {
        return Err(OrbitError::BadRequest(
            "end must not precede start".to_owned(),
        ));
    }
    let sample_count = (end - start).num_seconds() / step_seconds + 1;
    if sample_count as usize > MAX_TRAJECTORY_SAMPLES {
        return Err(OrbitError::BadRequest(format!(
            "trajectory would have {sample_count} samples; limit is {MAX_TRAJECTORY_SAMPLES}"
        )));
    }

    let propagator = propagator_for(pool, catalog_id).await?;
    let states = propagator.sample_trajectory(CatalogId(catalog_id), start, end, step_seconds)?;
    let samples = states
        .into_iter()
        .map(|state| {
            let state = convert_to_frame(&state, frame_of(frame))?;
            Ok(state_response(state, catalog_id, SOURCE))
        })
        .collect::<Result<Vec<_>, OrbitError>>()?;
    Ok(TrajectoryResponse {
        catalog_id,
        frame,
        source: SOURCE.to_owned(),
        step_seconds,
        samples,
    })
}

/// Get a historical trajectory (backwards in time from element epoch).
/// This propagates SGP4 backwards from the element epoch to show where the object
/// was in the past. The `start` must be before or at the element epoch, and `end`
/// must be at or after `start` but not after the element epoch.
pub async fn get_historical_trajectory(
    pool: &PgPool,
    catalog_id: u64,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    step_seconds: i64,
    frame: FrameName,
) -> Result<TrajectoryResponse, OrbitError> {
    if step_seconds <= 0 {
        return Err(OrbitError::BadRequest(
            "step_seconds must be positive".to_owned(),
        ));
    }
    if end < start {
        return Err(OrbitError::BadRequest(
            "end must not precede start".to_owned(),
        ));
    }

    // Get the element epoch to validate the time window
    let record = db::latest_gp_record(pool, catalog_id)
        .await?
        .ok_or(OrbitError::UnknownObject(catalog_id))?;
    let element_epoch = record.epoch_utc;

    if start > element_epoch {
        return Err(OrbitError::BadRequest(format!(
            "historical trajectory start must be at or before element epoch ({})",
            element_epoch
        )));
    }
    if end > element_epoch {
        return Err(OrbitError::BadRequest(format!(
            "historical trajectory end must be at or before element epoch ({})",
            element_epoch
        )));
    }

    let sample_count = (end - start).num_seconds() / step_seconds + 1;
    if sample_count as usize > MAX_TRAJECTORY_SAMPLES {
        return Err(OrbitError::BadRequest(format!(
            "trajectory would have {sample_count} samples; limit is {MAX_TRAJECTORY_SAMPLES}"
        )));
    }

    let propagator = propagator_for(pool, catalog_id).await?;
    let states = propagator.sample_trajectory(CatalogId(catalog_id), start, end, step_seconds)?;
    let samples = states
        .into_iter()
        .map(|state| {
            let state = convert_to_frame(&state, frame_of(frame))?;
            Ok(state_response(state, catalog_id, SOURCE))
        })
        .collect::<Result<Vec<_>, OrbitError>>()?;
    Ok(TrajectoryResponse {
        catalog_id,
        frame,
        source: SOURCE.to_owned(),
        step_seconds,
        samples,
    })
}
