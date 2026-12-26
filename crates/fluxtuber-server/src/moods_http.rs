//! Switching expressions and toggles (docs/PLAN-PNGTUBER.md Stage B, local API):
//!
//! - `GET /api/moods`: every avatar not shown as drawn;
//! - `PUT /api/people/{id}/expression` with `{"expression": "sad"}`, or `null` for the avatar
//!   as drawn;
//! - `POST /api/people/{id}/expression/next` with `{}`: one step round the expressions (as
//!   drawn, each expression, as drawn again), for a single button;
//! - `POST /api/people/{id}/toggles/{name}` with `{}` to flip it, or `{"on": true}` to set it;
//! - `POST /api/people/{id}/groups/{group}/next` with `{}`: one step round a group of toggles
//!   (none, each toggle, none again);
//! - `PUT /api/people/{id}/avatar` with `{"avatar": "<avatar id>"}` to wear another avatar
//!   from the library, shown as drawn;
//! - `POST /api/people/{id}/avatar/next` with `{}`: the person's next avatar to switch to
//!   (their `wardrobe`), round the list.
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

use crate::http::{AppState, api_error, bad_fluxer_id, library_error, stored_id};
use crate::library::valid_fluxer_id;
use crate::moods::{self, MoodError};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/moods", get(list))
        .route("/api/people/{id}/expression", put(set_expression))
        .route("/api/people/{id}/expression/next", post(next_expression))
        .route("/api/people/{id}/toggles/{name}", post(set_toggle))
        .route("/api/people/{id}/groups/{group}/next", post(next_in_group))
        .route("/api/people/{id}/avatar", put(set_avatar))
        .route("/api/people/{id}/avatar/next", post(next_avatar))
        .route("/api/people/{id}/costume/off", post(costume_off))
}

#[derive(Deserialize)]
struct AvatarBody {
    avatar: String,
}

/// Puts another avatar from the library on someone on the list. The old avatar's expression
/// and toggles do not carry over.
/// `POST /api/people/{id}/costume/off`: takes the person's costume off now, such as one put on
/// "until I take it off".
async fn costume_off(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = crate::http::stored_id(&state, id);
    if !crate::library::valid_fluxer_id(&id) {
        return crate::http::bad_fluxer_id();
    }
    let worn = state.hub.take_off_costume(&id);
    Json(serde_json::json!({ "worn": worn })).into_response()
}

async fn set_avatar(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<AvatarBody>,
) -> Response {
    let id = stored_id(&state, id);
    if !valid_fluxer_id(&id) {
        return bad_fluxer_id();
    }
    match wear(&state, &id, |_| Some(body.avatar)).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e,
    }
}

#[derive(Deserialize)]
struct Empty {}

/// Puts the person's next avatar from their wardrobe on. Answers which one, or `null` when they
/// have nothing else to switch to.
async fn next_avatar(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(_): Json<Empty>,
) -> Response {
    let id = stored_id(&state, id);
    if !valid_fluxer_id(&id) {
        return bad_fluxer_id();
    }
    let step = |p: &crate::library::Participant| crate::library::next_avatar(p).map(str::to_owned);
    match wear(&state, &id, step).await {
        Ok(worn) => Json(serde_json::json!({ "avatar": worn })).into_response(),
        Err(e) => e,
    }
}

/// Puts the avatar that `pick` chooses on this person, if it is another one, and answers which
/// avatar they wear now. Shared with the rules that switch avatars.
pub(crate) async fn wear(
    state: &AppState,
    id: &str,
    pick: impl FnOnce(&crate::library::Participant) -> Option<String>,
) -> Result<Option<String>, Response> {
    let mut library = state.library.write().await;
    let Some(now) = library
        .roster()
        .iter()
        .find(|p| p.fluxer_user_id == id)
        .cloned()
    else {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "unknown_person",
            "nobody on the list has this Fluxer ID",
        ));
    };
    let Some(avatar) = pick(&now).filter(|a| *a != now.avatar) else {
        return Ok(None);
    };
    let result = library.upsert_participant(crate::library::Participant {
        avatar: avatar.clone(),
        ..now
    });
    drop(library);
    match result {
        Ok(()) => {
            state.hub.set_mood(id, moods::Mood::default());
            state.hub.roster_changed();
            Ok(Some(avatar))
        }
        Err(e) => Err(library_error(e)),
    }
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
        MoodError::UnknownGroup(_) => "unknown_group",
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

/// An empty JSON body: a step needs no settings, but a JSON body keeps plain forms on other
/// websites out, as for the other changes.
#[derive(Deserialize)]
struct StepBody {}

async fn next_expression(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(_): Json<StepBody>,
) -> Response {
    let (id, manifest) = match person(&state, id).await {
        Ok(found) => found,
        Err(answer) => return answer,
    };
    let mood = moods::with_next_expression(&state.hub.mood(&id), &manifest.expressions);
    state.hub.set_mood(&id, mood.clone());
    Json(mood).into_response()
}

async fn next_in_group(
    State(state): State<Arc<AppState>>,
    Path((id, group)): Path<(String, String)>,
    Json(_): Json<StepBody>,
) -> Response {
    let (id, manifest) = match person(&state, id).await {
        Ok(found) => found,
        Err(answer) => return answer,
    };
    let now = state.hub.mood(&id);
    match moods::with_next_in_group(&now, &manifest.toggles, &group) {
        Ok(mood) => {
            state.hub.set_mood(&id, mood.clone());
            Json(mood).into_response()
        }
        Err(e) => mood_error(e),
    }
}
