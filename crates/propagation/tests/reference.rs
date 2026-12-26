//! Integration test against a trusted SGP4 TEME reference case.

use chrono::{DateTime, Utc};
use orbital_core::{CatalogId, Frame};
use propagation::{Elements, Propagator, Sgp4Propagator};

const LINE1: &str = "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753";
const LINE2: &str = "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667";
const REFERENCE_CSV: &str = include_str!("fixtures/reference_case.csv");

#[test]
fn matches_trusted_teme_reference_states() -> Result<(), Box<dyn std::error::Error>> {
    let elements = Elements::from_tle(None, LINE1.as_bytes(), LINE2.as_bytes())?;
    let propagator = Sgp4Propagator::from_elements([(CatalogId(5), elements)])?;

    for line in REFERENCE_CSV.lines().skip(4) {
        let fields: Vec<&str> = line.split(',').collect();
        let time = DateTime::parse_from_rfc3339(fields[0])?.with_timezone(&Utc);
        let expected_position = [
            fields[2].parse::<f64>()?,
            fields[3].parse::<f64>()?,
            fields[4].parse::<f64>()?,
        ];
        let expected_velocity = [
            fields[5].parse::<f64>()?,
            fields[6].parse::<f64>()?,
            fields[7].parse::<f64>()?,
        ];

        let state = propagator.propagate(CatalogId(5), time)?;
        assert_eq!(state.frame, Frame::Teme);
        assert_eq!(state.time, time);
        for axis in 0..3 {
            assert!(
                (state.position_km[axis] - expected_position[axis]).abs() < 1e-5,
                "position axis {axis}: {} vs {}",
                state.position_km[axis],
                expected_position[axis]
            );
            assert!(
                (state.velocity_km_s[axis] - expected_velocity[axis]).abs() < 1e-8,
                "velocity axis {axis}: {} vs {}",
                state.velocity_km_s[axis],
                expected_velocity[axis]
            );
        }
    }
    Ok(())
}
