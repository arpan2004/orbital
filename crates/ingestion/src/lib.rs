//! CelesTrak ingestion. Fetching and parsing are the Phase 1 exercise.
//!
//! Usage policy (https://celestrak.org/usage-policy.php): download GP data at
//! most once per 2-hour update, and stop on any non-200 response.

use orbital_core::CatalogId;
use thiserror::Error;

pub mod gp;

pub mod client;

/// Base URL for CelesTrak GP data.
pub const CELESTRAK_BASE_URL: &str = "https://celestrak.org/NORAD/elements";

/// CelesTrak group names are short lowercase tokens (e.g. `stations`, `active`,
/// `gps-ops`). Reject anything else so a group cannot inject extra query params.
#[derive(Debug, Error)]
#[error("invalid CelesTrak GP group {0:?}; expected lowercase letters, digits, '-' or '_'")]
pub struct InvalidGroup(pub String);

pub fn validate_group(group: &str) -> Result<(), InvalidGroup> {
    if group.is_empty()
        || group.len() > 32
        || !group
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(InvalidGroup(group.to_owned()));
    }
    Ok(())
}

/// GP query URL for one object at a given base, in CSV (CelesTrak's recommended format).
pub fn gp_url_at(base_url: &str, object: CatalogId) -> String {
    format!("{base_url}/gp.php?CATNR={}&FORMAT=csv", object.0)
}

/// GP query URL for one object, in CSV (CelesTrak's recommended format).
pub fn gp_url(object: CatalogId) -> String {
    gp_url_at(CELESTRAK_BASE_URL, object)
}

/// GP query URL for a whole group at a given base, in CSV.
pub fn gp_group_url_at(base_url: &str, group: &str) -> Result<String, InvalidGroup> {
    validate_group(group)?;
    Ok(format!("{base_url}/gp.php?GROUP={group}&FORMAT=csv"))
}

/// GP query URL for a whole group, in CSV.
pub fn gp_group_url(group: &str) -> Result<String, InvalidGroup> {
    gp_group_url_at(CELESTRAK_BASE_URL, group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_iss_url() {
        assert_eq!(
            gp_url(CatalogId(25544)),
            "https://celestrak.org/NORAD/elements/gp.php?CATNR=25544&FORMAT=csv"
        );
    }

    #[test]
    fn builds_group_url_and_rejects_injection() {
        let url = match gp_group_url("stations") {
            Ok(url) => url,
            Err(err) => panic!("valid group should build a URL: {err}"),
        };
        assert_eq!(
            url,
            "https://celestrak.org/NORAD/elements/gp.php?GROUP=stations&FORMAT=csv"
        );
        assert!(gp_group_url("active&CATNR=25544").is_err());
        assert!(gp_group_url("").is_err());
    }
}
