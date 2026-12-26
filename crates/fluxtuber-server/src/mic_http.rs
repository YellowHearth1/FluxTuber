//! `GET /api/mic`: a WebSocket for the microphone page. The page sends who talks and how loud,
//! a few times a second:
//!
//! ```json
//! {"t": "mic", "fluxer_user_id": "42", "speaking": true, "level": 0.4}
//! ```
//!
//! `"muted": true` says the streamer switched the page's microphone off: the person is shown
//! as muted, like a muted Fluxer user, until the page switches it on or closes.
//!
//! When the socket closes, for example because the tab was closed or the browser froze it,
//! everyone it spoke for falls silent, so a lost page never leaves an avatar talking.
//!
//! The server sends the page `{"t": "mic_control", "fluxer_user_id": "42", "hold": true}` or
//! `"mute": "flip"` (or `"on"`, `"off"`) when a hotkey or a Stream Deck asks for it with
//! `POST /api/people/{id}/mic` and the same fields: hold to talk while push-to-talk is on, or
//! switch the page's microphone off and on. The program's own microphone (local_mic.rs) hears
//! the same request when it speaks for that person, with no page open.
//!
//! WebSockets are not limited to the page's own site, so a browser socket must come from a page
//! on this same server: a page on another website can not make an avatar talk.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::http::{AppState, api_error, bad_fluxer_id, stored_id};
use crate::hub::{Event, Switch};
use crate::library::valid_fluxer_id;

/// The shortest gap between two loudness updates from one page. Faster ones are dropped; a
/// change of who talks always goes through.
const LEVEL_GAP: Duration = Duration::from_millis(40);

/// How many different people one page may speak for. More is a broken or hostile page.
const MAX_PEOPLE: usize = 16;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/mic", get(mic_socket))
        .route("/api/people/{id}/mic", post(control))
}

#[derive(Deserialize)]
struct Control {
    #[serde(default)]
    hold: Option<bool>,
    #[serde(default)]
    mute: Option<Switch>,
}

/// Passes a hold-to-talk or a microphone switch to the open microphone pages. Answers 404 when
/// no microphone page is open, so a hotkey that does nothing says why.
async fn control(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Control>,
) -> Response {
    let id = stored_id(&state, id);
    if !valid_fluxer_id(&id) {
        return bad_fluxer_id();
    }
    if body.hold.is_none() && body.mute.is_none() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "nothing_to_do",
            "send hold or mute",
        );
    }
    // The program's own microphone hears the same request when it speaks for this person.
    let own = state.local_mic.status().listening
        && state.local_mic.settings().person.as_deref() == Some(id.as_str());
    if state.hub.mic_pages() == 0 && !own {
        return api_error(
            StatusCode::NOT_FOUND,
            "no_mic_page",
            "no microphone page is open",
        );
    }
    state.hub.mic_control(&id, body.hold, body.mute);
    StatusCode::NO_CONTENT.into_response()
}

/// What the microphone page sends.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum FromPage {
    Mic {
        fluxer_user_id: String,
        speaking: bool,
        #[serde(default)]
        level: f32,
        #[serde(default)]
        muted: bool,
        /// The vowel the page hears, if it hears one.
        #[serde(default)]
        vowel: Option<fluxtuber_format::Vowel>,
    },
}

async fn mic_socket(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if !same_site(&headers) {
        return api_error(
            StatusCode::FORBIDDEN,
            "other_site",
            "the microphone socket only takes pages from this server",
        );
    }
    ws.on_upgrade(move |socket| listen(socket, state))
}

/// `true` when the socket comes from a page on this server, or from a program that is not a
/// browser and sends no `Origin`.
fn same_site(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let origin = origin.to_str().unwrap_or_default();
    !host.is_empty()
        && [format!("http://{host}"), format!("https://{host}")]
            .iter()
            .any(|o| o == origin)
}

async fn listen(mut socket: WebSocket, state: Arc<AppState>) {
    state.hub.mic_page(true);
    hear(&mut socket, &state).await;
    state.hub.mic_page(false);
}

async fn hear(socket: &mut WebSocket, state: &AppState) {
    let mut people: BTreeSet<String> = BTreeSet::new();
    let mut last_level: Option<Instant> = None;
    let mut events = state.hub.subscribe();
    // Who this page says talks, and when it last said so.
    let mut talking: Option<(String, tokio::time::Instant)> = None;
    loop {
        let stale_at = talking.as_ref().map(|(_, at)| *at + crate::hub::STALE);
        let message = tokio::select! {
            () = tokio::time::sleep_until(stale_at.unwrap_or_else(tokio::time::Instant::now)), if stale_at.is_some() => {
                if let Some((id, _)) = talking.take() {
                    state.hub.own_says(&id, false);
                }
                continue;
            }
            event = events.recv() => {
                match event {
                    // Hotkeys for the person this page speaks for go to the page.
                    Ok(event @ Event::MicControl { .. }) => {
                        let Ok(text) = serde_json::to_string(&event) else { continue };
                        if socket.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    _ => {}
                }
                continue;
            }
            message = socket.recv() => message,
        };
        let Some(Ok(message)) = message else {
            break;
        };
        let Message::Text(text) = message else {
            if matches!(message, Message::Close(_)) {
                break;
            }
            continue;
        };
        let Ok(FromPage::Mic {
            fluxer_user_id,
            speaking,
            level,
            muted,
            vowel,
        }) = serde_json::from_str::<FromPage>(&text)
        else {
            continue;
        };
        let id = stored_id(state, fluxer_user_id);
        if !valid_fluxer_id(&id) || (!people.contains(&id) && people.len() >= MAX_PEOPLE) {
            continue;
        }
        if people.insert(id.clone()) {
            state.hub.own_mic(&id, true);
        }
        state.hub.set_mic_muted(&id, muted);
        let speaking = speaking && !muted;
        let was_speaking = state.hub.is_speaking(&id);
        if let Some((before, _)) = talking.take_if(|(before, _)| *before != id) {
            state.hub.own_says(&before, false);
        }
        talking = speaking.then(|| (id.clone(), tokio::time::Instant::now()));
        state.hub.own_says(&id, speaking);
        state.hub.own_vowel(&id, vowel);
        let now = Instant::now();
        let due = last_level.is_none_or(|t| now.duration_since(t) >= LEVEL_GAP);
        if due || was_speaking != speaking {
            last_level = Some(now);
            state
                .hub
                .own_level(&id, if level.is_finite() { level } else { 0.0 });
        }
    }
    for id in people {
        state.hub.own_says(&id, false);
        state.hub.own_mic(&id, false);
        state.hub.set_mic_muted(&id, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_str(host).expect("host"));
        if let Some(o) = origin {
            h.insert(header::ORIGIN, HeaderValue::from_str(o).expect("origin"));
        }
        h
    }

    #[test]
    fn only_pages_of_this_server_may_open_the_socket() {
        assert!(same_site(&headers("127.0.0.1:7999", None)));
        assert!(same_site(&headers(
            "127.0.0.1:7999",
            Some("http://127.0.0.1:7999")
        )));
        assert!(same_site(&headers(
            "tuber.example.org",
            Some("https://tuber.example.org")
        )));
        assert!(!same_site(&headers(
            "127.0.0.1:7999",
            Some("https://evil.example")
        )));
        assert!(!same_site(&headers(
            "127.0.0.1:7999",
            Some("http://127.0.0.1:8000")
        )));
        assert!(!same_site(&headers("127.0.0.1:7999", Some("null"))));
    }
}
