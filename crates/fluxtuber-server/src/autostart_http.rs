//! `/api/autostart`: the "Start with my computer" switch on the control page.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::autostart::AutostartError;
use crate::http::{AppState, api_error};

/// Routes under `/api/autostart`.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/autostart", get(view).put(set))
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    match &state.autostart {
        Ok(auto) => Json(json!({ "available": true, "status": auto.status() })).into_response(),
        Err(reason) => Json(json!({ "available": false, "reason": reason })).into_response(),
    }
}

#[derive(Deserialize)]
struct Switch {
    on: bool,
}

async fn set(State(state): State<Arc<AppState>>, Json(switch): Json<Switch>) -> Response {
    let auto = match &state.autostart {
        Ok(auto) => auto.clone(),
        Err(reason) => {
            return api_error(StatusCode::CONFLICT, "autostart_unavailable", json!(reason));
        }
    };
    // File work is small but blocking; keep it off the async threads.
    let result = tokio::task::spawn_blocking(move || {
        if switch.on {
            auto.enable()
        } else {
            auto.disable()
        }
    })
    .await;
    match result {
        Ok(Ok(status)) => Json(json!({ "available": true, "status": status })).into_response(),
        Ok(Err(e @ AutostartError::NotOurs(_))) => {
            api_error(StatusCode::CONFLICT, "autostart_not_ours", e)
        }
        Ok(Err(e)) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "autostart_failed", e),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    }
}
