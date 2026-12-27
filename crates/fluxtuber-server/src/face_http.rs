//! `GET` and `PUT /api/face`: face tracking, for the settings window; `POST
//! /api/face/straight` takes the head as it is now as sitting straight. For FluxTuber's own
//! tracking, `GET /api/face/cameras` lists the cameras and `POST /api/face/models` downloads the
//! model files that are missing.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::face::{self, Settings};
use crate::http::{AppState, api_error, library_error, stored_id};
use crate::library::valid_fluxer_id;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/face", get(view).put(change))
        .route("/api/face/straight", post(straight))
        .route("/api/face/cameras", get(cameras))
        .route("/api/face/models", post(fetch_models))
}

fn summary(state: &AppState) -> Value {
    json!({
        "settings": state.face.settings(),
        "status": state.face.status(),
        "models": state.face.models(),
        "camera_built_in": cfg!(feature = "camera"),
    })
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(summary(&state)).into_response()
}

async fn change(State(state): State<Arc<AppState>>, Json(mut body): Json<Settings>) -> Response {
    if let Some(id) = body.person.take() {
        let id = stored_id(&state, id);
        if !valid_fluxer_id(&id) {
            return crate::http::bad_fluxer_id();
        }
        body.person = Some(id);
    }
    if let Err(e) = state.face.set(body) {
        return library_error(e);
    }
    face::apply(&state).await;
    Json(summary(&state)).into_response()
}

async fn straight(State(state): State<Arc<AppState>>) -> Response {
    match state.face.straighten() {
        Ok(true) => Json(summary(&state)).into_response(),
        Ok(false) => api_error(
            StatusCode::CONFLICT,
            "no_face",
            "no face came in the last two seconds",
        ),
        Err(e) => library_error(e),
    }
}

async fn cameras() -> Response {
    #[cfg(feature = "camera")]
    let list = tokio::task::spawn_blocking(face::camera::list)
        .await
        .unwrap_or_default();
    #[cfg(not(feature = "camera"))]
    let list: Vec<Value> = Vec::new();
    Json(json!({ "cameras": list })).into_response()
}

#[derive(Debug, serde::Deserialize)]
struct FetchBody {
    /// Also the slower, more exact landmark model.
    #[serde(default)]
    exact: bool,
}

async fn fetch_models(State(state): State<Arc<AppState>>, Json(body): Json<FetchBody>) -> Response {
    match state.face.fetch_models(body.exact).await {
        Ok(()) => {
            // A camera that waited for its models starts now.
            face::apply(&state).await;
            Json(summary(&state)).into_response()
        }
        Err(e) => api_error(StatusCode::BAD_GATEWAY, "models_not_fetched", &e),
    }
}
