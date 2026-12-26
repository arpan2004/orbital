//! CelesTrak ingestion. Fetching and parsing are the Phase 1 exercise.
//!
//! Usage policy (https://celestrak.org/usage-policy.php): download GP data at
//! most once per 2-hour update, and stop on any non-200 response.

use orbital_core::CatalogId;

pub mod gp;

pub mod client;

/// Base URL for CelesTrak GP data.
pub const CELESTRAK_BASE_URL: &str = "https://celestrak.org/NORAD/elements";

/// GP query URL for one object at a given base, in CSV (CelesTrak's recommended format).
pub fn gp_url_at(base_url: &str, object: CatalogId) -> String {
    format!("{base_url}/gp.php?CATNR={}&FORMAT=csv", object.0)
}

/// GP query URL for one object, in CSV (CelesTrak's recommended format).
pub fn gp_url(object: CatalogId) -> String {
    gp_url_at(CELESTRAK_BASE_URL, object)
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
}
