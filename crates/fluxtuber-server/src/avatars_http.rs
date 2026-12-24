//! One stored avatar's whole file: saving it out, putting back a changed copy under the same id
//! (the studio's costume editor changes pictures as well as the manifest), shrinking it to a
//! smaller canvas, and deleting it.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use fluxtuber_format::AvatarArchive;
use serde::Deserialize;
use serde_json::json;

use crate::http::{AppState, UPLOAD_CONTENT_TYPE, api_error, content_type, library_error};

/// Routes under `/api/avatars/{id}/file`.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/avatars/{id}/file", get(export).put(replace))
        .route("/api/avatars/{id}/shrink", post(shrink))
        .route("/api/avatars/{id}", delete(remove))
}

/// `DELETE /api/avatars/{id}`: deletes a stored avatar. A built-in one, or one somebody on
/// the list wears, is refused with `avatar_in_use` or `builtin_avatar`, so nobody is left
/// without a picture. The studio keeps the file a while to bring it back.
async fn remove(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let mut library = state.library.write().await;
    if library.avatar(&id).is_none() {
        return api_error(StatusCode::NOT_FOUND, "unknown_avatar", &id);
    }
    if id.starts_with("example-") {
        return api_error(StatusCode::CONFLICT, "builtin_avatar", &id);
    }
    if let Some(p) = library.roster().iter().find(|p| p.avatar == id) {
        let who = p.display_name.clone();
        return api_error(StatusCode::CONFLICT, "avatar_in_use", who);
    }
    let result = library.remove_avatar(&id);
    drop(library);
    match result {
        Ok(()) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct ShrinkTo {
    /// The longer side of the canvas afterwards, in pixels.
    side: u32,
}

/// `POST /api/avatars/{id}/shrink` with `{"side": 1080}`: scales the whole avatar down so the
/// longer side of its canvas is that many pixels, under the same id. Answers the canvas before
/// and after; an avatar that is already small enough stays as it is.
async fn shrink(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(to): Json<ShrinkTo>,
) -> Response {
    let Some(current) = state.library.read().await.avatar(&id) else {
        return api_error(StatusCode::NOT_FOUND, "unknown_avatar", &id);
    };
    // Scaling big pictures is plain CPU work; keep it off the async threads.
    let work = tokio::task::spawn_blocking(move || {
        let mut archive = AvatarArchive::clone(&current);
        let done = fluxtuber_import::shrink(&mut archive, to.side);
        done.map(|done| (done, (done.pictures > 0).then(|| archive.write())))
    })
    .await;
    let (done, bytes) = match work {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => return api_error(StatusCode::UNPROCESSABLE_ENTITY, "cannot_shrink", e),
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    };
    if let Some(bytes) = bytes {
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(e) => return library_error(e.into()),
        };
        if let Err(e) = state.library.write().await.replace(&id, &bytes) {
            return library_error(e);
        }
        state.hub.roster_changed();
    }
    let reply = json!({
        "before": { "width": done.before.0, "height": done.before.1 },
        "after": { "width": done.after.0, "height": done.after.1 },
        "pictures": done.pictures,
    });
    Json(reply).into_response()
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
