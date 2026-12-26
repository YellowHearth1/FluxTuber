//! Signing a guest in with Fluxer: the start that sends the browser to Fluxer with a PKCE
//! challenge, and the callback that checks the answer and lets the guest into the room.

use std::sync::Arc;

use axum::Form;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Redirect, Response};
use fluxtuber_fluxer::oauth::{Client, UserInfo};
use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
pub(super) struct StartForm {
    invite: String,
}

/// The Fluxer API of the home instance, from the cache or by asking the instance.
pub(super) async fn fluxer_api(state: &AppState, instance: &str) -> Option<String> {
    if let Some(api) = state.public.cached_api(instance) {
        return Some(api);
    }
    if state.public.api_failed_lately(instance, now()) {
        return None;
    }
    let api = fluxtuber_fluxer::discovery::find_gateway(instance)
        .await
        .ok()
        .and_then(|found| found.api);
    match &api {
        Some(api) => state.public.keep_api(instance, api),
        None => state.public.api_failed(instance, now()),
    }
    api
}

/// Where the guest goes when something went wrong: the guest page says why.
fn back(code: &str) -> Response {
    Redirect::to(&format!("/guest?e={code}")).into_response()
}

fn redirect_uri(state: &AppState) -> String {
    format!(
        "https://{}/auth/fluxer/callback",
        state.public_host.as_deref().unwrap_or_default()
    )
}

/// `POST /auth/fluxer/start`: checks the invite, remembers the sign-in and sends the browser
/// to Fluxer with a PKCE challenge.
pub(super) async fn start(
    State(state): State<Arc<AppState>>,
    Peer(peer): Peer,
    headers: HeaderMap,
    Form(form): Form<StartForm>,
) -> Response {
    if !state.public.allow(
        "start",
        state.public.visitor(peer, &headers),
        SIGN_IN_PER_MINUTE,
        now(),
    ) {
        return back("slow_down");
    }
    if !state.public.over_https(peer, &headers) {
        return back("needs_https");
    }
    if let Err(r) = state
        .room
        .read(|room| room.check_invite(&form.invite, now()).map(|_| ()))
    {
        return back(refused_code(r));
    }
    let Some((instance, app_id, secret)) = state.fluxer.oauth() else {
        return back("not_ready");
    };
    let Some(api) = fluxer_api(&state, &instance).await else {
        return back("fluxer_unreachable");
    };
    let (Ok(sign_in), Ok(verifier)) = (random_token(24), random_token(32)) else {
        return back("server");
    };
    let challenge = b64::url(&sha256::sha256(verifier.as_bytes()));
    let Ok(client) = Client::new(&api, &app_id, &secret) else {
        return back("server");
    };
    let to = client.authorize_url(&redirect_uri(&state), &sign_in, &challenge);
    let at = now();
    state.public.start_sign_in(
        sign_in.clone(),
        Pending {
            verifier,
            invite: form.invite,
            until: at + SIGN_IN_SECS,
        },
        at,
    );
    let mut r = Redirect::to(&to).into_response();
    let pre = format!(
        "{PRE_COOKIE}={sign_in}; Path=/; Max-Age={SIGN_IN_SECS}; HttpOnly; Secure; SameSite=Lax"
    );
    r.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&pre).expect("cookie"),
    );
    r
}

#[derive(Deserialize)]
pub(super) struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// `GET /auth/fluxer/callback`: Fluxer's answer. The state must match this browser's cookie
/// and a sign-in under way, once; then the code tells who signed in.
pub(super) async fn callback(
    State(state): State<Arc<AppState>>,
    Peer(peer): Peer,
    headers: HeaderMap,
    Query(answer): Query<Callback>,
) -> Response {
    if !state.public.allow(
        "callback",
        state.public.visitor(peer, &headers),
        SIGN_IN_PER_MINUTE,
        now(),
    ) {
        return back("slow_down");
    }
    let mut r = finish(&state, answer, cookie(&headers, PRE_COOKIE)).await;
    r.headers_mut()
        .append(header::SET_COOKIE, clear(PRE_COOKIE));
    r
}

async fn finish(state: &AppState, answer: Callback, pre: Option<String>) -> Response {
    let (Some(sent), Some(pre)) = (answer.state, pre) else {
        return back("expired");
    };
    if !crate::store::same_secret(&sent, &pre) {
        return back("expired");
    }
    let Some(pending) = state.public.finish_sign_in(&sent, now()) else {
        return back("expired");
    };
    if answer.error.is_some() {
        return back("declined");
    }
    let Some(code) = answer.code.filter(|c| !c.is_empty() && c.len() <= 256) else {
        return back("declined");
    };
    let Some((instance, app_id, secret)) = state.fluxer.oauth() else {
        return back("not_ready");
    };
    let Some(api) = fluxer_api(state, &instance).await else {
        return back("fluxer_unreachable");
    };
    let Ok(client) = Client::new(&api, &app_id, &secret) else {
        return back("server");
    };
    let user = match client
        .sign_in(&code, &redirect_uri(state), &pending.verifier)
        .await
    {
        Ok(u) => u,
        Err(e) => {
            warn!("sign-in with Fluxer failed: {e}");
            return back("fluxer_refused");
        }
    };
    if user.bot || user.system {
        return back("not_a_person");
    }
    enter(state, user, &pending.invite)
}

/// Lets the person in or puts them in the queue, and gives the browser a session.
fn enter(state: &AppState, user: UserInfo, invite: &str) -> Response {
    let Some(id) =
        fluxtuber_fluxer::identity::PersonId::parse(&user.id).filter(|id| id.instance().is_none())
    else {
        return back("fluxer_refused");
    };
    let profile = Profile {
        person: format!("{}@{}", id.user(), state.fluxer.home_host()),
        username: user.username,
        global_name: user.global_name.filter(|n| !n.trim().is_empty()),
        avatar: user.avatar,
    };
    let person = profile.person.clone();
    let name = profile.name().to_owned();
    let Ok(token) = random_token(32) else {
        return back("server");
    };
    let at = now();
    let result = state.room.change(|room| {
        let standing = room.sign_in(invite, profile, at)?;
        room.add_session(&token, &person, at);
        Ok::<_, Refused>(standing)
    });
    let standing = match result {
        Ok(Ok(s)) => s,
        Ok(Err(r)) => return back(refused_code(r)),
        Err(e) => {
            warn!("could not save the room: {e}");
            return back("server");
        }
    };
    let what = match standing {
        Standing::Member => "member",
        _ => "waiting",
    };
    state.room.log(what, &person, &name);
    state.hub.room_changed();
    info!("{name} signed in to the room ({what})");
    let mut r = Redirect::to("/guest").into_response();
    let session = format!(
        "{SESSION_COOKIE}={token}; Path=/; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
        SESSION_SECS
    );
    r.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&session).expect("cookie"),
    );
    r
}
