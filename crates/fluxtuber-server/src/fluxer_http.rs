//! Fluxer routes: the bot token, where it connects, whom it follows, and the voice socket of
//! the listening overlay.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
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
    state.library.write().await.rehome(&moved.from, &moved.to)?;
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
        if !state.hub.has_own_mic(&id) {
            state.hub.set_speaking(&id, false);
        }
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
                        // Their own microphone, while connected, says better when they talk.
                        if state.hub.has_own_mic(&fluxer_user_id) {
                            continue;
                        }
                        if now {
                            speaking.insert(fluxer_user_id.clone());
                        } else {
                            speaking.remove(&fluxer_user_id);
                        }
                        state.hub.set_speaking(&fluxer_user_id, now);
                    }
                    Ok(FromOverlay::Regrant) => state.fluxer.regrant(),
                    Err(_) => {}
                }
            }
        }
    }
}
