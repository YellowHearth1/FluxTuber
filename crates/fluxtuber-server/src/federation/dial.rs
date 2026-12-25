//! The side that got a collab link: looks the other room up, then keeps its socket up.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, StreamExt as _};
use serde::{Deserialize, Serialize};
use tokio_tungstenite::tungstenite::Message;

use super::{Frame, Live, MAX_FRAME, lock, room_name};
use crate::http::AppState;
use crate::member_link::Link;
use crate::room::now;

/// How long the other side may take to answer the hello.
const ANSWER: Duration = Duration::from_secs(10);
/// How often to ask again while the other host has not approved yet.
const WAITING: Duration = Duration::from_secs(5);
/// How often the link is looked at, to say bye soon after this host broke it.
const RECHECK: Duration = Duration::from_secs(5);
const PING: Duration = Duration::from_secs(20);

/// What a room's door says about itself at `/.well-known/fluxtuber`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Look {
    pub name: String,
    pub key: String,
    pub fingerprint: String,
    /// Where it is dialled.
    pub address: String,
}

#[derive(Deserialize)]
struct WellKnown {
    v: u32,
    #[serde(default)]
    name: String,
    key: String,
}

/// Fetches the other room's name and key, for its host to check before linking.
pub async fn look(link: &Link) -> Result<Look, String> {
    let http = reqwest::Client::builder()
        .timeout(fluxtuber_link::HTTP_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(fluxtuber_link::CLIENT_NAME)
        .build()
        .map_err(|_| "unreachable".to_owned())?;
    let reply = http
        .get(format!("{}/.well-known/fluxtuber", link.base))
        .send()
        .await
        .map_err(|_| "unreachable".to_owned())?;
    if !reply.status().is_success() {
        return Err("not_a_room".into());
    }
    let known: WellKnown = reply.json().await.map_err(|_| "not_a_room".to_owned())?;
    let key = fluxtuber_room::fed::parse_key(&known.key)
        .filter(|_| known.v == fluxtuber_room::fed::VERSION)
        .ok_or("not_a_room")?;
    Ok(Look {
        name: fluxtuber_room::collab::clean_name(&known.name),
        key: known.key,
        fingerprint: fluxtuber_room::fed::fingerprint(&key),
        address: link.base.clone(),
    })
}

/// Why one connection ended.
enum Ended {
    /// The link is gone here, or no longer approved: stop.
    Gone,
    /// The other host has not approved yet.
    Waiting,
    /// Try again after a while.
    Lost,
    /// The other side does not take this link any more.
    Refused(String),
}

/// Keeps the link to `key` up while it is approved here.
pub async fn run(state: Arc<AppState>, key: String) {
    let collab = &state.collab;
    let mut backoff = fluxtuber_link::FIRST_BACKOFF;
    loop {
        let wait = match once(&state, &key).await {
            Ended::Gone => {
                collab.set_live(&key, Live::default());
                return;
            }
            Ended::Refused(why) => {
                collab.set_live(
                    &key,
                    Live {
                        connected: false,
                        error: Some(why),
                    },
                );
                return;
            }
            Ended::Waiting => {
                collab.set_live(
                    &key,
                    Live {
                        connected: false,
                        error: Some("waiting".into()),
                    },
                );
                WAITING
            }
            Ended::Lost => {
                let mut live = collab.live(&key);
                live.connected = false;
                live.error.get_or_insert_with(|| "unreachable".into());
                collab.set_live(&key, live);
                backoff = (backoff * 2).min(fluxtuber_link::MAX_BACKOFF);
                backoff
            }
        };
        tokio::time::sleep(wait).await;
    }
}

async fn next_frame<S>(socket: &mut S) -> Option<Frame>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        match tokio::time::timeout(ANSWER, socket.next()).await.ok()?? {
            Ok(Message::Text(text)) if text.len() <= MAX_FRAME => {
                return serde_json::from_str(&text).ok();
            }
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            _ => return None,
        }
    }
}

async fn once(state: &Arc<AppState>, key: &str) -> Ended {
    let Some(link) = state.room.read(|r| r.linked(key).cloned()) else {
        return Ended::Gone;
    };
    if !link.approved || !link.we_dial() {
        return Ended::Gone;
    }
    let collab = &state.collab;
    let url = Link::socket_at(&link.address, "/fed/ws");
    let Ok((mut socket, _)) = tokio_tungstenite::connect_async(url.as_str()).await else {
        return Ended::Lost;
    };
    let Ok(nonce) = crate::store::random_token(16) else {
        return Ended::Lost;
    };
    let invite = lock(&collab.invites).get(key).cloned();
    let hello = collab.identity.hello(
        fluxtuber_room::fed::Dial {
            key: key.to_owned(),
            name: room_name(state),
            invite,
        },
        nonce,
        now(),
    );
    let sent = Frame::Hello(hello.clone()).text();
    if socket.send(Message::Text(sent.into())).await.is_err() {
        return Ended::Lost;
    }
    match next_frame(&mut socket).await {
        Some(Frame::Welcome(w)) if fluxtuber_room::fed::check_welcome(&hello.hello, &w).is_ok() => {
        }
        Some(Frame::Refused { why }) => return Ended::Refused(why),
        // A door that answers for another key is not the room that was approved.
        Some(Frame::Welcome(_)) => return Ended::Refused("wrong_key".into()),
        _ => return Ended::Lost,
    }
    // The invite is used up once the other side has seen it.
    lock(&collab.invites).remove(key);
    match next_frame(&mut socket).await {
        Some(Frame::Status { state: s }) if s == "linked" => {}
        Some(Frame::Status { .. }) => return Ended::Waiting,
        Some(Frame::Refused { why }) => return Ended::Refused(why),
        _ => return Ended::Lost,
    }
    collab.set_live(
        key,
        Live {
            connected: true,
            error: None,
        },
    );
    linked(state, key, &mut socket).await
}

/// The link is up: pings, and a bye when this host breaks it.
async fn linked<S>(state: &AppState, key: &str, socket: &mut S) -> Ended
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
        + futures_util::Sink<Message>
        + Unpin,
{
    let mut recheck = tokio::time::interval(RECHECK);
    let mut ping = tokio::time::interval(PING);
    loop {
        tokio::select! {
            _ = recheck.tick() => {
                if state.room.read(|r| r.linked(key).is_none_or(|l| !l.approved)) {
                    let _ = socket.send(Message::Text(Frame::Bye.text().into())).await;
                    return Ended::Gone;
                }
            }
            _ = ping.tick() => {
                if socket.send(Message::Text(Frame::Ping.text().into())).await.is_err() {
                    return Ended::Lost;
                }
            }
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    if let Ok(Frame::Bye) = serde_json::from_str(&text) {
                        return Ended::Refused("broken".into());
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Ended::Lost,
            },
        }
    }
}
