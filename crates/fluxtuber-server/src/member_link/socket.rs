//! Talking to a friend's room: the door's `/guest/ws` with the device token, sending the
//! microphone's talking and loudness step (docs/instance-voice/DESIGN.md §6.2).

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

use super::{Link, LinkState, Saved, stop};
use crate::http::AppState;
use crate::local_mic::Talk;

/// The door closes a socket that is quiet for 45 seconds.
const PING: Duration = Duration::from_secs(20);
/// Loudness steps go at most this often; talking starting or stopping goes at once.
const LEVEL_GAP: Duration = Duration::from_millis(100);

/// Why a connection ended.
enum Ended {
    /// Try again after a while.
    Lost,
    /// The room no longer takes this program; the code says why.
    Refused(&'static str),
}

/// Keeps the link up until the room refuses it.
pub async fn run(state: Arc<AppState>, saved: Saved) {
    let mut backoff = fluxtuber_link::FIRST_BACKOFF;
    loop {
        state.member_link.set_state(LinkState::Connecting);
        match connect(&state, &saved).await {
            Ended::Refused(why) => {
                stop(&state, why, matches!(why, "revoked" | "outside" | "banned"));
                return;
            }
            Ended::Lost => {}
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(fluxtuber_link::MAX_BACKOFF);
    }
}

fn frame(talk: Talk) -> Message {
    Message::Text(
        json!({"t": "sp", "on": talk.on, "lv": talk.lv})
            .to_string()
            .into(),
    )
}

async fn connect(state: &Arc<AppState>, saved: &Saved) -> Ended {
    let Ok(mut request) = Link::socket(&saved.base).into_client_request() else {
        return Ended::Refused("not_a_room");
    };
    let Ok(auth) = format!("Bearer {}", saved.token).parse() else {
        return Ended::Refused("revoked");
    };
    request.headers_mut().insert("authorization", auth);
    // The room sends only short status frames.
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(64 * 1024))
        .max_frame_size(Some(64 * 1024));
    let mut socket =
        match tokio_tungstenite::connect_async_with_config(request, Some(config), false).await {
            Ok((socket, _)) => socket,
            Err(tokio_tungstenite::tungstenite::Error::Http(reply)) => {
                return match reply.status().as_u16() {
                    401 => Ended::Refused("revoked"),
                    403 => Ended::Refused("mics_off"),
                    _ => Ended::Lost,
                };
            }
            Err(_) => return Ended::Lost,
        };
    let mut talk = state.local_mic.talk();
    let mut sent = Talk::default();
    let mut last_level = tokio::time::Instant::now();
    let mut ping = tokio::time::interval(PING);
    ping.reset();
    let mut keep = tokio::time::interval(crate::hub::KEEP);
    loop {
        tokio::select! {
            // While talking, say so again now and then: the room takes silence as gone quiet.
            _ = keep.tick(), if sent.on => {
                if last_level.elapsed() >= crate::hub::KEEP {
                    if socket.send(frame(sent)).await.is_err() {
                        return Ended::Lost;
                    }
                    last_level = tokio::time::Instant::now();
                }
            }
            changed = talk.changed() => {
                if changed.is_err() {
                    return Ended::Lost;
                }
                let now = *talk.borrow_and_update();
                let level_due = last_level.elapsed() >= LEVEL_GAP;
                if now.on != sent.on || (now.on && now.lv != sent.lv && level_due) {
                    if socket.send(frame(now)).await.is_err() {
                        return Ended::Lost;
                    }
                    sent = now;
                    last_level = tokio::time::Instant::now();
                }
            }
            _ = ping.tick() => {
                if socket.send(Message::Text(r#"{"t":"ping"}"#.into())).await.is_err() {
                    return Ended::Lost;
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    let Ok(status) = serde_json::from_str::<Value>(&text) else { continue };
                    if status["t"] != "status" {
                        continue;
                    }
                    match status["standing"].as_str() {
                        Some("member") if status["mics"] == false => return Ended::Refused("mics_off"),
                        Some("member") => {
                            state.member_link.set_state(LinkState::Connected);
                            // Say where the microphone stands now, not only from the next change.
                            let now = *talk.borrow();
                            if now.on && socket.send(frame(now)).await.is_err() {
                                return Ended::Lost;
                            }
                            sent = now;
                        }
                        Some("revoked") => return Ended::Refused("revoked"),
                        Some("banned") => return Ended::Refused("banned"),
                        Some("waiting") => return Ended::Refused("waiting"),
                        Some(_) => return Ended::Refused("outside"),
                        None => {}
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Ended::Lost,
            },
        }
    }
}
