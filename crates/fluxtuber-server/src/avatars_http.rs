//! One stored avatar's whole file: saving it out, and putting back a changed copy under the
//! same id (the studio's costume editor changes pictures as well as the manifest).

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::http::{AppState, UPLOAD_CONTENT_TYPE, api_error, content_type, library_error};

/// Routes under `/api/avatars/{id}/file`.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/avatars/{id}/file", get(export).put(replace))
}

/// `GET /api/avatars/{id}/file`: the avatar's `.fluxtuber` file.
async fn export(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let result = state.library.read().await.export(&id);
    match result {
        Ok(bytes) => ([(header::CONTENT_TYPE, UPLOAD_CONTENT_TYPE)], bytes).into_response(),
        Err(e) => library_error(e),
    }
}

/// `PUT /api/avatars/{id}/file`: a changed copy of the avatar, kept under the same id so
/// everyone who uses it keeps it. Built-in avatars can not be replaced.
async fn replace(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if content_type(&headers) != UPLOAD_CONTENT_TYPE {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "wrong_content_type",
            UPLOAD_CONTENT_TYPE,
        );
    }
    let result = state.library.write().await.replace(&id, &body);
    match result {
        Ok(()) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => library_error(e),
    }
}
