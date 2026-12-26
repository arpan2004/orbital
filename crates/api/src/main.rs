use api::db;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use common::{HealthResponse, LatestElementsResponse, ObjectSummary};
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
