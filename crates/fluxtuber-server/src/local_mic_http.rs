//! `GET` and `PUT /api/local-mic`: the microphone in the program, for the settings window.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::http::{AppState, api_error, library_error, stored_id};
use crate::library::valid_fluxer_id;
use crate::local_mic::{self, Settings};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/local-mic", get(view).put(change))
}

fn summary(state: &AppState) -> Value {
    let mic = &state.local_mic;
    json!({
        "available": local_mic::AVAILABLE,
        "devices": mic.devices(),
        "settings": mic.settings(),
        "status": mic.status(),
        "level": mic.level(),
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
    if body.enabled && !local_mic::AVAILABLE {
        return api_error(
            StatusCode::CONFLICT,
            "no_local_mic",
            "this FluxTuber was built without the microphone",
        );
    }
    if let Err(e) = state.local_mic.set(body) {
        return library_error(e);
    }
    local_mic::apply(&state);
    Json(summary(&state)).into_response()
}
