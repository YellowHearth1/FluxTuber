//! Scene layouts (`/api/layouts`, library/scenes.rs): where each person stands on an OBS scene
//! whose overlay link has `?layout=name`. The overlay reads them with `/api/state`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::http::{AppState, api_error, library_error};
use crate::library::scenes::Layout;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/layouts", get(list)).route(
        "/api/layouts/{name}",
        axum::routing::put(put).delete(delete),
    )
}

async fn list(State(state): State<Arc<AppState>>) -> Response {
    Json(state.library.read().await.scenes().clone()).into_response()
}

#[derive(Deserialize)]
struct Body {
    places: Layout,
}

async fn put(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(body): Json<Body>,
) -> Response {
    let saved = state.library.write().await.set_layout(&name, body.places);
    match saved {
        Ok(()) => {
            // Overlays read layouts with the stream list, so they read it again.
            state.hub.roster_changed();
            Json(state.library.read().await.scenes().clone()).into_response()
        }
        Err(e) => library_error(e),
    }
}

async fn delete(State(state): State<Arc<AppState>>, Path(name): Path<String>) -> Response {
    match state.library.write().await.remove_layout(&name) {
        Ok(true) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "not_found", "no such layout"),
        Err(e) => library_error(e),
    }
}
