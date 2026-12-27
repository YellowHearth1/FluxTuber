//! `GET` and `PUT /api/p2p`: collabs by key, for the settings window: which relays may pass the
//! connection on, the UDP port and the addresses friends try.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::http::{AppState, api_error, library_error};
use crate::p2p::{self, Settings};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/p2p", get(view).put(change))
}

fn summary(state: &AppState) -> Value {
    json!({
        "settings": state.p2p.settings(),
        "status": p2p::status(&state.p2p),
    })
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(summary(&state)).into_response()
}

async fn change(State(state): State<Arc<AppState>>, Json(mut body): Json<Settings>) -> Response {
    body.relay = body.relay.trim().to_owned();
    body.hints = body
        .hints
        .iter()
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty())
        .collect();
    if let Err(code) = p2p::check(&body) {
        return api_error(StatusCode::UNPROCESSABLE_ENTITY, code, "not taken");
    }
    // Whether a link by key was used is this server's own record.
    body.used = state.p2p.settings().used;
    if let Err(e) = state.p2p.set(body) {
        return library_error(e);
    }
    p2p::restart(&state).await;
    Json(summary(&state)).into_response()
}
