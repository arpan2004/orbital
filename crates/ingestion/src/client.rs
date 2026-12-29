//! CelesTrak GP download client.
//!
//! Usage policy (https://celestrak.org/usage-policy.php): download GP data at most
//! once per 2-hour update, and stop on any non-200 response (no automatic retry).

use std::time::{Duration, Instant};

use orbital_core::CatalogId;
use thiserror::Error;
use tokio::sync::Mutex;

use crate::{CELESTRAK_BASE_URL, InvalidGroup, gp_group_url_at, gp_url_at};

/// Minimum spacing between downloads, matching CelesTrak's 2-hour GP update cycle.
pub const MIN_DOWNLOAD_INTERVAL: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("CelesTrak rate limit: retry in {}s", remaining.as_secs())]
    RateLimited { remaining: Duration },
    #[error("CelesTrak returned HTTP {status}; stopping without retry")]
    NonSuccess { status: u16 },
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    InvalidGroup(#[from] InvalidGroup),
}

/// Downloads GP CSV text while enforcing the provider's usage policy.
///
/// `base_url` and `min_interval` are injectable so tests can use a local server
/// and never touch the live CelesTrak service.
pub struct CelesTrakClient {
    http: reqwest::Client,
    base_url: String,
    min_interval: Duration,
    last_download: Mutex<Option<Instant>>,
}

impl CelesTrakClient {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_base_url(CELESTRAK_BASE_URL, MIN_DOWNLOAD_INTERVAL)
    }

    pub fn with_base_url(
        base_url: impl Into<String>,
        min_interval: Duration,
    ) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder().build()?,
            base_url: base_url.into(),
            min_interval,
            last_download: Mutex::new(None),
        })
    }

    /// Fetch the GP CSV for one object. Returns the raw body for `parse_gp_csv`.
    pub async fn fetch_gp(&self, object: CatalogId) -> Result<String, FetchError> {
        self.download(&gp_url_at(&self.base_url, object)).await
    }

    /// Fetch the GP CSV for a whole CelesTrak group (e.g. `stations`).
    pub async fn fetch_gp_group(&self, group: &str) -> Result<String, FetchError> {
        let url = gp_group_url_at(&self.base_url, group)?;
        self.download(&url).await
    }

    /// Enforce the download interval, then stop on any non-200 response.
    async fn download(&self, url: &str) -> Result<String, FetchError> {
        {
            let last = self.last_download.lock().await;
            if let Some(at) = *last {
                let remaining = self
                    .min_interval
                    .saturating_sub(Instant::now().duration_since(at));
                if !remaining.is_zero() {
                    return Err(FetchError::RateLimited { remaining });
                }
            }
        }

        // Stamp before sending so even a failed attempt uses up the 2-hour slot.
        *self.last_download.lock().await = Some(Instant::now());

        let response = self.http.get(url).send().await?;
        let status = response.status();
        if status != reqwest::StatusCode::OK {
            return Err(FetchError::NonSuccess {
                status: status.as_u16(),
            });
        }
        Ok(response.text().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gp::parse_gp_csv;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const ISS_CSV: &str = include_str!("../tests/fixtures/iss_gp.csv");
    const MULTI_CSV: &str = include_str!("../tests/fixtures/multi_gp.csv");

    /// Minimal one-shot HTTP server serving a fixed status and body.
    async fn spawn_mock(status: u16, body: &'static str) -> Result<String, std::io::Error> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let response = format!(
            "HTTP/1.1 {status} TEST\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request).await;
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        Ok(format!("http://{addr}/NORAD/elements"))
    }

    #[tokio::test]
    async fn fetches_and_parses_gp_csv() -> Result<(), Box<dyn std::error::Error>> {
        let base = spawn_mock(200, ISS_CSV).await?;
        let client = CelesTrakClient::with_base_url(base, Duration::ZERO)?;
        let body = client.fetch_gp(CatalogId(25544)).await?;
        let records = parse_gp_csv(&body)?;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].catalog_id, CatalogId(25544));
        Ok(())
    }

    #[tokio::test]
    async fn stops_on_non_200() -> Result<(), Box<dyn std::error::Error>> {
        let base = spawn_mock(503, "").await?;
        let client = CelesTrakClient::with_base_url(base, Duration::ZERO)?;
        let err = match client.fetch_gp(CatalogId(25544)).await {
            Ok(_) => panic!("503 must fail"),
            Err(err) => err,
        };
        assert!(
            matches!(err, FetchError::NonSuccess { status: 503 }),
            "{err}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn fetches_and_parses_group_gp_csv() -> Result<(), Box<dyn std::error::Error>> {
        let base = spawn_mock(200, MULTI_CSV).await?;
        let client = CelesTrakClient::with_base_url(base, Duration::ZERO)?;
        let body = client.fetch_gp_group("stations").await?;
        let records = parse_gp_csv(&body)?;
        assert_eq!(records.len(), 3);
        assert_eq!(records[1].catalog_id, CatalogId(123_456));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_invalid_group_before_request() -> Result<(), Box<dyn std::error::Error>> {
        let base = spawn_mock(200, ISS_CSV).await?;
        let client = CelesTrakClient::with_base_url(base, Duration::ZERO)?;
        let err = match client.fetch_gp_group("active&FORMAT=json").await {
            Ok(_) => panic!("invalid group must fail"),
            Err(err) => err,
        };
        assert!(matches!(err, FetchError::InvalidGroup(_)), "{err}");
        Ok(())
    }

    #[tokio::test]
    async fn enforces_two_hour_interval() -> Result<(), Box<dyn std::error::Error>> {
        let base = spawn_mock(200, ISS_CSV).await?;
        let client = CelesTrakClient::with_base_url(base, MIN_DOWNLOAD_INTERVAL)?;
        let _ = client.fetch_gp(CatalogId(25544)).await?;
        let err = match client.fetch_gp(CatalogId(25544)).await {
            Ok(_) => panic!("second download inside the interval must fail"),
            Err(err) => err,
        };
        assert!(matches!(err, FetchError::RateLimited { .. }), "{err}");
        Ok(())
    }
}
