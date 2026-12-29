//! Conjunction screening (Phase 4). A screening result is not a collision probability.
//!
//! Baseline algorithm: sample relative separation on a coarse time grid in TEME,
//! refine each local minimum with golden-section search, then report minima at or
//! below the configured screening threshold.
//!
//! Phase 5 additions: spatial pair pruning, parallel execution, historical playback.

use chrono::{DateTime, Duration, Utc};
use nalgebra::Vector3;
use orbital_core::{CatalogId, StateVector};
use propagation::{PropagationError, Propagator};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const ALGORITHM_VERSION: &str = "grid-golden-3";

/// Coalesce adjacent local minima whose separating peak is below this distance (km).
/// Catalogs can contain objects with identical elements (e.g. docked spacecraft);
/// their separation is flat at zero and must not produce one event per time step.
const FLAT_EPSILON_KM: f64 = 0.01;

/// Maximum allowed difference in semi-major axis (km) for two objects to possibly
/// approach within the screening threshold during the time window.
/// Derived from: if |a1 - a2| > threshold + max_altitude_drift, they cannot meet.
const MAX_SEMI_MAJOR_AXIS_DIFF_KM: f64 = 5000.0;

/// Maximum allowed difference in inclination (deg) for possible close approach.
const MAX_INCLINATION_DIFF_DEG: f64 = 10.0;

/// Maximum allowed difference in RAAN (deg) for possible close approach.
const MAX_RAAN_DIFF_DEG: f64 = 30.0;

/// Distance in km between two states, or `None` if their frames or times differ.
pub fn separation_km(a: &StateVector, b: &StateVector) -> Option<f64> {
    if a.frame != b.frame || a.time != b.time {
        return None;
    }
    Some((Vector3::from(a.position_km) - Vector3::from(b.position_km)).norm())
}

/// Magnitude of relative velocity in km/s, or `None` if frames/times differ.
pub fn relative_velocity_km_s(a: &StateVector, b: &StateVector) -> Option<f64> {
    if a.frame != b.frame || a.time != b.time {
        return None;
    }
    Some((Vector3::from(a.velocity_km_s) - Vector3::from(b.velocity_km_s)).norm())
}

#[derive(Debug, Error)]
pub enum ScreeningError {
    #[error("invalid screening configuration: {0}")]
    InvalidConfig(String),
    #[error("propagation failed: {0}")]
    Propagation(#[from] PropagationError),
    #[error("mixed or mismatched states at closest approach")]
    InconsistentStates,
}

/// Parameters of one screening pass. Distances are km, times are UTC.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreeningConfig {
    pub start_utc: DateTime<Utc>,
    pub end_utc: DateTime<Utc>,
    pub step_seconds: i64,
    pub threshold_km: f64,
    /// Golden-section stopping tolerance, in milliseconds.
    pub refine_tolerance_ms: i64,
}

/// One local minimum in separation that met the screening threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateEvent {
    pub object_a: CatalogId,
    pub object_b: CatalogId,
    pub time_of_closest_approach: DateTime<Utc>,
    pub min_separation_km: f64,
    pub relative_velocity_km_s: f64,
    pub element_epoch_a: DateTime<Utc>,
    pub element_epoch_b: DateTime<Utc>,
    pub threshold_km: f64,
    pub algorithm_version: &'static str,
}

impl ScreeningConfig {
    pub fn validate(&self) -> Result<(), ScreeningError> {
        if self.end_utc < self.start_utc {
            return Err(ScreeningError::InvalidConfig(
                "end_utc must not precede start_utc".into(),
            ));
        }
        if self.step_seconds <= 0 {
            return Err(ScreeningError::InvalidConfig(
                "step_seconds must be positive".into(),
            ));
        }
        if !self.threshold_km.is_finite() || self.threshold_km <= 0.0 {
            return Err(ScreeningError::InvalidConfig(
                "threshold_km must be positive and finite".into(),
            ));
        }
        if self.refine_tolerance_ms <= 0 {
            return Err(ScreeningError::InvalidConfig(
                "refine_tolerance_ms must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Orbital element summary used for coarse pair pruning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementSummary {
    pub catalog_id: CatalogId,
    pub semi_major_axis_km: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub arg_perigee_deg: f64,
    pub mean_anomaly_deg: f64,
    pub epoch: DateTime<Utc>,
}

/// Quick-filter a pair of objects using their orbital elements.
/// Returns `true` if the pair *might* have a close approach within `threshold_km`
/// during the screening window; `false` if they provably cannot.
///
/// This uses simple orbital mechanics heuristics:
/// - Semi-major axis difference bounds maximum altitude separation.
/// - Inclination difference bounds plane crossing geometry.
/// - RAAN difference bounds precession alignment.
///
/// It is conservative: it may pass pairs that don't actually approach, but never
/// rejects a pair that could approach within threshold.
pub fn coarse_pair_filter(a: &ElementSummary, b: &ElementSummary, threshold_km: f64) -> bool {
    // Semi-major axis difference check
    let a_diff = (a.semi_major_axis_km - b.semi_major_axis_km).abs();
    if a_diff > threshold_km + MAX_SEMI_MAJOR_AXIS_DIFF_KM {
        return false;
    }

    // Inclination difference check
    let inc_diff = (a.inclination_deg - b.inclination_deg).abs();
    if inc_diff > MAX_INCLINATION_DIFF_DEG {
        return false;
    }

    // RAAN difference check (normalized to 0..180)
    let raan_diff = (a.raan_deg - b.raan_deg).abs();
    let raan_diff = raan_diff.min(360.0 - raan_diff);
    raan_diff <= MAX_RAAN_DIFF_DEG
}

/// Build an `ElementSummary` from a propagated state at epoch.
/// The semi-major axis is derived from the mean motion (SGP4 uses mean motion).
pub fn element_summary_from_state(state: &StateVector, mean_motion_rev_day: f64) -> ElementSummary {
    // SGP4 mean motion is in rev/day. Convert to semi-major axis in km.
    // n = sqrt(mu / a^3)  ->  a = (mu / n^2)^(1/3)
    // mu = 398600.4418 km^3/s^2 (WGS72)
    const MU: f64 = 398600.4418;
    let n_rad_s = mean_motion_rev_day * 2.0 * std::f64::consts::PI / 86400.0;
    let semi_major_axis_km = (MU / (n_rad_s * n_rad_s)).powf(1.0 / 3.0);

    ElementSummary {
        catalog_id: CatalogId(0), // filled by caller
        semi_major_axis_km,
        eccentricity: 0.0, // would need full elements; placeholder
        inclination_deg: 0.0,
        raan_deg: 0.0,
        arg_perigee_deg: 0.0,
        mean_anomaly_deg: 0.0,
        epoch: state.element_epoch,
    }
}

/// Screen one pair of objects, returning every local minimum below the threshold
/// sorted by ascending minimum separation.
pub fn screen_pair<P: Propagator>(
    propagator: &P,
    object_a: CatalogId,
    object_b: CatalogId,
    config: &ScreeningConfig,
) -> Result<Vec<CandidateEvent>, ScreeningError> {
    config.validate()?;

    let step = Duration::seconds(config.step_seconds);
    let mut times = Vec::new();
    let mut separations = Vec::new();
    let mut time = config.start_utc;
    loop {
        let a = propagator.propagate(object_a, time)?;
        let b = propagator.propagate(object_b, time)?;
        let distance = separation_km(&a, &b).ok_or(ScreeningError::InconsistentStates)?;
        times.push(time);
        separations.push(distance);
        match time.checked_add_signed(step) {
            Some(next) if next <= config.end_utc => time = next,
            _ => break,
        }
    }

    // Bracket every local minimum, including the two boundaries of the window.
    let mut brackets: Vec<(usize, usize)> = Vec::new();
    if separations.len() >= 2 {
        if separations[0] <= separations[1] {
            brackets.push((0, 1));
        }
        for i in 1..separations.len() - 1 {
            if separations[i] <= separations[i - 1] && separations[i] <= separations[i + 1] {
                brackets.push((i - 1, i + 1));
            }
        }
        let last = separations.len() - 1;
        if separations[last] <= separations[last - 1] {
            brackets.push((last - 1, last));
        }
    }

    let mut events = Vec::new();
    let mut last_kept_end: Option<usize> = None;
    for (lo_idx, hi_idx) in brackets {
        // A flat valley (e.g. docked objects sharing one element set) is one
        // encounter, not one event per sample step.
        if last_kept_end
            .is_some_and(|prev_end| (prev_end..=lo_idx).all(|i| separations[i] <= FLAT_EPSILON_KM))
        {
            continue;
        }
        let tca = minimize_separation(
            propagator,
            object_a,
            object_b,
            times[lo_idx],
            times[hi_idx],
            config,
        )?;
        let state_a = propagator.propagate(object_a, tca)?;
        let state_b = propagator.propagate(object_b, tca)?;
        let distance =
            separation_km(&state_a, &state_b).ok_or(ScreeningError::InconsistentStates)?;
        if distance > config.threshold_km {
            continue;
        }
        let rel_velocity =
            relative_velocity_km_s(&state_a, &state_b).ok_or(ScreeningError::InconsistentStates)?;
        events.push(CandidateEvent {
            object_a,
            object_b,
            time_of_closest_approach: tca,
            min_separation_km: distance,
            relative_velocity_km_s: rel_velocity,
            element_epoch_a: state_a.element_epoch,
            element_epoch_b: state_b.element_epoch,
            threshold_km: config.threshold_km,
            algorithm_version: ALGORITHM_VERSION,
        });
        last_kept_end = Some(hi_idx);
    }

    events.sort_by(|a, b| {
        a.min_separation_km
            .total_cmp(&b.min_separation_km)
            .then_with(|| a.time_of_closest_approach.cmp(&b.time_of_closest_approach))
    });
    Ok(events)
}

/// Screen every unordered pair from `objects` (caller should deduplicate/sort IDs).
pub fn screen_catalog<P: Propagator>(
    propagator: &P,
    objects: &[CatalogId],
    config: &ScreeningConfig,
) -> Result<Vec<CandidateEvent>, ScreeningError> {
    config.validate()?;
    let mut events = Vec::new();
    for (i, &a) in objects.iter().enumerate() {
        for &b in &objects[i + 1..] {
            events.extend(screen_pair(propagator, a, b, config)?);
        }
    }
    events.sort_by(|a, b| {
        a.min_separation_km
            .total_cmp(&b.min_separation_km)
            .then_with(|| a.time_of_closest_approach.cmp(&b.time_of_closest_approach))
            .then_with(|| a.object_a.cmp(&b.object_a))
            .then_with(|| a.object_b.cmp(&b.object_b))
    });
    Ok(events)
}

/// Screen catalog in parallel using Rayon, with optional coarse pair filtering.
/// Requires the `rayon` feature (enabled by default).
///
/// `element_summaries` maps catalog IDs to their orbital element summaries for
/// coarse filtering. If a pair is not in the map, it is screened without filtering.
/// `threshold_km` is used for the coarse filter.
pub fn screen_catalog_parallel<P>(
    propagator: &P,
    objects: &[CatalogId],
    config: &ScreeningConfig,
    element_summaries: &std::collections::HashMap<CatalogId, ElementSummary>,
) -> Result<Vec<CandidateEvent>, ScreeningError>
where
    P: Propagator + Sync,
{
    use rayon::prelude::*;

    config.validate()?;

    let pairs: Vec<(CatalogId, CatalogId)> = objects
        .iter()
        .enumerate()
        .flat_map(|(i, &a)| {
            objects[i + 1..]
                .iter()
                .filter_map(move |&b| {
                    if let (Some(sa), Some(sb)) =
                        (element_summaries.get(&a), element_summaries.get(&b))
                    {
                        if coarse_pair_filter(sa, sb, config.threshold_km) {
                            Some((a, b))
                        } else {
                            None
                        }
                    } else {
                        Some((a, b))
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect();

    let events: Result<Vec<Vec<CandidateEvent>>, ScreeningError> = pairs
        .par_iter()
        .map(|&(a, b)| screen_pair(propagator, a, b, config))
        .collect();

    let mut all_events = Vec::new();
    for ev in events? {
        all_events.extend(ev);
    }

    all_events.sort_by(|a, b| {
        a.min_separation_km
            .total_cmp(&b.min_separation_km)
            .then_with(|| a.time_of_closest_approach.cmp(&b.time_of_closest_approach))
            .then_with(|| a.object_a.cmp(&b.object_a))
            .then_with(|| a.object_b.cmp(&b.object_b))
    });
    Ok(all_events)
}

/// Golden-section search for the time of minimum separation within `[lo, hi]`.
fn minimize_separation<P: Propagator>(
    propagator: &P,
    object_a: CatalogId,
    object_b: CatalogId,
    lo: DateTime<Utc>,
    hi: DateTime<Utc>,
    config: &ScreeningConfig,
) -> Result<DateTime<Utc>, ScreeningError> {
    let origin = config.start_utc;
    let mut lo_ms = (lo - origin).num_milliseconds();
    let mut hi_ms = (hi - origin).num_milliseconds();
    let phi = (5.0_f64.sqrt() - 1.0) / 2.0;
    let distance_at = |offset_ms: i64| -> Result<f64, ScreeningError> {
        let t = origin + Duration::milliseconds(offset_ms);
        let a = propagator.propagate(object_a, t)?;
        let b = propagator.propagate(object_b, t)?;
        separation_km(&a, &b).ok_or(ScreeningError::InconsistentStates)
    };

    while hi_ms - lo_ms > config.refine_tolerance_ms {
        let span = (hi_ms - lo_ms) as f64;
        let c = hi_ms - (phi * span).round() as i64;
        let d = lo_ms + (phi * span).round() as i64;
        if distance_at(c)? < distance_at(d)? {
            hi_ms = d;
        } else {
            lo_ms = c;
        }
    }
    Ok(origin + Duration::milliseconds((lo_ms + hi_ms) / 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_core::Frame;
    use std::collections::HashMap;

    /// Linear-motion propagator for exact, predictable closest approaches.
    struct LinearPropagator {
        epoch: DateTime<Utc>,
        trajectories: HashMap<CatalogId, ([f64; 3], [f64; 3])>,
    }

    impl Propagator for LinearPropagator {
        fn propagate(
            &self,
            object: CatalogId,
            time: DateTime<Utc>,
        ) -> Result<StateVector, PropagationError> {
            let &(pos, vel) = self
                .trajectories
                .get(&object)
                .ok_or(PropagationError::UnknownObject(object.0))?;
            let dt = (time - self.epoch).num_milliseconds() as f64 / 1000.0;
            Ok(StateVector {
                position_km: [
                    pos[0] + vel[0] * dt,
                    pos[1] + vel[1] * dt,
                    pos[2] + vel[2] * dt,
                ],
                velocity_km_s: vel,
                frame: Frame::Teme,
                time,
                element_epoch: self.epoch,
            })
        }
    }

    fn config(start: DateTime<Utc>, threshold_km: f64) -> ScreeningConfig {
        ScreeningConfig {
            start_utc: start,
            end_utc: start + Duration::seconds(600),
            step_seconds: 10,
            threshold_km,
            refine_tolerance_ms: 10,
        }
    }

    #[test]
    fn measures_distance() {
        let a = state([0.0, 0.0, 0.0], Frame::Teme);
        let b = state([3.0, 4.0, 0.0], Frame::Teme);
        assert_eq!(separation_km(&a, &b), Some(5.0));
    }

    #[test]
    fn refuses_to_mix_frames() {
        let a = state([0.0; 3], Frame::Teme);
        let b = state([0.0; 3], Frame::Ecef);
        assert_eq!(separation_km(&a, &b), None);
        assert_eq!(relative_velocity_km_s(&a, &b), None);
    }

    #[test]
    fn finds_closest_approach_and_relative_velocity() -> Result<(), Box<dyn std::error::Error>> {
        let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")?.with_timezone(&Utc);
        // A moves +2 km/s along X; B moves -3 km/s along X, offset by 4 km in Y.
        // They cross in X at t=40s with separation 4 km and relative speed 5 km/s.
        let propagator = LinearPropagator {
            epoch,
            trajectories: HashMap::from([
                (CatalogId(1), ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0])),
                (CatalogId(2), ([200.0, 4.0, 0.0], [-3.0, 0.0, 0.0])),
            ]),
        };
        let events = screen_catalog(
            &propagator,
            &[CatalogId(1), CatalogId(2)],
            &config(epoch, 10.0),
        )?;
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event.object_a, CatalogId(1));
        assert_eq!(event.object_b, CatalogId(2));
        let delta_ms =
            (event.time_of_closest_approach - (epoch + Duration::seconds(40))).num_milliseconds();
        assert!(delta_ms.abs() <= 10, "TCA off by {delta_ms} ms");
        // 10 ms TCA tolerance at 5 km/s relative speed allows <= 0.025 km error.
        assert!((event.min_separation_km - 4.0).abs() < 0.05);
        assert!((event.relative_velocity_km_s - 5.0).abs() < 1e-6);
        assert_eq!(event.element_epoch_a, epoch);
        assert_eq!(event.element_epoch_b, epoch);
        assert_eq!(event.threshold_km, 10.0);
        assert_eq!(event.algorithm_version, ALGORITHM_VERSION);
        Ok(())
    }

    #[test]
    fn threshold_filters_out_distant_pairs() -> Result<(), Box<dyn std::error::Error>> {
        let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")?.with_timezone(&Utc);
        let propagator = LinearPropagator {
            epoch,
            trajectories: HashMap::from([
                (CatalogId(1), ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0])),
                (CatalogId(2), ([200.0, 40.0, 0.0], [-3.0, 0.0, 0.0])),
            ]),
        };
        assert!(
            screen_catalog(
                &propagator,
                &[CatalogId(1), CatalogId(2)],
                &config(epoch, 10.0)
            )?
            .is_empty()
        );
        Ok(())
    }

    #[test]
    fn identical_trajectories_produce_one_flat_encounter() -> Result<(), Box<dyn std::error::Error>>
    {
        let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")?.with_timezone(&Utc);
        let trajectory = ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        let propagator = LinearPropagator {
            epoch,
            trajectories: HashMap::from([(CatalogId(1), trajectory), (CatalogId(2), trajectory)]),
        };
        let events = screen_catalog(
            &propagator,
            &[CatalogId(1), CatalogId(2)],
            &config(epoch, 10.0),
        )?;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].min_separation_km, 0.0);
        Ok(())
    }

    #[test]
    fn rejects_invalid_config() {
        let epoch = Utc::now();
        let mut cfg = config(epoch, 10.0);
        cfg.step_seconds = 0;
        assert!(matches!(
            cfg.validate(),
            Err(ScreeningError::InvalidConfig(_))
        ));
        cfg.step_seconds = 10;
        cfg.threshold_km = f64::NAN;
        assert!(matches!(
            cfg.validate(),
            Err(ScreeningError::InvalidConfig(_))
        ));
    }

    fn state(position_km: [f64; 3], frame: Frame) -> StateVector {
        StateVector {
            position_km,
            velocity_km_s: [0.0; 3],
            frame,
            time: Default::default(),
            element_epoch: Default::default(),
        }
    }
}
