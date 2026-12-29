//! The host's side of the room, on the private address only: invites, people waiting,
//! members and bans (docs/instance-voice/DESIGN.md §5.3).
//!
//! `GET /api/room` shows everything. An invite's token is shown once, in the answer that makes
//! it, as a link; the server keeps only its hash.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use fluxtuber_room::{Invite, NewInvite, Refused, Room};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::http::{AppState, api_error};
use crate::room::now;
use crate::store::{random_hex, random_token};

/// Longest an invite may work, in hours: a month.
const MAX_HOURS: u64 = 24 * 31;
/// Most sign-ins one invite may allow.
const MAX_USES: u32 = 100;
/// Most members the host may allow.
const MAX_MEMBERS: usize = 100;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/room", get(view))
        .route("/api/room/settings", put(settings))
        .route(
            "/api/room/oauth-secret",
            put(set_secret).delete(forget_secret),
        )
        .route("/api/room/invites", post(add_invite))
        .route("/api/room/invites/{id}", delete(revoke_invite))
        .route("/api/room/devices/{id}", delete(revoke_device))
        .route("/api/room/people/{person}/approve", post(approve))
        .route("/api/room/people/{person}/deny", post(deny))
        .route("/api/room/people/{person}/kick", post(kick))
        .route("/api/room/people/{person}/ban", post(ban))
        .route("/api/room/people/{person}/unban", post(unban))
        .route("/api/room/people/{person}/avatar/show", post(show_avatar))
        .route(
            "/api/room/people/{person}/avatar/refuse",
            post(refuse_avatar),
        )
        .route(
            "/api/room/people/{person}/avatar/pending",
            get(pending_avatar),
        )
        .route(
            "/api/room/people/{person}/avatar/pending/image",
            get(pending_image),
        )
}

fn invite_view(i: &Invite, at: u64) -> Value {
    json!({
        "id": i.id,
        "label": i.label,
        "uses_left": i.uses_left,
        "expires_at": i.expires_at,
        "auto_approve": i.auto_approve,
        "created_at": i.created_at,
        "used": i.used,
        "open": i.open(at),
    })
}

/// Everything the host's page shows. Token hashes and sessions stay out.
fn room_view(state: &AppState, room: &Room) -> Value {
    let at = now();
    let door = state.public.listening.is_some();
    json!({
        "door": {
            "open": door,
            "host": state.public_host,
            "redirect_uri": state.public_host.as_ref().map(|h| format!("https://{h}/auth/fluxer/callback")),
            "ready": state.fluxer.oauth().is_some(),
            "has_secret": state.fluxer.has_oauth_secret(),
            // The lasting page of an open or moderated room.
            "join_page": state.public.door().and(state.public_host.as_ref()).map(|h| format!("https://{h}/join")),
            // `--access` chose the page, so the Room page can not change it.
            "door_from_command_line": state.access != crate::config::AccessMode::Private,
        },
        "settings": room.settings,
        "invites": room.invites.iter().map(|i| invite_view(i, at)).collect::<Vec<_>>(),
        "requests": room.requests,
        "members": room.members,
        "bans": room.bans,
        // Guests' paired programs, without their token hashes.
        "devices": room.devices.iter().map(|d| json!({
            "id": d.id,
            "person": d.person,
            "name": d.name,
            "created_at": d.created_at,
        })).collect::<Vec<_>>(),
        // How many devices of each member talk through their own microphone now.
        "mics": room
            .members
            .iter()
            .filter_map(|m| {
                let id = state.fluxer.stored_id(&m.profile.person)?;
                let n = state.hub.guest_devices(&id);
                (n > 0).then(|| (m.profile.person.clone(), n))
            })
            .collect::<std::collections::BTreeMap<_, _>>(),
    })
}

async fn view(State(state): State<Arc<AppState>>) -> Response {
    // Drop what ran out before showing it.
    let shown = state.room.change(|room| {
        room.expire(now());
        room_view(&state, room)
    });
    answer(shown)
}

fn answer(result: Result<Value, crate::library::LibraryError>) -> Response {
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => crate::http::library_error(e),
    }
}

#[derive(Deserialize)]
struct SettingsBody {
    review_avatars: bool,
    max_members: usize,
    /// Left out, it stays as it is.
    #[serde(default)]
    guest_mics: Option<bool>,
    /// What other hosts see this room called in a collab; left out, it stays.
    #[serde(default)]
    name: Option<String>,
    /// The page for everyone, `/join`; left out, it stays.
    #[serde(default)]
    door: Option<fluxtuber_room::DoorMode>,
}

async fn settings(State(state): State<Arc<AppState>>, Json(body): Json<SettingsBody>) -> Response {
    if !(1..=MAX_MEMBERS).contains(&body.max_members) {
        return api_error(StatusCode::BAD_REQUEST, "bad_max_members", "1 to 100");
    }
    let door = body
        .door
        .filter(|d| *d != state.room.read(|r| r.settings.door));
    if let Some(mode) = door {
        if !mode.is_off() && state.public.listening.is_none() {
            return api_error(
                StatusCode::CONFLICT,
                "no_public_door",
                "the page for everyone needs the public door",
            );
        }
        if state.access != crate::config::AccessMode::Private {
            return api_error(
                StatusCode::CONFLICT,
                "access_from_command_line",
                "--access sets the page for everyone while FluxTuber runs",
            );
        }
        if let Err(e) = crate::open_door::apply(&state, mode) {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", &e);
        }
    }
    answer(state.room.change(|room| {
        if let Some(mode) = door {
            room.settings.door = mode;
        }
        room.settings.review_avatars = body.review_avatars;
        room.settings.max_members = body.max_members;
        if let Some(on) = body.guest_mics {
            room.settings.guest_mics = on;
        }
        if let Some(name) = &body.name {
            room.settings.name = fluxtuber_room::collab::clean_name(name);
        }
        room_view(&state, room)
    }))
}

#[derive(Deserialize)]
struct SecretBody {
    secret: String,
}

async fn set_secret(State(state): State<Arc<AppState>>, Json(body): Json<SecretBody>) -> Response {
    match state.fluxer.set_oauth_secret(Some(&body.secret)) {
        Ok(()) => view(State(state)).await,
        Err(crate::library::LibraryError::Invalid(code)) => {
            api_error(StatusCode::BAD_REQUEST, &code, &code)
        }
        Err(e) => crate::http::library_error(e),
    }
}

async fn forget_secret(State(state): State<Arc<AppState>>) -> Response {
    match state.fluxer.set_oauth_secret(None) {
        Ok(()) => view(State(state)).await,
        Err(e) => crate::http::library_error(e),
    }
}

#[derive(Deserialize)]
struct InviteBody {
    #[serde(default)]
    label: String,
    /// Sign-ins it allows; none for no limit.
    #[serde(default)]
    uses: Option<u32>,
    /// How long it works; none for ever.
    #[serde(default)]
    hours: Option<u64>,
    #[serde(default)]
    auto_approve: bool,
}

async fn add_invite(State(state): State<Arc<AppState>>, Json(body): Json<InviteBody>) -> Response {
    let Some(host) = state.public_host.clone() else {
        return api_error(
            StatusCode::CONFLICT,
            "no_public_host",
            "start with --public-host",
        );
    };
    if body.uses.is_some_and(|u| !(1..=MAX_USES).contains(&u)) {
        return api_error(StatusCode::BAD_REQUEST, "bad_uses", "1 to 100");
    }
    if body.hours.is_some_and(|h| !(1..=MAX_HOURS).contains(&h)) {
        return api_error(StatusCode::BAD_REQUEST, "bad_hours", "1 to 744");
    }
    let (Ok(token), Ok(id)) = (random_token(24), random_hex(6)) else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "no randomness");
    };
    let new = NewInvite {
        id,
        label: body.label,
        uses: body.uses,
        lasts: body.hours.map(|h| h * 3600),
        auto_approve: body.auto_approve,
    };
    let at = now();
    let made = state
        .room
        .change(|room| room.add_invite(&token, new, at).map(|i| invite_view(i, at)));
    match made {
        Ok(Ok(invite)) => {
            state
                .room
                .log("invite", "", invite["label"].as_str().unwrap_or_default());
            Json(json!({"invite": invite, "link": format!("https://{host}/join/{token}")}))
                .into_response()
        }
        Ok(Err(e)) => api_error(StatusCode::CONFLICT, "too_many_invites", e),
        Err(e) => crate::http::library_error(e),
    }
}

async fn revoke_invite(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.room.change(|room| room.revoke_invite(&id)) {
        Ok(true) => view(State(state)).await,
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_invite", id),
        Err(e) => crate::http::library_error(e),
    }
}

/// The host takes back a guest's paired program; it can not talk any more.
async fn revoke_device(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.room.change(|room| room.revoke_device(&id)) {
        Ok(true) => view(State(state)).await,
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_device", id),
        Err(e) => crate::http::library_error(e),
    }
}

/// The person's name, for the log.
fn name_of(state: &AppState, person: &str) -> String {
    state
        .room
        .read(|room| room.profile(person).map(|p| p.name().to_owned()))
        .unwrap_or_default()
}

/// Runs a change on one person and answers with the room, or 404 when it found nobody.
async fn on_person(
    state: Arc<AppState>,
    person: &str,
    what: &str,
    change: impl FnOnce(&mut Room) -> bool,
) -> Response {
    let name = name_of(&state, person);
    match state.room.change(change) {
        Ok(true) => {
            state.room.log(what, person, &name);
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_person", person),
        Err(e) => crate::http::library_error(e),
    }
}

/// `123` or `123@host` as the room keeps people: always with the host.
fn full_id(state: &AppState, text: &str) -> Option<String> {
    let id = fluxtuber_fluxer::identity::PersonId::parse(text.trim())?;
    Some(match id.instance() {
        Some(_) => id.to_string(),
        None => format!("{}@{}", id.user(), state.fluxer.home_host()),
    })
}

async fn approve(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    let name = name_of(&state, &person);
    match state.room.change(|room| room.approve(&person, now())) {
        Ok(Ok(())) => {
            state.room.log("approved", &person, &name);
            view(State(state)).await
        }
        Ok(Err(Refused::Full)) => api_error(StatusCode::CONFLICT, "room_full", "room is full"),
        Ok(Err(_)) => api_error(StatusCode::NOT_FOUND, "no_such_person", person),
        Err(e) => crate::http::library_error(e),
    }
}

async fn deny(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    let p = person.clone();
    on_person(state, &person, "denied", move |room| room.deny(&p)).await
}

async fn kick(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    let p = person.clone();
    crate::guest_avatars::forget(&state, &person).await;
    on_person(state, &person, "kicked", move |room| room.kick(&p)).await
}

async fn decide(state: Arc<AppState>, person: String, shown: bool) -> Response {
    match crate::guest_avatars::decide(&state, &person, shown).await {
        Ok(true) => {
            let what = if shown {
                "avatar_shown"
            } else {
                "avatar_refused"
            };
            let name = name_of(&state, &person);
            state.room.log(what, &person, &name);
            view(State(state)).await
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "nothing_waits", person),
        Err(e) => crate::http::library_error(e),
    }
}

async fn show_avatar(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    decide(state, person, true).await
}

async fn refuse_avatar(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    decide(state, person, false).await
}

/// `GET /api/room/people/{person}/avatar/pending`: the waiting avatar's name, size and
/// pictures, for the host's check.
async fn pending_avatar(
    State(state): State<Arc<AppState>>,
    Path(person): Path<String>,
) -> Response {
    let Some(avatar) = crate::guest_avatars::pending(&state, &person).await else {
        return api_error(StatusCode::NOT_FOUND, "nothing_waits", person);
    };
    let m = &avatar.manifest;
    Json(json!({
        "name": m.name,
        "width": m.canvas.width,
        "height": m.canvas.height,
        "images": avatar.images.keys().collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct ImageQuery {
    path: String,
}

async fn pending_image(
    State(state): State<Arc<AppState>>,
    Path(person): Path<String>,
    axum::extract::Query(q): axum::extract::Query<ImageQuery>,
    headers: axum::http::HeaderMap,
) -> Response {
    let Some(avatar) = crate::guest_avatars::pending(&state, &person).await else {
        return api_error(StatusCode::NOT_FOUND, "nothing_waits", person);
    };
    let Some(bytes) = avatar.images.get(&q.path) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_image", q.path);
    };
    let Some(kind) = fluxtuber_format::ImageKind::sniff(bytes) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_image", q.path);
    };
    crate::http::picture(&headers, kind.mime(), bytes.clone())
}

async fn ban(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    let Some(person) = full_id(&state, &person) else {
        return api_error(StatusCode::BAD_REQUEST, "bad_fluxer_id", person);
    };
    let name = name_of(&state, &person);
    let p = person.clone();
    crate::guest_avatars::forget(&state, &person).await;
    on_person(state, &person, "banned", move |room| {
        room.ban(&p, &name, now());
        true
    })
    .await
}

async fn unban(State(state): State<Arc<AppState>>, Path(person): Path<String>) -> Response {
    let p = person.clone();
    on_person(state, &person, "unbanned", move |room| room.unban(&p)).await
}
