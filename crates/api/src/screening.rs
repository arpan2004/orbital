//! Screening service: load stored GP elements, run baseline pair screening,
//! and persist runs and candidate close approaches.

use std::time::Instant;

use axum::http::StatusCode;
use chrono::{DateTime, Duration, Utc};
use common::{ConjunctionEventResponse, FrameName, ScreeningRunRequest, ScreeningRunResponse};
use ingestion::gp::GpRecord;
use orbital_core::CatalogId;
use propagation::Sgp4Propagator;
use screening::{
    ALGORITHM_VERSION, CandidateEvent, ElementSummary, ScreeningConfig, ScreeningError,
    screen_catalog, screen_pair,
};
use sqlx::{FromRow, PgPool, types::Json};
use thiserror::Error;

use crate::{db::StoreError, orbit};

const DEFAULT_WINDOW_HOURS: i64 = 6;
const MAX_WINDOW_HOURS: i64 = 24;
const DEFAULT_STEP_SECONDS: i64 = 60;
const MIN_STEP_SECONDS: i64 = 10;
pub(crate) const MAX_STEP_SECONDS: i64 = 600;
pub(crate) const DEFAULT_THRESHOLD_KM: f64 = 250.0;
pub(crate) const MAX_THRESHOLD_KM: f64 = 10_000.0;
pub(crate) const MAX_OBJECTS: usize = 200;
pub(crate) const MAX_EVENTS_PER_RUN: usize = 5_000;
pub(crate) const MAX_CONJUNCTION_LIMIT: i64 = 200;
pub(crate) const SOURCE: &str = "celestrak";

#[derive(Debug, Error)]
pub enum ScreeningServiceError {
    #[error("invalid screening request: {0}")]
    BadRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error(transparent)]
    Screening(#[from] screening::ScreeningError),
    #[error("propagation failed: {0}")]
    Propagation(#[from] propagation::PropagationError),
    #[error("database error: {0}")]
    Database(#[from] StoreError),
    #[error("database error: {0}")]
    Sql(#[from] sqlx::Error),
    #[error("integer conversion failed: {0}")]
    IntConversion(#[from] std::num::TryFromIntError),
}

impl ScreeningServiceError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Screening(screening::ScreeningError::InvalidConfig(_)) => StatusCode::BAD_REQUEST,
            Self::Propagation(propagation::PropagationError::InvalidWindow(_)) => {
                StatusCode::BAD_REQUEST
            }
            Self::Propagation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

#[derive(FromRow)]
struct LatestGpRow {
    catalog_id: i64,
    elements: Json<GpRecord>,
}

#[derive(FromRow)]
struct ScreeningRunRow {
    id: i64,
    started_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    window_start: DateTime<Utc>,
    window_end: DateTime<Utc>,
    step_seconds: i32,
    threshold_km: f64,
    algorithm_version: String,
    frame: String,
    source: String,
    objects_screened: i32,
    pairs_evaluated: i32,
    candidates_found: i32,
    status: String,
    duration_ms: Option<i32>,
    events_truncated: bool,
    error_summary: Option<String>,
}

impl TryFrom<ScreeningRunRow> for ScreeningRunResponse {
    type Error = StoreError;

    fn try_from(row: ScreeningRunRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            started_at: row.started_at,
            completed_at: row.completed_at,
            window_start: row.window_start,
            window_end: row.window_end,
            step_seconds: i64::from(row.step_seconds),
            threshold_km: row.threshold_km,
            algorithm_version: row.algorithm_version,
            frame: match row.frame.as_str() {
                "teme" => FrameName::Teme,
                "ecef" => FrameName::Ecef,
                other => {
                    return Err(StoreError::CatalogIdOutOfRange(format!(
                        "unknown screening frame {other}"
                    )));
                }
            },
            source: row.source,
            objects_screened: i64::from(row.objects_screened),
            pairs_evaluated: i64::from(row.pairs_evaluated),
            candidates_found: i64::from(row.candidates_found),
            status: row.status,
            duration_ms: row.duration_ms.map(i64::from),
            events_truncated: row.events_truncated,
            error_summary: row.error_summary,
        })
    }
}

#[derive(FromRow)]
struct ConjunctionRow {
    id: i64,
    screening_run_id: i64,
    catalog_id_a: i64,
    name_a: String,
    catalog_id_b: i64,
    name_b: String,
    time_of_closest_approach: DateTime<Utc>,
    min_separation_km: f64,
    relative_velocity_km_s: f64,
    element_epoch_a: DateTime<Utc>,
    element_epoch_b: DateTime<Utc>,
    threshold_km: f64,
    algorithm_version: String,
    shared_elements: bool,
}

impl TryFrom<ConjunctionRow> for ConjunctionEventResponse {
    type Error = StoreError;

    fn try_from(row: ConjunctionRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            screening_run_id: row.screening_run_id,
            catalog_id_a: u64::try_from(row.catalog_id_a)
                .map_err(|_| StoreError::CatalogIdOutOfRange(row.catalog_id_a.to_string()))?,
            name_a: row.name_a,
            catalog_id_b: u64::try_from(row.catalog_id_b)
                .map_err(|_| StoreError::CatalogIdOutOfRange(row.catalog_id_b.to_string()))?,
            name_b: row.name_b,
            time_of_closest_approach: row.time_of_closest_approach,
            min_separation_km: row.min_separation_km,
            relative_velocity_km_s: row.relative_velocity_km_s,
            element_epoch_a: row.element_epoch_a,
            element_epoch_b: row.element_epoch_b,
            threshold_km: row.threshold_km,
            algorithm_version: row.algorithm_version,
            shared_elements: row.shared_elements,
        })
    }
}

pub(crate) fn resolve_config(
    request: &ScreeningRunRequest,
) -> Result<ScreeningConfig, ScreeningServiceError> {
    let start_utc = request.start_utc.unwrap_or_else(Utc::now);
    let end_utc = request
        .end_utc
        .unwrap_or_else(|| start_utc + Duration::hours(DEFAULT_WINDOW_HOURS));
    let step_seconds = request.step_seconds.unwrap_or(DEFAULT_STEP_SECONDS);
    let threshold_km = request.threshold_km.unwrap_or(DEFAULT_THRESHOLD_KM);

    if end_utc < start_utc {
        return Err(ScreeningServiceError::BadRequest(
            "end_utc must not precede start_utc".into(),
        ));
    }
    if end_utc - start_utc > Duration::hours(MAX_WINDOW_HOURS) {
        return Err(ScreeningServiceError::BadRequest(format!(
            "screening window must not exceed {MAX_WINDOW_HOURS} hours"
        )));
    }
    if !(MIN_STEP_SECONDS..=MAX_STEP_SECONDS).contains(&step_seconds) {
        return Err(ScreeningServiceError::BadRequest(format!(
            "step_seconds must be between {MIN_STEP_SECONDS} and {MAX_STEP_SECONDS}"
        )));
    }
    if !threshold_km.is_finite() || threshold_km <= 0.0 || threshold_km > MAX_THRESHOLD_KM {
        return Err(ScreeningServiceError::BadRequest(format!(
            "threshold_km must be positive and at most {MAX_THRESHOLD_KM}"
        )));
    }
    Ok(ScreeningConfig {
        start_utc,
        end_utc,
        step_seconds,
        threshold_km,
        refine_tolerance_ms: 100,
    })
}

/// Load the newest GP record for every cataloged object.
pub(crate) async fn latest_gp_records(
    pool: &PgPool,
) -> Result<Vec<(u64, GpRecord)>, ScreeningServiceError> {
    let rows = sqlx::query_as::<_, LatestGpRow>(
        "SELECT DISTINCT ON (o.id) o.catalog_id, e.elements \
         FROM objects o JOIN orbital_elements e ON e.object_id = o.id \
         ORDER BY o.id, e.epoch DESC, e.id DESC",
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            let id = u64::try_from(row.catalog_id)
                .map_err(|_| StoreError::CatalogIdOutOfRange(row.catalog_id.to_string()))?;
            Ok((id, row.elements.0))
        })
        .collect()
}

/// Run one screening pass over the entire catalog and persist its events.
pub async fn run_screening(
    pool: &PgPool,
    request: &ScreeningRunRequest,
) -> Result<ScreeningRunResponse, ScreeningServiceError> {
    let config = resolve_config(request)?;
    let records = latest_gp_records(pool).await?;
    if records.is_empty() {
        return Err(ScreeningServiceError::BadRequest(
            "no catalog objects with GP elements".into(),
        ));
    }
    if records.len() > MAX_OBJECTS {
        return Err(ScreeningServiceError::BadRequest(format!(
            "{} objects exceeds the baseline screening limit of {MAX_OBJECTS}",
            records.len()
        )));
    }

    let elements = records
        .iter()
        .map(|(id, record)| Ok((CatalogId(*id), orbit::elements_from_record(record)?)))
        .collect::<Result<Vec<_>, orbit::OrbitError>>()
        .map_err(|error| ScreeningServiceError::BadRequest(format!("stored elements: {error}")))?;
    let propagator = Sgp4Propagator::from_elements(elements)?;
    let mut ids: Vec<CatalogId> = records.iter().map(|(id, _)| CatalogId(*id)).collect();
    ids.sort_unstable();
    let pairs_evaluated = ids.len() * (ids.len() - 1) / 2;

    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO screening_runs \
         (window_start, window_end, step_seconds, threshold_km, algorithm_version, frame, source, \
          objects_screened, pairs_evaluated, status) \
         VALUES ($1, $2, $3, $4, $5, 'teme', $6, $7, $8, 'running') \
         RETURNING id",
    )
    .bind(config.start_utc)
    .bind(config.end_utc)
    .bind(i32::try_from(config.step_seconds)?)
    .bind(config.threshold_km)
    .bind(ALGORITHM_VERSION)
    .bind(SOURCE)
    .bind(i32::try_from(ids.len())?)
    .bind(i32::try_from(pairs_evaluated)?)
    .fetch_one(pool)
    .await?;

    let records_by_id: std::collections::HashMap<u64, &GpRecord> =
        records.iter().map(|(id, record)| (*id, record)).collect();

    let started = Instant::now();
    match screen_catalog(&propagator, &ids, &config) {
        Ok(events) => {
            let mut tx = pool.begin().await?;
            for event in events.iter().take(MAX_EVENTS_PER_RUN) {
                let shared = records_by_id
                    .get(&event.object_a.0)
                    .zip(records_by_id.get(&event.object_b.0))
                    .is_some_and(|(a, b)| same_orbital_elements(a, b));
                insert_event(&mut tx, run_id, event, shared).await?;
            }
            sqlx::query(
                "UPDATE screening_runs \
                 SET completed_at = now(), status = 'ok', candidates_found = $2, duration_ms = $3, \
                     events_truncated = $4 \
                 WHERE id = $1",
            )
            .bind(run_id)
            .bind(i32::try_from(events.len())?)
            .bind(i32::try_from(started.elapsed().as_millis())?)
            .bind(events.len() > MAX_EVENTS_PER_RUN)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
        }
        Err(error) => {
            let summary = error.to_string();
            sqlx::query(
                "UPDATE screening_runs \
                 SET completed_at = now(), status = 'error', error_summary = $2, duration_ms = $3 \
                 WHERE id = $1",
            )
            .bind(run_id)
            .bind(summary)
            .bind(i32::try_from(started.elapsed().as_millis())?)
            .execute(pool)
            .await?;
            return Err(error.into());
        }
    }
    get_screening_run(pool, run_id).await
}

/// Run screening with progress callback, supporting parallel execution and coarse filtering.
pub async fn run_screening_with_progress<F>(
    propagator: &Sgp4Propagator,
    ids: &[CatalogId],
    config: &ScreeningConfig,
    element_summaries: Option<&std::collections::HashMap<CatalogId, ElementSummary>>,
    mut progress_cb: F,
) -> Result<Vec<CandidateEvent>, ScreeningServiceError>
where
    F: FnMut(usize, usize, Option<&str>),
{
    use rayon::iter::IntoParallelRefIterator;
    use rayon::prelude::*;

    config.validate()?;

    let pairs: Vec<(CatalogId, CatalogId)> = if let Some(summaries) = element_summaries {
        ids.iter()
            .enumerate()
            .flat_map(|(i, &a)| {
                ids[i + 1..]
                    .iter()
                    .filter_map(move |&b| {
                        if let (Some(sa), Some(sb)) = (summaries.get(&a), summaries.get(&b)) {
                            if screening::coarse_pair_filter(sa, sb, config.threshold_km) {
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
            .collect()
    } else {
        ids.iter()
            .enumerate()
            .flat_map(|(i, &a)| {
                ids[i + 1..]
                    .iter()
                    .map(move |&b| (a, b))
                    .collect::<Vec<_>>()
            })
            .collect()
    };

    let total_pairs = pairs.len();
    let mut events = Vec::new();
    let mut done = 0;

    // Process in batches to allow progress updates
    for chunk in pairs.chunks(100) {
        let chunk_events: Result<Vec<Vec<CandidateEvent>>, ScreeningError> = chunk
            .par_iter()
            .map(|&(a, b)| screen_pair(propagator, a, b, config))
            .collect();

        for ev in chunk_events? {
            events.extend(ev);
        }

        done += chunk.len();
        let current_pair = chunk.last().map(|(a, b)| format!("{}/{}", a.0, b.0));
        progress_cb(done, total_pairs, current_pair.as_deref());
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

/// Two catalog entries can share one GP element set (e.g. docked spacecraft).
/// CelesTrak still gives each object its own name, international designator and
/// revolution count, so compare only the orbital elements and drag parameters.
fn same_orbital_elements(a: &GpRecord, b: &GpRecord) -> bool {
    let mut left = a.clone();
    let mut right = b.clone();
    for record in [&mut left, &mut right] {
        record.object_name.clear();
        record.object_id.clear();
        record.catalog_id = CatalogId(0);
        record.rev_at_epoch = 0;
    }
    left == right
}

pub(crate) async fn insert_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    run_id: i64,
    event: &CandidateEvent,
    shared_elements: bool,
) -> Result<(), ScreeningServiceError> {
    sqlx::query(
        "INSERT INTO conjunction_events \
         (screening_run_id, catalog_id_a, catalog_id_b, time_of_closest_approach, \
          min_separation_km, relative_velocity_km_s, element_epoch_a, element_epoch_b, \
          threshold_km, algorithm_version, shared_elements) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(run_id)
    .bind(i64::try_from(event.object_a.0)?)
    .bind(i64::try_from(event.object_b.0)?)
    .bind(event.time_of_closest_approach)
    .bind(event.min_separation_km)
    .bind(event.relative_velocity_km_s)
    .bind(event.element_epoch_a)
    .bind(event.element_epoch_b)
    .bind(event.threshold_km)
    .bind(event.algorithm_version)
    .bind(shared_elements)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn get_screening_run(
    pool: &PgPool,
    id: i64,
) -> Result<ScreeningRunResponse, ScreeningServiceError> {
    let row = sqlx::query_as::<_, ScreeningRunRow>("SELECT * FROM screening_runs WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ScreeningServiceError::NotFound(format!("screening run {id} not found")))?;
    Ok(ScreeningRunResponse::try_from(row)?)
}

pub async fn list_screening_runs(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<ScreeningRunResponse>, ScreeningServiceError> {
    let rows = sqlx::query_as::<_, ScreeningRunRow>(
        "SELECT * FROM screening_runs ORDER BY id DESC LIMIT $1",
    )
    .bind(limit.clamp(1, 50))
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(ScreeningRunResponse::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

#[derive(Debug, Default)]
pub struct ConjunctionFilter {
    pub run_id: Option<i64>,
    pub max_separation_km: Option<f64>,
    pub limit: i64,
}

/// List candidate close approaches, defaulting to the most recent successful run.
pub async fn list_conjunctions(
    pool: &PgPool,
    filter: &ConjunctionFilter,
) -> Result<Vec<ConjunctionEventResponse>, ScreeningServiceError> {
    if let Some(max_km) = filter.max_separation_km
        && (!max_km.is_finite() || max_km <= 0.0)
    {
        return Err(ScreeningServiceError::BadRequest(
            "max_separation_km must be positive and finite".into(),
        ));
    }
    let limit = if filter.limit <= 0 {
        50
    } else {
        filter.limit.min(MAX_CONJUNCTION_LIMIT)
    };
    let rows = sqlx::query_as::<_, ConjunctionRow>(
        "SELECT c.id, c.screening_run_id, c.catalog_id_a, oa.name AS name_a, \
                c.catalog_id_b, ob.name AS name_b, c.time_of_closest_approach, \
                c.min_separation_km, c.relative_velocity_km_s, \
                c.element_epoch_a, c.element_epoch_b, c.threshold_km, c.algorithm_version, \
                c.shared_elements \
         FROM conjunction_events c \
         JOIN objects oa ON oa.catalog_id = c.catalog_id_a \
         JOIN objects ob ON ob.catalog_id = c.catalog_id_b \
         WHERE c.screening_run_id = COALESCE(\
             $1, (SELECT id FROM screening_runs WHERE status = 'ok' ORDER BY id DESC LIMIT 1)) \
           AND ($2::double precision IS NULL OR c.min_separation_km <= $2) \
         ORDER BY c.min_separation_km ASC, c.time_of_closest_approach ASC \
         LIMIT $3",
    )
    .bind(filter.run_id)
    .bind(filter.max_separation_km)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(ConjunctionEventResponse::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::ScreeningRunRequest;

    fn record(catalog_id: u64, rev_at_epoch: u64) -> Result<GpRecord, Box<dyn std::error::Error>> {
        Ok(GpRecord {
            object_name: format!("OBJECT {catalog_id}"),
            object_id: "1998-067A".into(),
            catalog_id: CatalogId(catalog_id),
            epoch_utc: DateTime::parse_from_rfc3339("2026-12-27T15:16:57Z")?.with_timezone(&Utc),
            mean_motion_rev_day: 15.50019224,
            eccentricity: 0.00065181,
            inclination_deg: 51.6323,
            ra_of_asc_node_deg: 120.0,
            arg_of_pericenter_deg: 80.0,
            mean_anomaly_deg: 10.0,
            ephemeris_type: 0,
            classification_type: "U".into(),
            element_set_no: 999,
            rev_at_epoch,
            bstar: 0.000099677441,
            mean_motion_dot_rev_day2: 0.0,
            mean_motion_ddot_rev_day3: 0.0,
        })
    }

    #[test]
    fn detects_shared_gp_elements_despite_identity_fields() -> Result<(), Box<dyn std::error::Error>>
    {
        let a = record(25544, 60174)?;
        let b = record(49044, 58753)?;
        assert!(same_orbital_elements(&a, &b));
        let mut different = b.clone();
        different.mean_motion_rev_day = 15.6;
        assert!(!same_orbital_elements(&a, &different));
        Ok(())
    }

    #[test]
    fn bounds_screening_requests() -> Result<(), Box<dyn std::error::Error>> {
        let now = Utc::now();
        let config = resolve_config(&ScreeningRunRequest {
            start_utc: Some(now),
            end_utc: Some(now + Duration::hours(6)),
            step_seconds: Some(60),
            threshold_km: Some(250.0),
        })?;
        assert_eq!(config.step_seconds, 60);
        assert_eq!(config.threshold_km, 250.0);
        assert!(matches!(
            resolve_config(&ScreeningRunRequest {
                end_utc: Some(now + Duration::hours(25)),
                ..Default::default()
            }),
            Err(ScreeningServiceError::BadRequest(_))
        ));
        assert!(matches!(
            resolve_config(&ScreeningRunRequest {
                threshold_km: Some(-1.0),
                ..Default::default()
            }),
            Err(ScreeningServiceError::BadRequest(_))
        ));
        Ok(())
    }
}
