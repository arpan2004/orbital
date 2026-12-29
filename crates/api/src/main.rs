use api::{db, orbit, screening};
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
use sqlx::{PgPool, postgres::PgPoolOptions};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let bind = std::env::var("API_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;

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
            "/api/v1/screenings",
            post(start_screening).get(list_screenings),
        )
        .route("/api/v1/screenings/{id}", get(get_screening))
        .route("/api/v1/conjunctions", get(list_conjunctions))
        .with_state(pool);
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("listening on http://{bind}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

async fn health(State(pool): State<PgPool>) -> (StatusCode, Json<HealthResponse>) {
    let (code, status, database) = match sqlx::query("SELECT 1").execute(&pool).await {
        Ok(_) => (StatusCode::OK, "ok", "up"),
        Err(error) => {
            tracing::error!(%error, "database check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "degraded", "down")
        }
    };
    (code, Json(HealthResponse { status, database }))
}

async fn list_objects(State(pool): State<PgPool>) -> Result<Json<Vec<ObjectSummary>>, StatusCode> {
    db::list_objects(&pool).await.map(Json).map_err(|error| {
        tracing::error!(%error, "failed to list objects");
        StatusCode::INTERNAL_SERVER_ERROR
    })
}

async fn get_elements(
    State(pool): State<PgPool>,
    Path(catalog_id): Path<u64>,
) -> Result<Json<LatestElementsResponse>, StatusCode> {
    match db::latest_elements(&pool, catalog_id).await {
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
    State(pool): State<PgPool>,
    Path(catalog_id): Path<u64>,
    Query(query): Query<StateQuery>,
) -> Result<Json<StateResponse>, StatusCode> {
    let time = query.time.unwrap_or_else(Utc::now);
    orbit::get_state(&pool, catalog_id, time, query.frame)
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, %catalog_id, "failed to propagate state");
            error.status()
        })
}

async fn get_trajectory(
    State(pool): State<PgPool>,
    Path(catalog_id): Path<u64>,
    Query(query): Query<TrajectoryQuery>,
) -> Result<Json<TrajectoryResponse>, StatusCode> {
    orbit::get_trajectory(
        &pool,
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

async fn start_screening(
    State(pool): State<PgPool>,
    Json(request): Json<ScreeningRunRequest>,
) -> Result<(StatusCode, Json<ScreeningRunResponse>), StatusCode> {
    screening::run_screening(&pool, &request)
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
    State(pool): State<PgPool>,
    Query(query): Query<RunsQuery>,
) -> Result<Json<Vec<ScreeningRunResponse>>, StatusCode> {
    screening::list_screening_runs(&pool, query.limit.unwrap_or(10))
        .await
        .map(Json)
        .map_err(|error| {
            tracing::error!(%error, "failed to list screening runs");
            error.status()
        })
}

async fn get_screening(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<ScreeningRunResponse>, StatusCode> {
    screening::get_screening_run(&pool, id)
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
    State(pool): State<PgPool>,
    Query(query): Query<ConjunctionsQuery>,
) -> Result<Json<Vec<ConjunctionEventResponse>>, StatusCode> {
    screening::list_conjunctions(
        &pool,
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
