# Orbital mechanics

## Time scales

- Input epochs from CelesTrak GP (`EPOCH`) are naive UTC, stored as `epoch_utc` in
  `orbital_elements` and interpreted as UTC in `sgp4::Elements.datetime`.
- A prediction is requested at an RFC 3339 `DateTime<Utc>` (`time`, or `start` for
  trajectories). Propagation time is `(time - epoch_utc)` in minutes, passed to
  `sgp4::Constants::propagate_afspc_compatibility_mode` as `MinutesSinceEpoch`.
- SGP4 uses AFSPC compatibility mode (WGS72 gravity, AFSPC sidereal-time and
  UTC-to-J2000 expressions), matching CelesTrak GP/TLE element sets and the
  trusted reference cases in `crates/propagation/tests/reference.rs`.
- **Limitation:** UT1−UTC and leap seconds are not applied; UTC seconds are used
  directly where the model expects UT1. This is negligible for visualization and
  ~seconds of screening accuracy, not for precision conjunction assessment.

## Frames and units

- SGP4 outputs a state vector in **TEME** (True Equator, Mean Equinox):
  `position_km` in kilometres, `velocity_km_s` in km/s.
- `orbital_core::Frame` distinguishes `Teme` from `Ecef`; `StateVector` carries
  the state's `time` and `element_epoch` so every prediction has provenance.
- `crates/propagation/src/frame.rs` implements the single explicit conversion
  `teme_to_ecef`; `convert_to_frame` rejects unsupported pairs. Never pass TEME
  coordinates to globe/ECEF code without calling it.

### TEME → ECEF

Treat TEME as Earth-centered inertial and rotate by Greenwich mean sidereal time
(GMST) around the Z axis:

```
days_since_j2000 = unix_seconds / 86400 - 10957.5
gmst_deg         = (280.46061837 + 360.98564736629 * days_since_j2000) mod 360
R(theta)         = [[ cos(theta), sin(theta), 0 ],
                    [ -sin(theta), cos(theta), 0 ],
                    [ 0,          0,          1 ]]     theta = gmst_deg in radians

r_ecef = R(theta) * r_teme
v_ecef = R(theta) * v_teme - omega x r_ecef,   omega = (0, 0, 7.2921158553e-5 rad/s)
```

GMST uses the IAU 1982 expression. Whole seconds and subseconds are computed
separately so millisecond changes are not lost to floating-point cancellation
against the accumulated angle.

**Limitations:** no polar motion, nutation, or precession; TEME is treated as
inertial without the small equinox offset to true equatorial inertial. Good for
visualization and coarse screening, not for metre-level geodesy.

## Validation

- `crates/propagation/tests/reference.rs` checks three TEME states from trusted
  Vallado/CelesTrak SGP4 reference case `00005` (tolerances 1e-5 km, 1e-8 km/s).
- Unit tests in `frame.rs` check GMST at J2000, a Greenwich-meridian point
  rotating onto the ECEF +X axis, and ECEF velocity against a numerical
  derivative of the rotated position.

## API

- `GET /api/v1/objects/{catalog_id}/state?time=<RFC3339>&frame=teme|ecef`
  (default `time` = now, default `frame` = `teme`).
- `GET /api/v1/objects/{catalog_id}/trajectory?start=<RFC3339>&end=<RFC3339>&step_seconds=60&frame=teme|ecef`
  (max 1,000 samples).
- Responses include `element_epoch_utc`, `time_utc`, `element_age_seconds`,
  `minutes_since_epoch`, and `source`. These are predictions from elements of a
  given epoch, not collision probabilities.
