//! CelesTrak GP CSV (OMM) parsing and validation.
//!
//! CelesTrak's `EPOCH` is UTC without a trailing `Z`, so it is parsed as a naive
//! UTC timestamp and explicitly attached to the UTC timezone.

use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use orbital_core::CatalogId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// One validated CelesTrak GP record. Names carry units where applicable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpRecord {
    pub object_name: String,
    pub object_id: String,
    pub catalog_id: CatalogId,
    pub epoch_utc: DateTime<Utc>,
    pub mean_motion_rev_day: f64,
    pub eccentricity: f64,
    pub inclination_deg: f64,
    pub ra_of_asc_node_deg: f64,
    pub arg_of_pericenter_deg: f64,
    pub mean_anomaly_deg: f64,
    pub ephemeris_type: u8,
    pub classification_type: String,
    pub element_set_no: u64,
    pub rev_at_epoch: u64,
    pub bstar: f64,
    pub mean_motion_dot_rev_day2: f64,
    pub mean_motion_ddot_rev_day3: f64,
}

/// Raw CSV row: every field is read as text so CelesTrak's leading-dot decimals
/// (`.00066129`) and exponent forms (`.10363506E-3`) are handled uniformly.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
struct GpCsvRow {
    object_name: String,
    object_id: String,
    norad_cat_id: String,
    epoch: String,
    mean_motion: String,
    eccentricity: String,
    inclination: String,
    ra_of_asc_node: String,
    arg_of_pericenter: String,
    mean_anomaly: String,
    ephemeris_type: String,
    classification_type: String,
    element_set_no: String,
    rev_at_epoch: String,
    bstar: String,
    mean_motion_dot: String,
    mean_motion_ddot: String,
}

#[derive(Debug, Error)]
pub enum GpParseError {
    #[error("GP CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("invalid {field}: {value}")]
    InvalidField { field: &'static str, value: String },
    #[error("out-of-range {field}: {value}")]
    OutOfRange { field: &'static str, value: f64 },
}

fn f64_field(field: &'static str, raw: &str) -> Result<f64, GpParseError> {
    let value = raw
        .trim()
        .parse::<f64>()
        .map_err(|_| GpParseError::InvalidField {
            field,
            value: raw.to_owned(),
        })?;
    if !value.is_finite() {
        return Err(GpParseError::InvalidField {
            field,
            value: raw.to_owned(),
        });
    }
    Ok(value)
}

fn u64_field(field: &'static str, raw: &str) -> Result<u64, GpParseError> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| GpParseError::InvalidField {
            field,
            value: raw.to_owned(),
        })
}

fn parse_epoch(raw: &str) -> Result<DateTime<Utc>, GpParseError> {
    let naive =
        NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%dT%H:%M:%S%.f").map_err(|_| {
            GpParseError::InvalidField {
                field: "EPOCH",
                value: raw.to_owned(),
            }
        })?;
    Ok(Utc.from_utc_datetime(&naive))
}

impl TryFrom<GpCsvRow> for GpRecord {
    type Error = GpParseError;

    fn try_from(row: GpCsvRow) -> Result<Self, Self::Error> {
        let record = Self {
            object_name: row.object_name.trim().to_owned(),
            object_id: row.object_id.trim().to_owned(),
            catalog_id: CatalogId(u64_field("NORAD_CAT_ID", &row.norad_cat_id)?),
            epoch_utc: parse_epoch(&row.epoch)?,
            mean_motion_rev_day: f64_field("MEAN_MOTION", &row.mean_motion)?,
            eccentricity: f64_field("ECCENTRICITY", &row.eccentricity)?,
            inclination_deg: f64_field("INCLINATION", &row.inclination)?,
            ra_of_asc_node_deg: f64_field("RA_OF_ASC_NODE", &row.ra_of_asc_node)?,
            arg_of_pericenter_deg: f64_field("ARG_OF_PERICENTER", &row.arg_of_pericenter)?,
            mean_anomaly_deg: f64_field("MEAN_ANOMALY", &row.mean_anomaly)?,
            ephemeris_type: u8::try_from(u64_field("EPHEMERIS_TYPE", &row.ephemeris_type)?)
                .map_err(|_| GpParseError::InvalidField {
                    field: "EPHEMERIS_TYPE",
                    value: row.ephemeris_type,
                })?,
            classification_type: row.classification_type.trim().to_owned(),
            element_set_no: u64_field("ELEMENT_SET_NO", &row.element_set_no)?,
            rev_at_epoch: u64_field("REV_AT_EPOCH", &row.rev_at_epoch)?,
            bstar: f64_field("BSTAR", &row.bstar)?,
            mean_motion_dot_rev_day2: f64_field("MEAN_MOTION_DOT", &row.mean_motion_dot)?,
            mean_motion_ddot_rev_day3: f64_field("MEAN_MOTION_DDOT", &row.mean_motion_ddot)?,
        };
        record.validate()?;
        Ok(record)
    }
}

impl GpRecord {
    fn validate(&self) -> Result<(), GpParseError> {
        if self.catalog_id.0 == 0 {
            return Err(GpParseError::OutOfRange {
                field: "NORAD_CAT_ID",
                value: 0.0,
            });
        }
        if !(0.0..1.0).contains(&self.eccentricity) {
            return Err(GpParseError::OutOfRange {
                field: "ECCENTRICITY",
                value: self.eccentricity,
            });
        }
        if self.mean_motion_rev_day <= 0.0 {
            return Err(GpParseError::OutOfRange {
                field: "MEAN_MOTION",
                value: self.mean_motion_rev_day,
            });
        }
        if !(0.0..=180.0).contains(&self.inclination_deg) {
            return Err(GpParseError::OutOfRange {
                field: "INCLINATION",
                value: self.inclination_deg,
            });
        }
        Ok(())
    }
}

/// Parse a CelesTrak GP CSV response into validated records.
pub fn parse_gp_csv(csv: &str) -> Result<Vec<GpRecord>, GpParseError> {
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    reader
        .deserialize::<GpCsvRow>()
        .map(|row| GpRecord::try_from(row?))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ISS_CSV: &str = include_str!("../tests/fixtures/iss_gp.csv");
    const MULTI_CSV: &str = include_str!("../tests/fixtures/multi_gp.csv");

    #[test]
    fn parses_real_iss_gp_csv() {
        let records = match parse_gp_csv(ISS_CSV) {
            Ok(records) => records,
            Err(error) => panic!("ISS fixture should parse: {error}"),
        };
        assert_eq!(records.len(), 1);
        let iss = &records[0];
        assert_eq!(iss.object_name, "ISS (ZARYA)");
        assert_eq!(iss.object_id, "1998-067A");
        assert_eq!(iss.catalog_id, CatalogId(25544));
        assert_eq!(
            iss.epoch_utc
                .to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
            "2026-12-26T14:31:30.137088Z"
        );
        assert_eq!(iss.mean_motion_rev_day, 15.50006571);
        assert_eq!(iss.eccentricity, 0.00066129);
        assert_eq!(iss.inclination_deg, 51.6323);
        assert_eq!(iss.ra_of_asc_node_deg, 67.7086);
        assert_eq!(iss.arg_of_pericenter_deg, 170.2665);
        assert_eq!(iss.mean_anomaly_deg, 189.8454);
        assert_eq!(iss.ephemeris_type, 0);
        assert_eq!(iss.classification_type, "U");
        assert_eq!(iss.element_set_no, 999);
        assert_eq!(iss.rev_at_epoch, 60158);
        assert_eq!(iss.bstar, 0.00010363506);
        assert_eq!(iss.mean_motion_dot_rev_day2, 0.00005465);
        assert_eq!(iss.mean_motion_ddot_rev_day3, 0.0);
    }

    #[test]
    fn parses_multiple_records_and_six_digit_catalog_ids() {
        let records = match parse_gp_csv(MULTI_CSV) {
            Ok(records) => records,
            Err(error) => panic!("multi-object fixture should parse: {error}"),
        };
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].catalog_id, CatalogId(25544));
        assert_eq!(records[1].catalog_id, CatalogId(123_456));
        assert_eq!(records[1].object_name, "TEST OBJECT A");
        assert_eq!(records[2].catalog_id, CatalogId(98_765));
    }

    #[test]
    fn rejects_bad_epoch() {
        let bad = ISS_CSV.replace("2026-12-26T14:31:30.137088", "not-a-timestamp");
        let err = match parse_gp_csv(&bad) {
            Ok(_) => panic!("bad epoch must fail"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("EPOCH"), "{err}");
    }

    #[test]
    fn rejects_out_of_range_eccentricity() {
        let bad = ISS_CSV.replace(".00066129", "1.5");
        let err = match parse_gp_csv(&bad) {
            Ok(_) => panic!("high eccentricity must fail"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("ECCENTRICITY"), "{err}");
    }
}
