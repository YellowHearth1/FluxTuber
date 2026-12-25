//! `/api/member-link`: this FluxTuber as a guest in a friend's room, for the settings window.
//! `GET` says how it stands, `POST {link, device_name?}` starts pairing, `DELETE` leaves.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::http::{AppState, api_error, library_error};
use crate::member_link::{self, Link};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/member-link", get(view).post(pair).delete(leave))
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(state.member_link.view()).into_response()
}

#[derive(Deserialize)]
struct PairBody {
    link: String,
    #[serde(default)]
    device_name: Option<String>,
}

async fn pair(State(state): State<Arc<AppState>>, Json(body): Json<PairBody>) -> Response {
    let Some(link) = Link::parse(&body.link) else {
        return api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_link",
            "an https address of a FluxTuber room",
        );
    };
    let name = body
        .device_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(member_link::device_name);
    match member_link::pair(&state, link, &name).await {
        Ok(view) => Json(view).into_response(),
        Err(code) => api_error(StatusCode::BAD_GATEWAY, &code, "the room did not pair"),
    }
}

async fn leave(State(state): State<Arc<AppState>>) -> Response {
    match member_link::forget(&state) {
        Ok(()) => Json(state.member_link.view()).into_response(),
        Err(e) => library_error(e),
    }
}
