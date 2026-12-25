//! Redeem routes: rules, test buttons, "stop all" and connecting Twitch and SyrnykCast.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_redeems::dispatch::resolve_targets;
use fluxtuber_redeems::{EffectId, OnStream, Rule};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::{AppState, api_error, bad_fluxer_id, library_error, stored_id};
use crate::library::valid_fluxer_id;
use crate::redeems;

/// Routes under `/api/redeems` and `/api/effects`.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/redeems", get(view))
        .route("/api/redeems/rules", put(set_rules))
        .route("/api/redeems/rules/{id}/test", post(test_rule))
        .route(
            "/api/redeems/costumes/{effect}/{person}",
            put(set_costume).delete(clear_costume),
        )
        .route(
            "/api/redeems/syrnykcast",
            post(connect_syrnykcast).delete(disconnect_syrnykcast),
        )
        .route(
            "/api/redeems/twitch",
            post(connect_twitch).delete(disconnect_twitch),
        )
        .route("/api/effects", get(crate::effects_http::list).post(play))
        .route("/api/effects/stop", post(stop))
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(state.redeems.view()).into_response()
}

/// What one person wears when this effect puts a costume on (SPEC §6.4).
async fn set_costume(
    State(state): State<Arc<AppState>>,
    Path((effect, person)): Path<(String, String)>,
    Json(choice): Json<crate::costume_choice::CostumeChoice>,
) -> Response {
    let person = stored_id(&state, person);
    match state
        .redeems
        .set_costume_choice(&effect, &person, Some(choice))
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

/// Back to the effect's own costume for this person.
async fn clear_costume(
    State(state): State<Arc<AppState>>,
    Path((effect, person)): Path<(String, String)>,
) -> Response {
    let person = stored_id(&state, person);
    match state.redeems.set_costume_choice(&effect, &person, None) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

async fn set_rules(
    State(state): State<Arc<AppState>>,
    Json(mut rules): Json<Vec<Rule>>,
) -> Response {
    use fluxtuber_redeems::rules::Target;
    for rule in &mut rules {
        match &mut rule.target {
            Target::Person { fluxer_user_id: id } | Target::FromText { fallback: Some(id) } => {
                *id = stored_id(&state, std::mem::take(id));
            }
            Target::FromText { fallback: None }
            | Target::Everyone
            | Target::Speaking
            | Target::Quiet
            | Target::Random => {}
        }
    }
    match state.redeems.set_rules(rules) {
        Ok(rules) => Json(rules).into_response(),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct TestBody {
    /// What a viewer would type, for rules that take the person from text.
    #[serde(default)]
    input: String,
}

/// Plays a rule now, skipping its cooldown, as if a viewer redeemed it.
async fn test_rule(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<TestBody>,
) -> Response {
    let Some(rule) = state.redeems.rule(&id) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_rule", id);
    };
    let on_stream = on_stream(&state).await;
    let roll = fluxtuber_redeems::dispatch::clock_seed();
    let targets = resolve_targets(&rule.target, &body.input, &on_stream, roll);
    if targets.is_empty() {
        return api_error(
            StatusCode::CONFLICT,
            "no_target",
            "nobody on stream matches",
        );
    }
    for target in &targets {
        if let Some(action) = &rule.mood {
            crate::redeems::apply_mood(&state, target, action).await;
        }
        if rule.effect.is_none() {
            continue;
        }
        let play = state
            .redeems
            .effects
            .prepare(&rule.effect, "", &rule.params, None);
        state.redeems.play_on(&state.hub, target, play);
    }
    Json(json!({ "targets": targets })).into_response()
}

async fn on_stream(state: &AppState) -> Vec<OnStream> {
    state
        .library
        .read()
        .await
        .roster()
        .iter()
        .filter(|p| p.visible)
        .map(|p| OnStream {
            fluxer_user_id: p.fluxer_user_id.clone(),
            display_name: p.display_name.clone(),
            speaking: state.hub.is_speaking(&p.fluxer_user_id),
        })
        .collect()
}

/// How thrown things land when an effect is tried out.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Force {
    Hit,
    Miss,
    Random,
}

impl Force {
    fn hits(self) -> Option<bool> {
        match self {
            Self::Hit => Some(true),
            Self::Miss => Some(false),
            Self::Random => None,
        }
    }
}

#[derive(Deserialize)]
struct PlayBody {
    effect: EffectId,
    /// Values for the effect's knobs, as a rule would give them.
    #[serde(default)]
    params: BTreeMap<String, serde_json::Number>,
    #[serde(default)]
    force: Option<Force>,
    /// One person, or everyone on stream when missing.
    #[serde(default)]
    fluxer_user_id: Option<String>,
}

/// Test button on a participant: plays an effect right away.
async fn play(State(state): State<Arc<AppState>>, Json(body): Json<PlayBody>) -> Response {
    if !state.redeems.effects.knows(body.effect.as_str()) {
        return api_error(StatusCode::BAD_REQUEST, "unknown_effect", "no such effect");
    }
    let targets: Vec<String> = match body.fluxer_user_id.map(|id| stored_id(&state, id)) {
        Some(id) if valid_fluxer_id(&id) => vec![id],
        Some(_) => return bad_fluxer_id(),
        None => on_stream(&state)
            .await
            .into_iter()
            .map(|p| p.fluxer_user_id)
            .collect(),
    };
    for target in &targets {
        let play = state.redeems.effects.prepare(
            &body.effect,
            "",
            &body.params,
            body.force.and_then(Force::hits),
        );
        state.redeems.play_on(&state.hub, target, play);
    }
    StatusCode::NO_CONTENT.into_response()
}

/// Stops every effect and forgets cooldowns. Takes a JSON body like the other changes, so
/// another website can not press it from a plain form.
async fn stop(State(state): State<Arc<AppState>>, Json(_): Json<Value>) -> Response {
    state.hub.stop_effects();
    state.redeems.reset_pace();
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct SyrnykCastBody {
    url: String,
}

async fn connect_syrnykcast(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SyrnykCastBody>,
) -> Response {
    match redeems::connect_syrnykcast(&state, &body.url).await {
        Ok(link) => Json(link).into_response(),
        Err(code) => link_error(&code),
    }
}

async fn disconnect_syrnykcast(State(state): State<Arc<AppState>>) -> Response {
    match state.redeems.disconnect_syrnykcast() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct TwitchBody {
    client_id: String,
}

async fn connect_twitch(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TwitchBody>,
) -> Response {
    match redeems::connect_twitch(&state, &body.client_id).await {
        Ok(link) => Json(link).into_response(),
        Err(code) => link_error(&code),
    }
}

async fn disconnect_twitch(State(state): State<Arc<AppState>>) -> Response {
    match state.redeems.disconnect_twitch() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => library_error(e),
    }
}

/// `pairing_closed` gets its own code so the control page can say where to open pairing.
fn link_error(message: &str) -> Response {
    let code = if message == "pairing_closed" {
        "pairing_closed"
    } else {
        "link_failed"
    };
    api_error(StatusCode::BAD_GATEWAY, code, message)
}
