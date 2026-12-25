//! A guest's own microphone, through the public door (docs/instance-voice/DESIGN.md §6.1,
//! §6.2): `GET /guest/ws` from the guest page. The page measures loudness on the guest's own
//! device and sends only whether they talk and how loud, in 16 steps; no sound ever leaves
//! their device.
//!
//! Frames from the page, JSON, at most [`MAX_FRAME`] bytes each:
//!
//! ```json
//! {"t": "sp", "on": true, "lv": 7}
//! {"t": "mute", "on": true}
//! {"t": "ping"}
//! ```
//!
//! The server answers `{"t": "status", "standing": "member"}` at once and sends it again when
//! the guest is no longer let in, then closes. A socket that sends nothing for
//! [`IDLE`] is closed; so is one that keeps sending faster than [`SP_PER_SECOND`].

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use fluxtuber_room::Standing;
use serde::Deserialize;
use serde_json::json;

use crate::http::{AppState, api_error};

/// Longest frame taken.
const MAX_FRAME: usize = 1024;
/// A socket that sends nothing for this long is closed; the page pings every 20 seconds.
const IDLE: Duration = Duration::from_secs(45);
/// How often the server looks whether the guest is still let in.
const RECHECK: Duration = Duration::from_secs(5);
/// Most talk frames a second; more are dropped.
const SP_PER_SECOND: u32 = 20;
/// Seconds of too many frames after which the socket is closed.
const FLOOD_SECONDS: u32 = 10;
/// Most devices one guest talks from at once.
pub const MAX_DEVICES: usize = 3;
/// Loudness steps: `lv` runs from 0 to this.
const LEVEL_STEPS: u8 = 15;

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum FromGuest {
    Sp {
        on: bool,
        #[serde(default)]
        lv: u8,
    },
    Mute {
        on: bool,
    },
    Ping,
}

/// `GET /guest/ws`.
pub async fn socket(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let public = state.public_host.as_deref().unwrap_or_default();
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin != Some(&format!("https://{public}")) {
        return api_error(
            StatusCode::FORBIDDEN,
            "other_site",
            "only the guest page may talk",
        );
    }
    let Some(person) = crate::public_http::guest(&state, &headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "signed_out", "not signed in");
    };
    if state.room.read(|room| room.standing(&person)) != Standing::Member {
        return api_error(StatusCode::FORBIDDEN, "not_a_member", "not in the room yet");
    }
    if !state.room.read(|room| room.settings.guest_mics) {
        return api_error(
            StatusCode::FORBIDDEN,
            "mics_off",
            "the host takes no guest microphones",
        );
    }
    let Some(id) = state.fluxer.stored_id(&person) else {
        return api_error(StatusCode::FORBIDDEN, "not_a_member", "not in the room yet");
    };
    if !state.public.open_device(&person, MAX_DEVICES) {
        return api_error(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_devices",
            "three at most",
        );
    }
    ws.max_message_size(MAX_FRAME)
        .on_upgrade(move |socket| async move {
            listen(socket, &state, &person, &id).await;
            state.public.close_device(&person);
        })
}

async fn send(socket: &mut WebSocket, value: serde_json::Value) -> bool {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .is_ok()
}

async fn listen(mut socket: WebSocket, state: &AppState, person: &str, id: &str) {
    if !send(&mut socket, json!({"t": "status", "standing": "member"})).await {
        return;
    }
    state.hub.set_guest_connected(id, true);
    state.hub.own_mic(id, true);
    let mut talking = false;
    let mut second = Instant::now();
    let mut in_second = 0_u32;
    let mut flooded = 0_u32;
    let mut last_frame = Instant::now();
    let mut recheck = tokio::time::interval(RECHECK);
    loop {
        let message = tokio::select! {
            _ = recheck.tick() => {
                let standing = state.room.read(|room| room.standing(person));
                if standing != Standing::Member {
                    let _ = send(&mut socket, json!({"t": "status", "standing": standing})).await;
                    break;
                }
                if !state.room.read(|room| room.settings.guest_mics) {
                    let status = json!({"t": "status", "standing": standing, "mics": false});
                    let _ = send(&mut socket, status).await;
                    break;
                }
                if last_frame.elapsed() > IDLE {
                    break;
                }
                continue;
            }
            message = socket.recv() => message,
        };
        let Some(Ok(message)) = message else {
            break;
        };
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
        };
        last_frame = Instant::now();
        let Ok(frame) = serde_json::from_str::<FromGuest>(&text) else {
            continue;
        };
        match frame {
            FromGuest::Ping => {
                if !send(&mut socket, json!({"t": "pong"})).await {
                    break;
                }
            }
            FromGuest::Mute { on } => {
                state.hub.set_mic_muted(id, on);
                if on {
                    talking = false;
                    state.hub.own_says(id, false);
                }
            }
            FromGuest::Sp { on, lv } => {
                if second.elapsed() >= Duration::from_secs(1) {
                    flooded = if in_second > SP_PER_SECOND {
                        flooded + 1
                    } else {
                        0
                    };
                    if flooded >= FLOOD_SECONDS {
                        break;
                    }
                    second = Instant::now();
                    in_second = 0;
                }
                in_second += 1;
                // Changes of talking always count; loudness beyond the limit is dropped.
                if in_second > SP_PER_SECOND && on == talking {
                    continue;
                }
                talking = on;
                state.hub.own_says(id, on);
                let lv = if on { lv.min(LEVEL_STEPS) } else { 0 };
                state
                    .hub
                    .own_level(id, f32::from(lv) / f32::from(LEVEL_STEPS));
            }
        }
    }
    state.hub.own_says(id, false);
    state.hub.set_mic_muted(id, false);
    state.hub.set_guest_connected(id, false);
    state.hub.own_mic(id, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_read_as_the_page_sends_them() {
        assert!(matches!(
            serde_json::from_str(r#"{"t":"sp","on":true,"lv":7}"#),
            Ok(FromGuest::Sp { on: true, lv: 7 })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"t":"mute","on":false}"#),
            Ok(FromGuest::Mute { on: false })
        ));
        assert!(matches!(
            serde_json::from_str(r#"{"t":"ping"}"#),
            Ok(FromGuest::Ping)
        ));
        assert!(serde_json::from_str::<FromGuest>(r#"{"t":"sp","on":true,"lv":300}"#).is_err());
        assert!(serde_json::from_str::<FromGuest>(r#"{"t":"audio","data":"…"}"#).is_err());
    }
}
