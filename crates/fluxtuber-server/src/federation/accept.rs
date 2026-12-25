//! The side that made the collab link: `GET /fed/ws` on the public door.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use fluxtuber_room::collab::{Linked, clean_name};

use super::{Frame, Live, MAX_FRAME};
use crate::http::AppState;
use crate::room::now;

/// Hellos one address may send in a minute.
const HELLOS_PER_MINUTE: u32 = 10;
/// How long the dialler has to say hello.
const HELLO_WITHIN: Duration = Duration::from_secs(10);
/// A linked socket that sends nothing for this long is closed; the dialler pings every 20 s.
const IDLE: Duration = Duration::from_secs(60);
const RECHECK: Duration = Duration::from_secs(5);

pub(crate) async fn socket(
    State(state): State<Arc<AppState>>,
    peer: crate::public_http::Peer,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let ip = state.public.visitor(peer.0, &headers);
    if !state.public.allow("collab", ip, HELLOS_PER_MINUTE, now()) {
        return axum::http::StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    ws.max_message_size(MAX_FRAME)
        .on_upgrade(move |socket| async move { serve(socket, &state).await })
}

async fn send(socket: &mut WebSocket, frame: &Frame) -> bool {
    socket
        .send(Message::Text(frame.text().into()))
        .await
        .is_ok()
}

/// What this side does with a checked hello.
enum Decision {
    Linked,
    Waiting,
    Unknown,
}

fn decide(state: &AppState, hello: &fluxtuber_room::fed::Hello, at: u64) -> Decision {
    let known = state.room.read(|r| r.linked(&hello.from_key).cloned());
    match known {
        Some(l) if l.approved => Decision::Linked,
        Some(_) => Decision::Waiting,
        None => {
            let Some(token) = &hello.invite else {
                return Decision::Unknown;
            };
            let added = state.room.change(|room| {
                if !room.take_collab_invite(token, at) {
                    return false;
                }
                room.add_link(Linked {
                    key: hello.from_key.clone(),
                    name: clean_name(&hello.name),
                    address: String::new(),
                    approved: false,
                    since: at,
                })
            });
            match added {
                Ok(true) => {
                    state
                        .room
                        .log("collab_asks", &hello.from_key, &clean_name(&hello.name));
                    state.hub.room_changed();
                    Decision::Waiting
                }
                _ => Decision::Unknown,
            }
        }
    }
}

async fn serve(mut socket: WebSocket, state: &AppState) {
    let first = tokio::time::timeout(HELLO_WITHIN, socket.recv()).await;
    let Ok(Some(Ok(Message::Text(text)))) = first else {
        return;
    };
    let Ok(Frame::Hello(signed)) = serde_json::from_str::<Frame>(&text) else {
        return;
    };
    let collab = &state.collab;
    let at = now();
    if collab.identity.check_hello(&signed, at).is_err()
        || !collab.fresh_nonce(&signed.hello.nonce, at)
    {
        let _ = send(
            &mut socket,
            &Frame::Refused {
                why: "bad_hello".into(),
            },
        )
        .await;
        return;
    }
    let decision = decide(state, &signed.hello, at);
    if let Decision::Unknown = decision {
        let _ = send(
            &mut socket,
            &Frame::Refused {
                why: "unknown".into(),
            },
        )
        .await;
        return;
    }
    if !send(
        &mut socket,
        &Frame::Welcome(collab.identity.welcome(&signed.hello)),
    )
    .await
    {
        return;
    }
    let key = signed.hello.from_key;
    if let Decision::Waiting = decision {
        let _ = send(
            &mut socket,
            &Frame::Status {
                state: "waiting".into(),
            },
        )
        .await;
        return;
    }
    // A known room may have a new name.
    let name = clean_name(&signed.hello.name);
    let _ = state.room.change_if(|room| {
        let changed = room
            .links
            .iter_mut()
            .find(|l| l.key == key)
            .is_some_and(|l| {
                let changed = !name.is_empty() && l.name != name;
                if changed {
                    l.name = name.clone();
                }
                changed
            });
        ((), changed)
    });
    if !send(
        &mut socket,
        &Frame::Status {
            state: "linked".into(),
        },
    )
    .await
    {
        return;
    }
    collab.set_live(
        &key,
        Live {
            connected: true,
            error: None,
        },
    );
    linked(&mut socket, state, &key).await;
    collab.set_live(&key, Live::default());
}

async fn linked(socket: &mut WebSocket, state: &AppState, key: &str) {
    let mut recheck = tokio::time::interval(RECHECK);
    let mut last_heard = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = recheck.tick() => {
                if state.room.read(|r| r.linked(key).is_none_or(|l| !l.approved)) {
                    let _ = send(socket, &Frame::Bye).await;
                    return;
                }
                if last_heard.elapsed() > IDLE {
                    return;
                }
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    last_heard = tokio::time::Instant::now();
                    if let Ok(Frame::Bye) = serde_json::from_str(&text) {
                        state.collab.set_live(key, Live { connected: false, error: Some("broken".into()) });
                        return;
                    }
                }
                Some(Ok(_)) => last_heard = tokio::time::Instant::now(),
                Some(Err(_)) | None => return,
            },
        }
    }
}
