//! Fluxer routes: the bot token, where it connects, whom it follows, and the voice socket of
//! the listening overlay.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use fluxtuber_fluxer::Grant;
use serde::Deserialize;
use serde_json::json;

use crate::http::{AppState, api_error};
use crate::library::{LibraryError, valid_fluxer_id};

/// Routes under `/api/fluxer` and the voice socket.
pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/fluxer", get(view))
        .route("/api/fluxer/token", put(set_token).delete(forget_token))
        .route("/api/fluxer/address", put(set_address))
        .route("/api/fluxer/follow", put(set_follow))
        .route("/api/fluxer/communities/{id}/members", get(members))
        .route("/ws/voice", get(voice_socket))
}

fn answer(result: Result<(), LibraryError>, state: &AppState) -> Response {
    match result {
        Ok(()) => Json(state.fluxer.view()).into_response(),
        // The messages are short codes the pages translate.
        Err(LibraryError::Invalid(code)) => api_error(StatusCode::BAD_REQUEST, &code, &code),
        Err(e) => crate::http::library_error(e),
    }
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(state.fluxer.view()).into_response()
}

/// The member list of a community the bot is in, for picking a friend who is not in voice.
async fn members(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    use fluxtuber_link::LinkError;
    let Some((instance, token)) = state.fluxer.member_list_access() else {
        return api_error(StatusCode::CONFLICT, "no_token", "no bot token is saved");
    };
    if !state.fluxer.in_community(&id) {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_a_member",
            "the bot is not in that community",
        );
    }
    let Some(api) = crate::public_http::sign_in::fluxer_api(&state, &instance).await else {
        return api_error(
            StatusCode::BAD_GATEWAY,
            "no_api",
            "the instance did not say where its API is",
        );
    };
    match fluxtuber_fluxer::members::list(&api, &token, &id).await {
        Ok(listed) => Json(listed).into_response(),
        Err(LinkError::Unauthorized) => api_error(
            StatusCode::BAD_GATEWAY,
            "token_refused",
            "Fluxer refused the bot token",
        ),
        Err(LinkError::Refused(code)) if code == "rate_limited" || code == "not_a_member" => {
            api_error(StatusCode::BAD_GATEWAY, &code, &code)
        }
        Err(e) => api_error(StatusCode::BAD_GATEWAY, "fluxer_unreachable", e),
    }
}

#[derive(Deserialize)]
struct TokenBody {
    token: String,
}

async fn set_token(State(state): State<Arc<AppState>>, Json(body): Json<TokenBody>) -> Response {
    answer(state.fluxer.set_token(&body.token), &state)
}

async fn forget_token(State(state): State<Arc<AppState>>) -> Response {
    answer(state.fluxer.forget_token(), &state)
}

#[derive(Deserialize)]
struct AddressBody {
    #[serde(default)]
    instance: Option<String>,
    #[serde(default)]
    gateway_url: Option<String>,
}

async fn set_address(
    State(state): State<Arc<AppState>>,
    Json(body): Json<AddressBody>,
) -> Response {
    let result = state
        .fluxer
        .set_address(body.instance.as_deref(), body.gateway_url.as_deref());
    let result = match result {
        Ok(Some(moved)) => rehome(&state, &moved).await,
        Ok(None) => Ok(()),
        Err(e) => Err(e),
    };
    answer(result, &state)
}

/// Keeps every stored ID pointing at the same person after the home instance moved.
async fn rehome(state: &AppState, moved: &crate::fluxer::HomeMoved) -> Result<(), LibraryError> {
    tracing::info!(from = %moved.from, to = %moved.to, "home instance moved; rewriting IDs");
    {
        let mut library = state.library.write().await;
        library.rehome(&moved.from, &moved.to)?;
        state.hub.set_voice_rules(library.voice_rules());
        state.hub.set_voice_delays(library.voice_delays());
    }
    state.redeems.rehome(&moved.from, &moved.to)?;
    state.hub.roster_changed();
    Ok(())
}

#[derive(Deserialize)]
struct FollowBody {
    fluxer_user_id: Option<String>,
}

async fn set_follow(State(state): State<Arc<AppState>>, Json(body): Json<FollowBody>) -> Response {
    let result = state.fluxer.set_follow(body.fluxer_user_id.as_deref());
    answer(result, &state)
}

#[derive(Deserialize)]
struct KeyQuery {
    #[serde(default)]
    key: String,
}

async fn voice_socket(
    State(state): State<Arc<AppState>>,
    Query(query): Query<KeyQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if !state.fluxer.check_key(&query.key) {
        return api_error(StatusCode::FORBIDDEN, "bad_voice_key", "wrong voice key");
    }
    ws.on_upgrade(move |socket| listen(socket, state))
}

/// What the listening overlay sends.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum FromOverlay {
    /// LiveKit says this person started or stopped speaking.
    Speaking {
        fluxer_user_id: String,
        speaking: bool,
    },
    /// How loud a speaker is now, from 0 to 1, heard in their sound.
    Level { fluxer_user_id: String, level: f32 },
    /// The vowel a speaker makes now, heard in their sound; `None` for none.
    Vowel {
        fluxer_user_id: String,
        #[serde(default)]
        vowel: Option<fluxtuber_format::Vowel>,
    },
    /// The LiveKit connection dropped; a fresh grant is needed.
    Regrant,
}

fn grant_message(grant: Option<&Grant>, bot_user_id: Option<&str>) -> serde_json::Value {
    match grant {
        Some(g) => json!({
            "t": "grant",
            "endpoint": g.endpoint,
            "token": g.token,
            "encrypted": g.encrypted,
            "bot_user_id": bot_user_id,
        }),
        None => json!({ "t": "no_grant" }),
    }
}

async fn send(socket: &mut WebSocket, value: &serde_json::Value) -> bool {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .is_ok()
}

/// One overlay that may listen to voice. The first one holds the lease; others wait and take
/// over when it closes, so two OBS scenes with the same address do not fight.
async fn listen(mut socket: WebSocket, state: Arc<AppState>) {
    let fluxer = &state.fluxer;
    let me = fluxer.new_listener();
    let mut said_standby = false;
    loop {
        let freed = fluxer.lease_freed().notified();
        tokio::pin!(freed);
        freed.as_mut().enable();
        if fluxer.take_lease(me) {
            break;
        }
        if !said_standby {
            said_standby = true;
            if !send(&mut socket, &json!({ "t": "standby" })).await {
                return;
            }
        }
        tokio::select! {
            () = &mut freed => {}
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
    let mut speaking: BTreeSet<String> = BTreeSet::new();
    holding(&mut socket, &state, &mut speaking).await;
    for id in speaking {
        state.hub.fluxer_says(&id, false);
    }
    fluxer.release_lease(me);
}

async fn holding(socket: &mut WebSocket, state: &AppState, speaking: &mut BTreeSet<String>) {
    let mut view = state.fluxer.subscribe();
    let (mut sent_grant, bot) = {
        let current = view.borrow_and_update();
        (current.grant.clone(), current.bot_user_id.clone())
    };
    if !send(socket, &grant_message(sent_grant.as_ref(), bot.as_deref())).await {
        return;
    }
    loop {
        tokio::select! {
            changed = view.changed() => {
                if changed.is_err() {
                    return;
                }
                let (grant, bot) = {
                    let current = view.borrow_and_update();
                    (current.grant.clone(), current.bot_user_id.clone())
                };
                if grant != sent_grant {
                    if !send(socket, &grant_message(grant.as_ref(), bot.as_deref())).await {
                        return;
                    }
                    sent_grant = grant;
                }
            }
            incoming = socket.recv() => {
                let text = match incoming {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                    Some(Ok(_)) => continue,
                };
                match serde_json::from_str::<FromOverlay>(&text) {
                    Ok(FromOverlay::Speaking { fluxer_user_id, speaking: now }) => {
                        let is_bot = state.fluxer.bot_user_id().as_deref() == Some(fluxer_user_id.as_str());
                        if !valid_fluxer_id(&fluxer_user_id) || is_bot {
                            continue;
                        }
                        if now {
                            speaking.insert(fluxer_user_id.clone());
                        } else if speaking.remove(&fluxer_user_id) {
                            // Quiet: no loudness left over for jumps or screams.
                            state.hub.fluxer_level(&fluxer_user_id, 0.0);
                        }
                        state.hub.fluxer_says(&fluxer_user_id, now);
                    }
                    // Only for someone LiveKit says speaks now.
                    Ok(FromOverlay::Level { fluxer_user_id, level }) => {
                        if speaking.contains(&fluxer_user_id) && level.is_finite() {
                            state.hub.fluxer_level(&fluxer_user_id, level);
                        }
                    }
                    Ok(FromOverlay::Vowel { fluxer_user_id, vowel }) => {
                        if speaking.contains(&fluxer_user_id) {
                            state.hub.fluxer_vowel(&fluxer_user_id, vowel);
                        }
                    }
                    Ok(FromOverlay::Regrant) => state.fluxer.regrant(),
                    Err(_) => {}
                }
            }
        }
    }
}
