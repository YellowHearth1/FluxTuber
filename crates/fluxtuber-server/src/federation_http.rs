//! `/api/collab`: collabs with other FluxTubers, for the window, and the door's
//! `/.well-known/fluxtuber`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use fluxtuber_room::collab::{COLLAB_INVITE_SECS, Linked};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::federation::{self, room_name};
use crate::http::{AppState, api_error, library_error};
use crate::member_link::Link;
use crate::room::now;
use crate::store::random_token;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/collab", get(view))
        .route("/api/collab/invites", post(make_invite))
        .route("/api/collab/invites/{id}", delete(revoke_invite))
        .route("/api/collab/look", post(look))
        .route("/api/collab/join", post(join))
        .route("/api/collab/links/{key}/approve", post(approve))
        .route("/api/collab/links/{key}", delete(break_link))
        .route(
            "/api/collab/links/{key}/effects",
            axum::routing::put(link_effects),
        )
        .route(
            "/api/collab/links/{key}/hidden",
            axum::routing::put(link_hide),
        )
        .route("/api/collab/share", axum::routing::put(share))
}

/// `GET /.well-known/fluxtuber` on the public door: this room's name and key.
pub async fn well_known(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "v": fluxtuber_room::fed::VERSION,
        "name": room_name(&state),
        "key": state.collab.identity.public_text(),
        "fed": "/fed",
        "software": "fluxtuber",
    }))
}

fn summary(state: &AppState) -> Value {
    let collab = &state.collab;
    // Read before the room is locked below: the name may come from it.
    let name = room_name(state);
    state.room.read(|room| {
        let at = now();
        json!({
            "name": name,
            "chosen_name": room.settings.name,
            "key": collab.identity.public_text(),
            "fingerprint": collab.identity.fingerprint(),
            "door": state.public_host.is_some(),
            "invites": room.collab_invites.iter().filter(|i| at < i.expires_at).map(|i| json!({
                "id": i.id,
                "expires_at": i.expires_at,
            })).collect::<Vec<_>>(),
            "links": room.links.iter().map(|l| link_view(state, l)).collect::<Vec<_>>(),
            "shared": room.shared,
        })
    })
}

fn link_view(state: &AppState, l: &Linked) -> Value {
    let fingerprint = fluxtuber_room::fed::parse_key(&l.key)
        .map(|k| fluxtuber_room::fed::fingerprint(&k))
        .unwrap_or_default();
    let live = state.collab.live(&l.key);
    let people: Vec<String> = state
        .collab
        .remote_people()
        .into_iter()
        .filter(|(key, _)| *key == l.key)
        .map(|(_, r)| r.name)
        .collect();
    json!({
        "people": people,
        "key": l.key,
        "fingerprint": fingerprint,
        "name": l.name,
        "address": l.address,
        "approved": l.approved,
        "effects": l.effects,
        "we_dial": l.we_dial(),
        "since": l.since,
        "connected": live.connected,
        "error": live.error,
    })
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    Json(summary(&state)).into_response()
}

async fn make_invite(State(state): State<Arc<AppState>>) -> Response {
    let Some(host) = state.public_host.clone() else {
        return api_error(StatusCode::CONFLICT, "no_door", "the public door is closed");
    };
    let (Ok(id), Ok(token)) = (random_token(6), random_token(16)) else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "no random");
    };
    let at = now();
    match state.room.change(|room| {
        room.add_collab_invite(&id, &token, at);
    }) {
        Ok(()) => Json(json!({
            "link": format!("https://{host}/fed/invite/{token}"),
            "expires_in": COLLAB_INVITE_SECS,
        }))
        .into_response(),
        Err(e) => library_error(e),
    }
}

async fn revoke_invite(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.room.change(|room| room.revoke_collab_invite(&id)) {
        Ok(true) => view(State(state)).await,
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_invite", id),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct LinkBody {
    link: String,
    /// On `join`: the key the host saw on `look`, so the room that is linked is that one.
    #[serde(default)]
    key: Option<String>,
}

fn parse(text: &str) -> Result<Link, Response> {
    Link::parse_at(text, "/fed/invite/").ok_or_else(|| {
        api_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "bad_link",
            "an https collab link",
        )
    })
}

/// Looks the other room up: its name, key and fingerprint, for the host to check.
async fn look(Json(body): Json<LinkBody>) -> Response {
    let link = match parse(&body.link) {
        Ok(l) => l,
        Err(r) => return r,
    };
    match federation::look(&link).await {
        Ok(look) => Json(look).into_response(),
        Err(code) => api_error(StatusCode::BAD_GATEWAY, &code, "no room there"),
    }
}

/// The host said yes on this side: keep the link and dial.
async fn join(State(state): State<Arc<AppState>>, Json(body): Json<LinkBody>) -> Response {
    let link = match parse(&body.link) {
        Ok(l) => l,
        Err(r) => return r,
    };
    let look = match federation::look(&link).await {
        Ok(look) => look,
        Err(code) => return api_error(StatusCode::BAD_GATEWAY, &code, "no room there"),
    };
    if body.key.as_deref() != Some(look.key.as_str()) {
        return api_error(
            StatusCode::CONFLICT,
            "key_changed",
            "the room's key is not the one shown",
        );
    }
    if look.key == state.collab.identity.public_text() {
        return api_error(StatusCode::CONFLICT, "own_room", "this is this room");
    }
    let added = state.room.change(|room| {
        room.add_link(Linked {
            key: look.key.clone(),
            name: look.name.clone(),
            address: look.address.clone(),
            approved: true,
            since: now(),
            effects: false,
            hidden: Vec::new(),
        })
    });
    match added {
        Ok(true) => {
            federation::dial_now(&state, &look.key, link.invite);
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::CONFLICT, "too_many_links", "ten at most"),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct HideBody {
    person: String,
    hidden: bool,
}

/// The host keeps one of that room's people off this stream, or shows them again.
async fn link_hide(
    State(state): State<Arc<AppState>>,
    Path(key): Path<String>,
    Json(body): Json<HideBody>,
) -> Response {
    match state
        .room
        .change(|room| room.link_hide(&key, &body.person, body.hidden))
    {
        Ok(true) => {
            state.hub.roster_changed();
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_link", key),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct OnBody {
    on: bool,
}

/// The host lets effects from that room's viewers play here, or stops it.
async fn link_effects(
    State(state): State<Arc<AppState>>,
    Path(key): Path<String>,
    Json(body): Json<OnBody>,
) -> Response {
    match state.room.change(|room| room.link_effects(&key, body.on)) {
        Ok(true) => view(State(state)).await,
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_link", key),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct ShareBody {
    /// The person on the stream list.
    id: String,
    on: bool,
}

/// The host shows one of their own people in linked rooms, or stops.
async fn share(State(state): State<Arc<AppState>>, Json(body): Json<ShareBody>) -> Response {
    let Some(id) = state.fluxer.stored_id(&body.id) else {
        return api_error(StatusCode::BAD_REQUEST, "bad_fluxer_id", body.id);
    };
    match state.room.change(|room| room.share(&id, body.on)) {
        Ok(_) => {
            state.hub.room_changed();
            view(State(state)).await
        }
        Err(e) => library_error(e),
    }
}

async fn approve(State(state): State<Arc<AppState>>, Path(key): Path<String>) -> Response {
    match state.room.change(|room| room.approve_link(&key)) {
        Ok(true) => {
            state.hub.room_changed();
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_link", key),
        Err(e) => library_error(e),
    }
}

async fn break_link(State(state): State<Arc<AppState>>, Path(key): Path<String>) -> Response {
    match state.room.change(|room| room.break_link(&key)) {
        Ok(true) => {
            // The socket says bye on its next look at the room.
            let state2 = state.clone();
            let key2 = key.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                federation::forget(&state2, &key2);
                federation::forget_avatars(&state2).await;
            });
            state.hub.room_changed();
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_link", key),
        Err(e) => library_error(e),
    }
}
