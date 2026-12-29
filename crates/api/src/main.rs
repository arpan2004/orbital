use api::{AppState, db, jobs, orbit, screening, ws};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use common::{
    ConjunctionEventResponse, FrameName, HealthResponse, LatestElementsResponse, ObjectSummary,
    ScreeningRunRequest, ScreeningRunResponse, StateResponse, TrajectoryResponse,
};
use serde::Deserialize;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let bind = std::env::var("API_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1:6379".into());

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;

    let redis_client = redis::Client::open(redis_url)?;
    let (job_progress_tx, _job_progress_rx) = broadcast::channel(100);

    let state = Arc::new(AppState {
        db: pool.clone(),
        redis: redis_client.clone(),
        job_progress_tx,
    });

    // Start background job worker
    let worker_state = state.clone();
    let (shutdown_tx, shutdown_rx) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        jobs::run_job_worker(
            worker_state.db.clone(),
            worker_state.redis.clone(),
            shutdown_rx,
        )
        .await;
    });

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/objects", get(list_objects))
        .route("/api/v1/objects/{catalog_id}/elements", get(get_elements))
        .route("/api/v1/objects/{catalog_id}/state", get(get_state))
        .route(
            "/api/v1/objects/{catalog_id}/trajectory",
            get(get_trajectory),
        )
        .route(
            "/api/v1/objects/{catalog_id}/historical",
            get(get_historical_trajectory),
        )
        .route(
            "/api/v1/screenings",
            post(start_screening).get(list_screenings),
        )
        .route("/api/v1/screenings/{id}", get(get_screening))
        .route("/api/v1/conjunctions", get(list_conjunctions))
        .route("/api/v1/jobs", post(create_job))
        .route("/api/v1/jobs/{id}", get(get_job))
        .route("/api/v1/jobs/{id}", axum::routing::delete(cancel_job))
        .route("/ws/jobs/{id}", get(ws::job_progress_ws))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on http://{bind}");

    let shutdown_signal = async move {
        let _ = tokio::signal::ctrl_c().await;
        let _ = shutdown_tx.send(()).await;
    };

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal)
        .await?;
    Ok(())
}

async fn health(State(state): State<Arc<AppState>>) -> (StatusCode, Json<HealthResponse>) {
    let (code, status, database) = match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "ok", "up"),
        Err(error) => {
            tracing::error!(%error, "database check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "degraded", "down")
        }
    };
    (code, Json(HealthResponse { status, database }))
}

async fn list_objects(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ObjectSummary>>, StatusCode> {
    db::list_objects(&state.db)
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, "failed to list objects");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

async fn get_elements(
    State(state): State<Arc<AppState>>,
    Path(catalog_id): Path<u64>,
) -> Result<Json<LatestElementsResponse>, StatusCode> {
    match db::latest_elements(&state.db, catalog_id).await {
        Ok(Some(response)) => Ok(Json(response)),
        Ok(None) => Err(StatusCode::NOT_FOUND),
        Err(error) => {
            tracing::error!(%error, %catalog_id, "failed to load elements");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[derive(Deserialize)]
struct StateQuery {
    time: Option<DateTime<Utc>>,
    #[serde(default)]
    frame: FrameName,
}

#[derive(Deserialize)]
struct TrajectoryQuery {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    #[serde(default = "default_step_seconds")]
    step_seconds: i64,
    #[serde(default)]
    frame: FrameName,
}

fn default_step_seconds() -> i64 {
    60
}

async fn get_state(
    State(state): State<Arc<AppState>>,
    Path(catalog_id): Path<u64>,
    Query(query): Query<StateQuery>,
) -> Result<Json<StateResponse>, StatusCode> {
    let time = query.time.unwrap_or_else(Utc::now);
    orbit::get_state(&state.db, catalog_id, time, query.frame)
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, %catalog_id, "failed to propagate state");
            error.status()
        })
}

async fn get_trajectory(
    State(state): State<Arc<AppState>>,
    Path(catalog_id): Path<u64>,
    Query(query): Query<TrajectoryQuery>,
) -> Result<Json<TrajectoryResponse>, StatusCode> {
    orbit::get_trajectory(
        &state.db,
        catalog_id,
        query.start,
        query.end,
        query.step_seconds,
        query.frame,
    )
    .await
    .map(Json)
    .map_err(|error| {
        tracing::error!(%error, %catalog_id, "failed to sample trajectory");
        error.status()
    })
}

async fn get_historical_trajectory(
    State(state): State<Arc<AppState>>,
    Path(catalog_id): Path<u64>,
    Query(query): Query<TrajectoryQuery>,
) -> Result<Json<TrajectoryResponse>, StatusCode> {
    orbit::get_historical_trajectory(
        &state.db,
        catalog_id,
        query.start,
        query.end,
        query.step_seconds,
        query.frame,
    )
    .await
    .map(Json)
    .map_err(|error| {
        tracing::error!(%error, %catalog_id, "failed to sample historical trajectory");
        error.status()
    })
}

async fn start_screening(
    State(state): State<Arc<AppState>>,
    Json(request): Json<ScreeningRunRequest>,
) -> Result<(StatusCode, Json<ScreeningRunResponse>), StatusCode> {
    screening::run_screening(&state.db, &request)
        .await
        .map(|run| (StatusCode::CREATED, Json(run)))
        .map_err(|error| {
            tracing::error!(%error, "screening failed");
            error.status()
        })
}

#[derive(Deserialize)]
struct RunsQuery {
    limit: Option<i64>,
}

async fn list_screenings(
    State(state): State<Arc<AppState>>,
    Query(query): Query<RunsQuery>,
) -> Result<Json<Vec<ScreeningRunResponse>>, StatusCode> {
    screening::list_screening_runs(&state.db, query.limit.unwrap_or(10))
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, "failed to list screening runs");
            error.status()
        })
}

async fn get_screening(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<ScreeningRunResponse>, StatusCode> {
    screening::get_screening_run(&state.db, id)
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, %id, "failed to load screening run");
            error.status()
        })
}

#[derive(Deserialize)]
struct ConjunctionsQuery {
    run_id: Option<i64>,
    max_separation_km: Option<f64>,
    limit: Option<i64>,
}

async fn list_conjunctions(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ConjunctionsQuery>,
) -> Result<Json<Vec<ConjunctionEventResponse>>, StatusCode> {
    screening::list_conjunctions(
        &state.db,
        &screening::ConjunctionFilter {
            run_id: query.run_id,
            max_separation_km: query.max_separation_km,
            limit: query.limit.unwrap_or(50),
        },
    )
    .await
    .map(Json)
    .map_err(|error| {
        tracing::error!(%error, "failed to list conjunctions");
        error.status()
    })
}

// Job queue endpoints

#[derive(Deserialize)]
struct CreateJobRequest {
    request: ScreeningRunRequest,
    #[serde(default)]
    use_parallel: bool,
}

async fn create_job(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CreateJobRequest>,
) -> Result<(StatusCode, Json<jobs::JobProgress>), StatusCode> {
    let job_payload = jobs::ScreeningJobPayload {
        request: payload.request,
        use_parallel: payload.use_parallel,
    };
    let job_id = jobs::create_screening_job(&state.db, job_payload)
        .await
        .map_err(|error| {
            tracing::error!(%error, "failed to create job");
            error.status()
        })?;
    let progress = jobs::get_job(&state.db, job_id).await.map_err(|error| {
        tracing::error!(%error, "failed to get job");
        error.status()
    })?;
    Ok((StatusCode::CREATED, Json(progress)))
}

async fn get_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> Result<Json<jobs::JobProgress>, StatusCode> {
    jobs::get_job(&state.db, id)
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, %id, "failed to get job");
            error.status()
        })
}

async fn cancel_job(
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> Result<StatusCode, StatusCode> {
    jobs::cancel_job(&state.db, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(|error| {
            tracing::error!(%error, %id, "failed to cancel job");
            error.status()
        })
}
