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
    Router::new()
        .route("/api/local-mic", get(view).put(change))
        .route("/api/local-mic/vowels", axum::routing::delete(clear_vowels))
        .route("/api/local-mic/quiet", axum::routing::post(measure_quiet))
        .route(
            "/api/local-mic/vowels/{vowel}",
            axum::routing::post(store_vowel),
        )
}

fn summary(state: &AppState) -> Value {
    let mic = &state.local_mic;
    json!({
        "available": local_mic::AVAILABLE,
        "devices": mic.devices(),
        "settings": mic.settings(),
        "status": mic.status(),
        "level": mic.level(),
        "vowels": mic.vowel_view(),
        "quiet": mic.quiet_view(),
    })
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(summary(&state)).into_response()
}

/// `POST /api/local-mic/vowels/{vowel}`: stores the vowel from the next second of voice.
async fn store_vowel(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(vowel): axum::extract::Path<fluxtuber_format::Vowel>,
) -> Response {
    if !state.local_mic.status().listening {
        return api_error(
            StatusCode::CONFLICT,
            "not_listening",
            "switch the microphone on first",
        );
    }
    state.local_mic.store_vowel(vowel);
    Json(summary(&state)).into_response()
}

/// `POST /api/local-mic/quiet`: sets the threshold from the next seconds of quiet.
async fn measure_quiet(State(state): State<Arc<AppState>>) -> Response {
    if !state.local_mic.status().listening {
        return api_error(
            StatusCode::CONFLICT,
            "not_listening",
            "switch the microphone on first",
        );
    }
    state.local_mic.measure_quiet(std::time::Instant::now());
    Json(summary(&state)).into_response()
}

/// `DELETE /api/local-mic/vowels`: back to the usual vowels.
async fn clear_vowels(State(state): State<Arc<AppState>>) -> Response {
    match state.local_mic.clear_vowels() {
        Ok(()) => Json(summary(&state)).into_response(),
        Err(e) => library_error(e),
    }
}

async fn change(State(state): State<Arc<AppState>>, Json(mut body): Json<Settings>) -> Response {
    // Vowels change only by storing them or clearing them.
    body.vowels = state.local_mic.settings().vowels;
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
