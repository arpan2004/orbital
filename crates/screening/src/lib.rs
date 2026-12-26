//! Conjunction screening (Phase 4). A screening result is not a collision probability.

use nalgebra::Vector3;
use orbital_core::StateVector;

/// Distance in km between two states, or `None` if their frames or times differ.
pub fn separation_km(a: &StateVector, b: &StateVector) -> Option<f64> {
    if a.frame != b.frame || a.time != b.time {
        return None;
    }
    Some((Vector3::from(a.position_km) - Vector3::from(b.position_km)).norm())
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_core::Frame;

    fn state(position_km: [f64; 3], frame: Frame) -> StateVector {
        StateVector {
            position_km,
            velocity_km_s: [0.0; 3],
            frame,
            time: Default::default(),
            element_epoch: Default::default(),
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
    }
}
