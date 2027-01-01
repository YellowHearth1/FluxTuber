//! The side that made the collab link: `GET /fed/ws` on the public door, or a connection by key
//! ([`crate::p2p`]); both come here as a [`Pipe`].

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use fluxtuber_room::collab::{Linked, clean_name};

use super::wire::{Pipe, Wire};
use super::{Frame, Live, MAX_FRAME};
use crate::http::AppState;
use crate::room::now;

/// Hellos one address may send in a minute.
const HELLOS_PER_MINUTE: u32 = 10;
/// How long the dialler has to say hello.
const HELLO_WITHIN: Duration = Duration::from_secs(10);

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
    ws.max_message_size(super::wire::MAX_BINARY)
        .on_upgrade(move |socket| async move {
            serve(super::wire::from_axum(socket), &state, None).await;
        })
}

async fn send(pipe: &Pipe, frame: &Frame) -> bool {
    pipe.tx.send(Wire::Text(frame.text())).await.is_ok()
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
                    effects: false,
                    hidden: Vec::new(),
                    own_avatars: Default::default(),
                    p2p: None,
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

/// Serves one collab socket. `by_key` is this room's direct-connection key when the socket came
/// in by key: the welcome is then followed by this room's signature over that key, so the dialler
/// knows nobody passed the welcome on.
pub(crate) async fn serve(mut pipe: Pipe, state: &Arc<AppState>, by_key: Option<[u8; 32]>) {
    let first = tokio::time::timeout(HELLO_WITHIN, pipe.rx.recv()).await;
    let Ok(Some(Wire::Text(text))) = first else {
        return;
    };
    if text.len() > MAX_FRAME {
        return;
    }
    let Ok(Frame::Hello(signed)) = serde_json::from_str::<Frame>(&text) else {
        return;
    };
    let collab = &state.collab;
    let at = now();
    if collab.identity.check_hello(&signed, at).is_err()
        || !collab.fresh_nonce(&signed.hello.nonce, at)
    {
        let _ = send(
            &pipe,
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
            &pipe,
            &Frame::Refused {
                why: "unknown".into(),
            },
        )
        .await;
        return;
    }
    if !send(
        &pipe,
        &Frame::Welcome(collab.identity.welcome(&signed.hello)),
    )
    .await
    {
        return;
    }
    if let Some(endpoint) = by_key {
        let sig = collab.identity.bind(&endpoint);
        if !send(&pipe, &Frame::Bind { sig }).await {
            return;
        }
    }
    let key = signed.hello.from_key;
    if let Decision::Waiting = decision {
        let _ = send(
            &pipe,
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
        &pipe,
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
    let ended = super::session::run(state, &key, pipe).await;
    let error = matches!(ended, super::session::Ended::Broken).then(|| "broken".to_owned());
    collab.set_live(
        &key,
        Live {
            connected: false,
            error,
        },
    );
}
