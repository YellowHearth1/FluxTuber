//! Effect library routes (docs/effects/SPEC.md §6.2): the list, one effect's file and media
//! for the overlay, and adding, replacing, deleting and exporting the streamer's own effects.
//! Playing an effect is a redeem route (`POST /api/effects`).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::effects_lib::EffectsError;
use crate::http::{AppState, api_error, content_type};

/// Content type of an effect file upload. Like avatar uploads, a plain form on another
/// website can not send it, so no page can add effects behind the streamer's back.
pub const EFFECT_CONTENT_TYPE: &str = "application/x-fluxtuber-effect";

/// Routes under `/api/effects/…`; `GET /api/effects` is added with the redeem routes.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/effects/import", post(import))
        .route(
            "/api/effects/{id}",
            get(manifest).put(replace).delete(delete),
        )
        .route("/api/effects/{id}/media", get(media))
        .route("/api/effects/{id}/file", get(export))
        .route("/api/costumes", get(costumes))
}

/// `GET /api/costumes`: the costumes avatars wear now, so an overlay that reloads puts them
/// back on (docs/effects/SPEC.md §6.3).
async fn costumes(State(state): State<Arc<AppState>>) -> Response {
    Json(state.hub.costumes_now()).into_response()
}

/// `GET /api/effects`: every effect, built-ins first.
pub async fn list(State(state): State<Arc<AppState>>) -> Response {
    Json(state.redeems.effects.list()).into_response()
}

fn effects_error(e: EffectsError) -> Response {
    match e {
        EffectsError::NotFound => {
            api_error(StatusCode::NOT_FOUND, "unknown_effect", "no such effect")
        }
        EffectsError::Builtin => api_error(StatusCode::FORBIDDEN, "builtin_effect", e),
        EffectsError::InUse(ref rules) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "effect_in_use", "message": e.to_string(), "rules": rules })),
        )
            .into_response(),
        EffectsError::File(f) => api_error(StatusCode::UNPROCESSABLE_ENTITY, f.code(), f),
        EffectsError::Disk(d) => crate::http::library_error(d),
    }
}

fn wrong_type() -> Response {
    api_error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "wrong_content_type",
        EFFECT_CONTENT_TYPE,
    )
}

async fn manifest(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.redeems.effects.manifest(&id) {
        Some((json, rev)) => ([(header::ETAG, format!("\"{rev}\""))], Json(json)).into_response(),
        None => effects_error(EffectsError::NotFound),
    }
}

#[derive(Deserialize)]
struct MediaQuery {
    path: String,
}

async fn media(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(q): Query<MediaQuery>,
) -> Response {
    match state.redeems.effects.media(&id, &q.path) {
        // Every file was sniffed when it was added; `nosniff` keeps old browsers honest too.
        Ok((kind, bytes)) => (
            [
                (header::CONTENT_TYPE, kind.mime()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                (header::CACHE_CONTROL, "max-age=60"),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => effects_error(e),
    }
}

async fn import(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    if content_type(&headers) != EFFECT_CONTENT_TYPE {
        return wrong_type();
    }
    match state.redeems.effects.import(&body) {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))).into_response(),
        Err(e) => effects_error(e),
    }
}

async fn replace(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if content_type(&headers) != EFFECT_CONTENT_TYPE {
        return wrong_type();
    }
    match state.redeems.effects.replace(&id, &body) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => effects_error(e),
    }
}

async fn delete(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let used_by = state.redeems.rules_using(&id);
    match state.redeems.effects.delete(&id, used_by) {
        Ok(()) => {
            // Costume choices for a deleted effect would only sit in the file.
            if let Err(e) = state.redeems.forget_costume_choices(&id) {
                tracing::warn!("costume choices of {id}: {e}");
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => effects_error(e),
    }
}

async fn export(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.redeems.effects.export(&id) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, EFFECT_CONTENT_TYPE.to_owned()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{id}.fluxtuber-effect\""),
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => effects_error(e),
    }
}
