//! Switching expressions and toggles (docs/PLAN-PNGTUBER.md Stage B, local API):
//!
//! - `GET /api/moods`: every avatar not shown as drawn;
//! - `PUT /api/people/{id}/expression` with `{"expression": "sad"}`, or `null` for the avatar
//!   as drawn;
//! - `POST /api/people/{id}/toggles/{name}` with `{}` to flip it, or `{"on": true}` to set it.
//!
//! Bodies must be JSON, which a plain form on another website can not send.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_format::Manifest;
use serde::Deserialize;

use crate::http::{AppState, api_error, bad_fluxer_id, stored_id};
use crate::library::valid_fluxer_id;
use crate::moods::{self, MoodError};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/moods", get(list))
        .route("/api/people/{id}/expression", put(set_expression))
        .route("/api/people/{id}/toggles/{name}", post(set_toggle))
}

async fn list(State(state): State<Arc<AppState>>) -> Response {
    Json(state.hub.moods_now()).into_response()
}

#[derive(Deserialize)]
struct ExpressionBody {
    expression: Option<String>,
}

#[derive(Deserialize)]
struct ToggleBody {
    #[serde(default)]
    on: Option<bool>,
}

/// The manifest of the avatar this person wears, or the answer for why there is none.
async fn manifest_of(state: &AppState, id: &str) -> Result<Manifest, Response> {
    let library = state.library.read().await;
    let avatar = library
        .roster()
        .iter()
        .find(|p| p.fluxer_user_id == id)
        .and_then(|p| library.avatar(&p.avatar));
    avatar.map(|a| a.manifest.clone()).ok_or_else(|| {
        api_error(
            StatusCode::NOT_FOUND,
            "unknown_person",
            "nobody on the list has this Fluxer ID",
        )
    })
}

fn mood_error(e: MoodError) -> Response {
    let code = match e {
        MoodError::UnknownExpression(_) => "unknown_expression",
        MoodError::UnknownToggle(_) => "unknown_toggle",
    };
    api_error(StatusCode::NOT_FOUND, code, e)
}

/// Checks the id and finds the avatar, or answers why not.
async fn person(state: &AppState, id: String) -> Result<(String, Manifest), Response> {
    let id = stored_id(state, id);
    if !valid_fluxer_id(&id) {
        return Err(bad_fluxer_id());
    }
    let manifest = manifest_of(state, &id).await?;
    Ok((id, manifest))
}

async fn set_expression(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<ExpressionBody>,
) -> Response {
    let (id, manifest) = match person(&state, id).await {
        Ok(found) => found,
        Err(answer) => return answer,
    };
    let now = state.hub.mood(&id);
    match moods::with_expression(&now, &manifest.expressions, body.expression.as_deref()) {
        Ok(mood) => {
            state.hub.set_mood(&id, mood.clone());
            Json(mood).into_response()
        }
        Err(e) => mood_error(e),
    }
}

async fn set_toggle(
    State(state): State<Arc<AppState>>,
    Path((id, name)): Path<(String, String)>,
    Json(body): Json<ToggleBody>,
) -> Response {
    let (id, manifest) = match person(&state, id).await {
        Ok(found) => found,
        Err(answer) => return answer,
    };
    let now = state.hub.mood(&id);
    match moods::with_toggle(&now, &manifest.toggles, &name, body.on) {
        Ok(mood) => {
            state.hub.set_mood(&id, mood.clone());
            Json(mood).into_response()
        }
        Err(e) => mood_error(e),
    }
}
