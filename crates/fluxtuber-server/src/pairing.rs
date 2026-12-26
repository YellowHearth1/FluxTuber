//! Pairing a guest's own FluxTuber program with the room (docs/instance-voice/DESIGN.md §5.3).
//! The program can not sign in with Fluxer itself, so it borrows the browser:
//!
//! 1. The program asks `POST /guest/pair` and gets a pairing id, a secret only it knows, a
//!    short code to show, and the address to open in the browser.
//! 2. In the browser the guest signs in as usual; the guest page then shows the code and asks
//!    whether the program shows the same. Matching codes stop a pairing link someone else
//!    started. The guest answers with `POST /guest/pair/{id}/approve` or `/deny`.
//! 3. The program asks `POST /guest/pair/collect` every few seconds and, once approved, gets
//!    its device token, once. The room keeps only its hash (fluxtuber-room `devices.rs`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::http::{AppState, api_error};
use crate::room::now;
use crate::store::{random_bytes, random_token, same_secret};

/// How long a pairing waits for the guest, in seconds.
pub const PAIR_SECS: u64 = 600;
/// Most pairings under way at once; the oldest goes first.
const MAX_PAIRS: usize = 100;
/// Pairings one address may start in a minute.
const START_PER_MINUTE: u32 = 10;
/// Collect calls one address may make in a minute: one every two seconds, with room to spare.
const COLLECT_PER_MINUTE: u32 = 60;
/// Letters and digits of a code, without the ones people mix up (0 O 1 I L B 8 S 5 2 Z G 6).
const CODE_ALPHABET: &[u8] = b"ACDEFHJKMNPRTUVWXY3479";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    Waiting,
    Approved(String),
    Denied,
}

#[derive(Debug, Clone)]
struct Pair {
    /// Who started it, as [`crate::public::network`] counts visitors.
    from: std::net::IpAddr,
    secret_hash: String,
    code: String,
    name: String,
    until: u64,
    answer: Answer,
}

/// Pairings under way, in memory only: a restarted server starts afresh.
#[derive(Debug, Default)]
pub struct Pairs {
    all: Mutex<HashMap<String, Pair>>,
}

impl Pairs {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pair>> {
        let mut all = self.all.lock().unwrap_or_else(|p| p.into_inner());
        let at = now();
        all.retain(|_, p| at < p.until);
        all
    }
}

/// A code like `K7M-4QX` from the system's random source.
fn new_code() -> Option<String> {
    let bytes = random_bytes(6).ok()?;
    let letters: String = bytes
        .iter()
        .map(|b| char::from(CODE_ALPHABET[usize::from(*b) % CODE_ALPHABET.len()]))
        .collect();
    Some(format!("{}-{}", &letters[..3], &letters[3..]))
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/guest/pair", post(start))
        .route("/guest/pair/collect", post(collect))
        .route("/guest/api/pair/{id}", get(show))
        .route("/guest/pair/{id}/approve", post(approve))
        .route("/guest/pair/{id}/deny", post(deny))
}

fn too_many() -> Response {
    api_error(StatusCode::TOO_MANY_REQUESTS, "slow_down", "too many tries")
}

fn gone() -> Response {
    api_error(
        StatusCode::NOT_FOUND,
        "no_such_pairing",
        "no such pairing, or it ran out",
    )
}

#[derive(Deserialize)]
struct StartBody {
    #[serde(default)]
    device_name: String,
    /// The invite the guest was sent, when they are not in the room yet.
    #[serde(default)]
    invite: Option<String>,
}

/// Which pairing makes room for a new one from `from` when the table is full: the oldest one
/// of whoever has started the most, so a flood from a few places pushes out its own and not
/// a friend's waiting pairing.
fn room_for(all: &HashMap<String, Pair>, from: std::net::IpAddr) -> Option<String> {
    let mut counts: HashMap<std::net::IpAddr, usize> = HashMap::new();
    for p in all.values() {
        *counts.entry(p.from).or_default() += 1;
    }
    *counts.entry(from).or_default() += 1;
    let most = counts.values().copied().max()?;
    let tied: Vec<std::net::IpAddr> = counts
        .iter()
        .filter(|(_, n)| **n == most)
        .map(|(at, _)| *at)
        .collect();
    // On a tie someone else's goes, so a newcomer never waits for room.
    let others: Vec<std::net::IpAddr> = tied.iter().copied().filter(|at| *at != from).collect();
    let pick = if others.is_empty() { tied } else { others };
    all.iter()
        .filter(|(_, p)| pick.contains(&p.from))
        .min_by_key(|(_, p)| p.until)
        .or_else(|| all.iter().min_by_key(|(_, p)| p.until))
        .map(|(k, _)| k.clone())
}

/// An invite token as the door accepts it in an address.
fn plain_token(token: &str) -> bool {
    (8..=100).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn start(
    State(state): State<Arc<AppState>>,
    peer: crate::public_http::Peer,
    headers: HeaderMap,
    Json(body): Json<StartBody>,
) -> Response {
    let ip = state.public.visitor(peer.0, &headers);
    if !state.public.allow("pair", ip, START_PER_MINUTE, now()) {
        return too_many();
    }
    if body.invite.as_deref().is_some_and(|t| !plain_token(t)) {
        return api_error(StatusCode::BAD_REQUEST, "unknown_invite", "not an invite");
    }
    let (Ok(id), Ok(secret), Some(code)) = (random_token(16), random_token(32), new_code()) else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "no random");
    };
    let host = state.public_host.clone().unwrap_or_default();
    let sign_in_url = match &body.invite {
        Some(token) => format!("https://{host}/join/{token}?pair={id}"),
        None => format!("https://{host}/guest?pair={id}"),
    };
    {
        let mut all = state.public.pairs.lock();
        let from = crate::public::network(ip);
        if all.len() >= MAX_PAIRS
            && let Some(oldest) = room_for(&all, from)
        {
            all.remove(&oldest);
        }
        all.insert(
            id.clone(),
            Pair {
                from,
                secret_hash: fluxtuber_room::token_hash(&secret),
                code: code.clone(),
                name: fluxtuber_room::devices::clean_name(&body.device_name),
                until: now() + PAIR_SECS,
                answer: Answer::Waiting,
            },
        );
    }
    Json(json!({
        "pair_id": id,
        "pair_secret": secret,
        "code": code,
        "sign_in_url": sign_in_url,
        "expires_in": PAIR_SECS,
    }))
    .into_response()
}

/// The signed-in member, or the answer to send instead.
fn member(state: &AppState, headers: &HeaderMap) -> Result<String, Response> {
    let Some(person) = crate::public_http::guest(state, headers) else {
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "signed_out",
            "not signed in",
        ));
    };
    if state.room.read(|room| room.standing(&person)) != fluxtuber_room::Standing::Member {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "not_a_member",
            "not in the room yet",
        ));
    }
    Ok(person)
}

/// `GET /guest/api/pair/{id}`: the code and the program's name, for the guest to compare.
async fn show(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = member(&state, &headers) {
        return r;
    }
    let all = state.public.pairs.lock();
    match all.get(&id).filter(|p| p.answer == Answer::Waiting) {
        Some(p) => Json(json!({"code": p.code, "device_name": p.name})).into_response(),
        None => gone(),
    }
}

fn decide(state: &AppState, headers: &HeaderMap, id: &str, yes: bool) -> Response {
    let person = match member(state, headers) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let mut all = state.public.pairs.lock();
    let Some(pair) = all.get_mut(id).filter(|p| p.answer == Answer::Waiting) else {
        return gone();
    };
    pair.answer = if yes {
        Answer::Approved(person)
    } else {
        Answer::Denied
    };
    StatusCode::NO_CONTENT.into_response()
}

async fn approve(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    decide(&state, &headers, &id, true)
}

async fn deny(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    decide(&state, &headers, &id, false)
}

#[derive(Deserialize)]
struct CollectBody {
    pair_id: String,
    pair_secret: String,
}

/// `POST /guest/pair/collect`: how the pairing stands; the device token once it is approved.
async fn collect(
    State(state): State<Arc<AppState>>,
    peer: crate::public_http::Peer,
    headers: HeaderMap,
    Json(body): Json<CollectBody>,
) -> Response {
    let ip = state.public.visitor(peer.0, &headers);
    if !state.public.allow("collect", ip, COLLECT_PER_MINUTE, now()) {
        return too_many();
    }
    let answer = {
        let mut all = state.public.pairs.lock();
        let Some(pair) = all.get(&body.pair_id) else {
            return Json(json!({"state": "gone"})).into_response();
        };
        let hash = fluxtuber_room::token_hash(&body.pair_secret);
        if !same_secret(&pair.secret_hash, &hash) {
            return Json(json!({"state": "gone"})).into_response();
        }
        match pair.answer.clone() {
            Answer::Waiting => return Json(json!({"state": "waiting"})).into_response(),
            // Taken once: a second collect finds nothing.
            answer => (answer, all.remove(&body.pair_id).map(|p| p.name)),
        }
    };
    let (Answer::Approved(person), Some(name)) = answer else {
        return Json(json!({"state": "denied"})).into_response();
    };
    let (Ok(device_id), Ok(token)) = (random_token(9), random_token(32)) else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "no random");
    };
    let at = now();
    let added = state.room.change(|room| {
        room.add_device(&device_id, &token, &person, &name, at)
            .is_some()
    });
    match added {
        Ok(true) => {
            state.room.log("paired", &person, &name);
            state.hub.room_changed();
            Json(json!({"state": "approved", "device_token": token, "person": person}))
                .into_response()
        }
        // The guest left or was sent away in between.
        Ok(false) => Json(json!({"state": "denied"})).into_response(),
        Err(e) => {
            tracing::warn!("could not save the room: {e}");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server",
                "could not save",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_easy_to_read() {
        for _ in 0..50 {
            let code = new_code().expect("code");
            assert_eq!(code.len(), 7);
            assert_eq!(&code[3..4], "-");
            assert!(
                code.bytes()
                    .filter(|b| *b != b'-')
                    .all(|b| CODE_ALPHABET.contains(&b))
            );
        }
        assert!(plain_token("abcDEF12_-"));
        assert!(!plain_token("short"));
        assert!(!plain_token("has/slash12"));
    }

    #[test]
    fn a_flood_pushes_out_its_own_pairings() {
        let ip = |s: &str| s.parse::<std::net::IpAddr>().expect("ip");
        let pair = |from: &str, until: u64| Pair {
            from: ip(from),
            secret_hash: String::new(),
            code: String::new(),
            name: String::new(),
            until,
            answer: Answer::Waiting,
        };
        let mut all = HashMap::new();
        all.insert("friend".to_owned(), pair("192.0.2.1", 1));
        for i in 0..5 {
            all.insert(format!("flood{i}"), pair("198.51.100.7", 10 + i));
        }
        assert_eq!(room_for(&all, ip("192.0.2.9")).as_deref(), Some("flood0"));
        assert_eq!(
            room_for(&all, ip("198.51.100.7")).as_deref(),
            Some("flood0")
        );
        // Everyone once: the oldest of someone else goes.
        let mut even = HashMap::new();
        even.insert("a".to_owned(), pair("192.0.2.1", 5));
        even.insert("b".to_owned(), pair("192.0.2.2", 3));
        assert_eq!(room_for(&even, ip("192.0.2.3")).as_deref(), Some("b"));
    }
}
