//! `GET /api/backup`: the streamer's settings, avatars and effects in one file, without
//! passwords or keys (see `backup.rs`).

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::http::{AppState, api_error};

/// What a backup is sent as.
pub const BACKUP_CONTENT_TYPE: &str = "application/x-fluxtuber-backup";

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/backup", get(backup))
}

async fn backup(State(state): State<Arc<AppState>>) -> Response {
    let dir = state.library.read().await.dir().to_owned();
    // Reading every avatar and zipping is plain disk and CPU work; keep it off the async threads.
    let made = tokio::task::spawn_blocking(move || {
        let files = crate::backup::collect(&dir).map_err(|e| e.to_string())?;
        fluxtuber_format::backup::write(&files).map_err(|e| e.to_string())
    })
    .await;
    match made {
        Ok(Ok(bytes)) => (
            [
                (header::CONTENT_TYPE, BACKUP_CONTENT_TYPE),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"settings.fluxtuber-backup\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Ok(Err(e)) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "backup", e),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    }
}
