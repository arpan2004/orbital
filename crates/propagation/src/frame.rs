//! Explicit TEME -> ECEF transformation.
//!
//! TEME is treated as an Earth-centered inertial frame and rotated into
//! Earth-fixed ECEF by Greenwich mean sidereal time (GMST) about the Z axis.
//! Polar motion, nutation and precession are ignored; see
//! `docs/orbital-mechanics.md` for the documented accuracy limitation.

use chrono::{DateTime, Utc};
use nalgebra::{Matrix3, Vector3};
use thiserror::Error;

use orbital_core::{Frame, StateVector};

const GMST_DEG_AT_J2000: f64 = 280.46061837;
const GMST_DEG_PER_DAY: f64 = 360.98564736629;
const SECONDS_PER_DAY: f64 = 86_400.0;
/// Days from J2000 (JD 2451545.0) to the Unix epoch (JD 2440587.5).
const DAYS_UNIX_TO_J2000: f64 = -10_957.5;

/// Earth's sidereal rotation rate, consistent with `GMST_DEG_PER_DAY` (rad/s).
pub const EARTH_ROTATION_RAD_S: f64 = GMST_DEG_PER_DAY.to_radians() / SECONDS_PER_DAY;
const GMST_DEG_PER_SECOND: f64 = GMST_DEG_PER_DAY / SECONDS_PER_DAY;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("expected {expected:?} state vector, got {actual:?}")]
    WrongFrame { expected: Frame, actual: Frame },
}

/// Greenwich mean sidereal time at `time`, in radians [0, 2π).
pub fn gmst_rad(time: DateTime<Utc>) -> f64 {
    // Split whole seconds from nanoseconds: adding a sub-second delta to a
    // ~7.5 million degree accumulated angle would lose sub-microsecond precision.
    let base_degrees = (GMST_DEG_AT_J2000
        + GMST_DEG_PER_DAY * DAYS_UNIX_TO_J2000
        + GMST_DEG_PER_SECOND * time.timestamp() as f64)
        .rem_euclid(360.0);
    let subsecond_degrees = GMST_DEG_PER_SECOND * time.timestamp_subsec_nanos() as f64 * 1e-9;
    (base_degrees + subsecond_degrees)
        .rem_euclid(360.0)
        .to_radians()
}

/// Rotation matrix mapping TEME coordinates to ECEF coordinates at angle `theta_rad`.
fn rotation(theta_rad: f64) -> Matrix3<f64> {
    let (s, c) = theta_rad.sin_cos();
    Matrix3::new(c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0)
}

/// Convert a TEME state vector into Earth-fixed ECEF at the same instant.
///
/// If `v_teme` is the inertial velocity, then
/// `v_ecef = R(gmst) v_teme - ω × r_ecef`, where `ω` points along the Z axis.
pub fn teme_to_ecef(state: &StateVector) -> Result<StateVector, FrameError> {
    if state.frame != Frame::Teme {
        return Err(FrameError::WrongFrame {
            expected: Frame::Teme,
            actual: state.frame,
        });
    }
    let rot = rotation(gmst_rad(state.time));
    let position_ecef = rot * Vector3::from(state.position_km);
    let inertial_velocity_ecef = rot * Vector3::from(state.velocity_km_s);
    let velocity_ecef = inertial_velocity_ecef
        + Vector3::new(
            EARTH_ROTATION_RAD_S * position_ecef.y,
            -EARTH_ROTATION_RAD_S * position_ecef.x,
            0.0,
        );
    Ok(StateVector {
        position_km: position_ecef.into(),
        velocity_km_s: velocity_ecef.into(),
        frame: Frame::Ecef,
        time: state.time,
        element_epoch: state.element_epoch,
    })
}

/// Convert a state vector to `target`, rejecting unsupported frame pairs.
pub fn convert_to_frame(state: &StateVector, target: Frame) -> Result<StateVector, FrameError> {
    if state.frame == target {
        return Ok(state.clone());
    }
    match (state.frame, target) {
        (Frame::Teme, Frame::Ecef) => teme_to_ecef(state),
        (actual, expected) => Err(FrameError::WrongFrame { expected, actual }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    fn state(
        position_km: [f64; 3],
        velocity_km_s: [f64; 3],
        frame: Frame,
        time: DateTime<Utc>,
    ) -> StateVector {
        StateVector {
            position_km,
            velocity_km_s,
            frame,
            time,
            element_epoch: time,
        }
    }

    fn j2000() -> Result<DateTime<Utc>, Box<dyn std::error::Error>> {
        let naive = NaiveDate::from_ymd_opt(2000, 1, 1)
            .and_then(|d| d.and_hms_opt(12, 0, 0))
            .ok_or("invalid J2000 date")?;
        Ok(Utc.from_utc_datetime(&naive))
    }

    #[test]
    fn gmst_at_j2000_matches_iau_reference() -> Result<(), Box<dyn std::error::Error>> {
        assert!((gmst_rad(j2000()?).to_degrees() - GMST_DEG_AT_J2000).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn greenwich_meridian_point_maps_to_ecef_x_axis() -> Result<(), Box<dyn std::error::Error>> {
        let time = j2000()?;
        let theta = gmst_rad(time);
        let radius_km = 6_378.137;
        let teme = state(
            [radius_km * theta.cos(), radius_km * theta.sin(), 0.0],
            [0.0; 3],
            Frame::Teme,
            time,
        );
        let ecef = teme_to_ecef(&teme)?;
        assert_eq!(ecef.frame, Frame::Ecef);
        assert!((ecef.position_km[0] - radius_km).abs() < 1e-8);
        assert!(ecef.position_km[1].abs() < 1e-8);
        assert!(ecef.position_km[2].abs() < 1e-8);
        // An inertially stationary point drifts westward in Earth-fixed coordinates.
        assert!(ecef.velocity_km_s[0].abs() < 1e-10);
        assert!((ecef.velocity_km_s[1] + EARTH_ROTATION_RAD_S * radius_km).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn analytic_velocity_matches_numerical_derivative() -> Result<(), Box<dyn std::error::Error>> {
        let time = Utc
            .with_ymd_and_hms(2026, 12, 26, 14, 31, 30)
            .single()
            .ok_or("invalid date")?
            + chrono::Duration::milliseconds(500);
        let teme = state(
            [7_000.0, -1_400.0, 50.0],
            [1.9, 6.4, 4.5],
            Frame::Teme,
            time,
        );
        let dt_seconds = 0.001;
        let later_position = [
            teme.position_km[0] + teme.velocity_km_s[0] * dt_seconds,
            teme.position_km[1] + teme.velocity_km_s[1] * dt_seconds,
            teme.position_km[2] + teme.velocity_km_s[2] * dt_seconds,
        ];
        let later = state(
            later_position,
            teme.velocity_km_s,
            Frame::Teme,
            time + chrono::Duration::milliseconds(1),
        );
        let ecef = teme_to_ecef(&teme)?;
        let ecef_later = teme_to_ecef(&later)?;
        for axis in 0..3 {
            let derivative = (ecef_later.position_km[axis] - ecef.position_km[axis]) / dt_seconds;
            assert!(
                (derivative - ecef.velocity_km_s[axis]).abs() < 1e-6,
                "axis {axis}: derivative {derivative} vs velocity {}",
                ecef.velocity_km_s[axis]
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_non_teme_input() -> Result<(), Box<dyn std::error::Error>> {
        let time = Utc.timestamp_opt(0, 0).single().ok_or("invalid date")?;
        let ecef = state([7_000.0; 3], [0.0; 3], Frame::Ecef, time);
        assert_eq!(
            teme_to_ecef(&ecef),
            Err(FrameError::WrongFrame {
                expected: Frame::Teme,
                actual: Frame::Ecef,
            })
        );
        Ok(())
    }
}
