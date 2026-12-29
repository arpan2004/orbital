//! WebSocket handlers for real-time job progress updates.

use axum::{
    extract::{Path, State, ws::WebSocketUpgrade},
    response::Response,
};
use std::sync::Arc;
use tracing::{debug, warn};

use crate::AppState;
use crate::jobs::{JobProgress, JobStatus};

/// WebSocket endpoint for job progress updates.
/// Connect to `/ws/jobs/{job_id}` to receive progress updates.
pub async fn job_progress_ws(
    ws: WebSocketUpgrade,
    Path(job_id): Path<uuid::Uuid>,
    State(state): State<Arc<AppState>>,
) -> Response {
    ws.on_upgrade(move |socket| handle_job_ws(socket, job_id, state))
}

async fn handle_job_ws(
    mut socket: axum::extract::ws::WebSocket,
    job_id: uuid::Uuid,
    state: Arc<AppState>,
) {
    let mut rx = state.job_progress_tx.subscribe();

    // Send initial status
    if let Ok(progress) = crate::jobs::get_job(&state.db, job_id).await {
        #[allow(clippy::collapsible_if)]
        if let Ok(json) = serde_json::to_string(&progress) {
            let _ = socket
                .send(axum::extract::ws::Message::Text(json.into()))
                .await;
        }
    }

    loop {
        tokio::select! {
            msg = rx.recv() => {
                match msg {
                    Ok(progress) if progress.job_id == job_id => {
                        if let Ok(json) = serde_json::to_string(&progress)
                            && socket.send(axum::extract::ws::Message::Text(json.into())).await.is_err()
                        {
                            debug!("websocket send failed, client disconnected");
                            break;
                        }
                        if matches!(progress.status, JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled) {
                            break;
                        }
                    }
                    Ok(_) => {} // other job, ignore
                    Err(e) => {
                        warn!(%e, "websocket channel closed");
                        break;
                    }
                }
            }
            ws_msg = socket.recv() => {
                match ws_msg {
                    Some(Ok(_)) => {} // ignore client messages
                    Some(Err(e)) => {
                        warn!(%e, "websocket error");
                        break;
                    }
                    None => {
                        debug!("websocket closed by client");
                        break;
                    }
                }
            }
        }
    }
}

/// Broadcast job progress to all connected WebSocket clients.
pub fn broadcast_job_progress(state: &AppState, progress: JobProgress) {
    if state.job_progress_tx.send(progress).is_err() {
        debug!("no active websocket listeners for job progress");
    }
}
