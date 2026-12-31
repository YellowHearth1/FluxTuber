//! Bringing avatars in from other programs and drawings (`POST /api/import`), and the empty
//! layered drawing to start from (`GET /api/drawing-template`).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::http::{AppState, IMPORT_CONTENT_TYPE, api_error, content_type, library_error};

/// Routes for importing and the drawing template.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/import", post(import_avatar))
        .route("/api/drawing-template", get(drawing_template))
}

/// Query of `POST /api/import`.
#[derive(Debug, Deserialize)]
struct ImportQuery {
    /// Avatar name when the file carries none; usually the picked file's name.
    #[serde(default)]
    name: String,
}

async fn import_avatar(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if content_type(&headers) != IMPORT_CONTENT_TYPE {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "wrong_content_type",
            IMPORT_CONTENT_TYPE,
        );
    }
    // Unpacking and converting is plain CPU work; keep it off the async threads.
    let converted = tokio::task::spawn_blocking(move || {
        fluxtuber_import::import_any(&body, &query.name).map(|(source, mut imported)| {
            fluxtuber_import::trim_rig(&mut imported.archive);
            (source, imported)
        })
    })
    .await;
    let (source, imported) = match converted {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => return import_error(e),
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    };
    let parts = fluxtuber_import::found_parts(&imported.archive);
    let canvas = imported.archive.manifest.canvas;
    let added = state.library.write().await.add_archive(imported.archive);
    match added {
        Ok(id) => {
            state.hub.roster_changed();
            let reply = json!({
                "id": id,
                "source": source,
                "warnings": imported.warnings,
                "parts": parts,
                "canvas": canvas,
            });
            (StatusCode::CREATED, Json(reply)).into_response()
        }
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct TemplateQuery {
    /// "uk" for Ukrainian layer names; anything else gives English ones.
    #[serde(default)]
    lang: String,
    /// Canvas side in pixels, one of `fluxtuber_import::ora::TEMPLATE_SIDES`; others give 1080.
    #[serde(default)]
    side: u32,
    /// The short template: the body and two mouths.
    #[serde(default)]
    simple: bool,
}

/// An empty layered drawing to start from, with one named layer per part (`.ora`).
async fn drawing_template(Query(q): Query<TemplateQuery>) -> Response {
    // Making the empty layers of an 8K canvas takes a moment, so it runs off the async threads.
    let made = tokio::task::spawn_blocking(move || {
        fluxtuber_import::ora::template(&q.lang, q.side, q.simple)
    })
    .await;
    let Ok(made) = made else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "template");
    };
    match made {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "image/openraster"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"fluxtuber-template.ora\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    }
}

fn import_error(e: fluxtuber_import::ImportError) -> Response {
    let reply = json!({
        "error": e.code(),
        "message": e.to_string(),
        "picture": e.missing_picture(),
    });
    (StatusCode::UNPROCESSABLE_ENTITY, Json(reply)).into_response()
}
