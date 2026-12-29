//! API library: database access shared by the HTTP server and ingestion CLI.

pub mod db;
pub mod jobs;
pub mod orbit;
pub mod screening;
pub mod ws;

use crate::jobs::JobProgress;
use redis::Client;
use sqlx::PgPool;
use tokio::sync::broadcast;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: Client,
    pub job_progress_tx: broadcast::Sender<JobProgress>,
}
