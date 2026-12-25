//! The public door (docs/instance-voice/DESIGN.md §4): the only routes a stranger on the
//! internet can reach when the host opens FluxTuber to friends. It listens on its own address
//! (`--public-listen`), behind the host's Caddy, and serves the guest pages, sign-in with
//! Fluxer and nothing else: the control page, the overlay and every `/api/…` route stay on the
//! private address.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post, put};
use axum::{Form, Json};
use fluxtuber_fluxer::oauth::{Client, UserInfo};
use fluxtuber_room::{Profile, Refused, Standing, b64, sha256};

/// How long a guest's sign-in lasts, as the cookie says it.
const SESSION_SECS: u64 = fluxtuber_room::room::SESSION_SECS;
use serde::Deserialize;
use serde_json::json;
use tracing::{info, warn};

use crate::http::{AppState, api_error};
use crate::public::{Pending, SIGN_IN_SECS, cookie};
use crate::room::now;
use crate::store::random_token;

/// The cookie that ties Fluxer's answer to the browser that asked.
const PRE_COOKIE: &str = "__Host-ft_pre";
/// The guest's sign-in.
pub const SESSION_COOKIE: &str = "__Host-ft_session";
/// Knocks per address and minute.
const JOIN_PER_MINUTE: u32 = 30;
const SIGN_IN_PER_MINUTE: u32 = 10;

const GUEST_HTML: &str = include_str!("../assets/guest.html");

/// Every route of the public door, for the test that keeps the list short.
pub const ROUTES: &[&str] = &[
    "/api/health",
    "/join/{token}",
    "/guest",
    "/guest/api/invite/{token}",
    "/guest/api/me",
    "/guest/api/share",
    "/guest/sign-out",
    "/guest/leave",
    "/guest/avatar",
    "/guest/ws",
    "/.well-known/fluxtuber",
    "/fed/ws",
    "/guest/pair",
    "/guest/pair/collect",
    "/guest/api/pair/{id}",
    "/guest/pair/{id}/approve",
    "/guest/pair/{id}/deny",
    "/auth/fluxer/start",
    "/auth/fluxer/callback",
    "/assets/style.css",
    "/assets/i18n.js",
    "/assets/guest.js",
    "/assets/guest-mic.js",
    "/assets/guest-pair.js",
    "/assets/mic-worklet.js",
];

/// The public door's router.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/join/{token}", get(page))
        .route("/guest", get(page))
        .route("/guest/api/invite/{token}", get(invite))
        .route("/guest/api/me", get(me))
        .route("/guest/api/share", post(share))
        .route("/guest/sign-out", post(sign_out))
        .route("/guest/leave", post(leave))
        .route(
            "/guest/avatar",
            put(upload).layer(axum::extract::DefaultBodyLimit::max(
                crate::guest_avatars::MAX_GUEST_AVATAR_BYTES,
            )),
        )
        .route("/guest/ws", get(crate::guest_mic::socket))
        .route("/auth/fluxer/start", post(start))
        .route("/auth/fluxer/callback", get(callback))
        .route(
            "/assets/style.css",
            get(|| crate::assets::asset_named("style.css")),
        )
        .route(
            "/assets/i18n.js",
            get(|| crate::assets::asset_named("i18n.js")),
        )
        .route(
            "/assets/guest.js",
            get(|| crate::assets::asset_named("guest.js")),
        )
        .route(
            "/assets/guest-mic.js",
            get(|| crate::assets::asset_named("guest-mic.js")),
        )
        .route(
            "/assets/guest-pair.js",
            get(|| crate::assets::asset_named("guest-pair.js")),
        )
        .route(
            "/assets/mic-worklet.js",
            get(|| crate::assets::asset_named("mic-worklet.js")),
        )
        .merge(crate::pairing::routes())
        .route(
            "/.well-known/fluxtuber",
            get(crate::federation_http::well_known),
        )
        .route("/fed/ws", get(crate::federation::socket))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Accepts only the public host name, refuses a cross-site form, and sets the headers every
/// public answer carries: no referrer (an invite link must not leak to Fluxer), no framing,
/// no caching.
async fn guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(n, _)| n);
    let Some(public) = state.public_host.as_deref() else {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    };
    if !name.eq_ignore_ascii_case(public) {
        return (StatusCode::MISDIRECTED_REQUEST, "unknown host name").into_response();
    }
    if req.method() == axum::http::Method::POST
        && let Some(origin) = req.headers().get(header::ORIGIN)
        && origin.to_str().ok() != Some(&format!("https://{public}"))
    {
        return (StatusCode::FORBIDDEN, "cross-site form").into_response();
    }
    let page = req.uri().path().starts_with("/join/") || req.uri().path() == "/guest";
    let mut response = next.run(req).await;
    // A form may lead only here and to the Fluxer instance the sign-in goes to. The page with
    // the form must name it, so a page asks the instance where its API is, once.
    let fluxer = match state.fluxer.oauth() {
        Some((instance, _, _)) if page => fluxer_api(&state, &instance).await,
        Some((instance, _, _)) => state.public.cached_api(&instance),
        None => None,
    }
    .and_then(|api| origin_of(&api));
    let policy = format!(
        "default-src 'self'; img-src 'self' https:; frame-ancestors 'none'; form-action 'self'{}",
        fluxer.map(|o| format!(" {o}")).unwrap_or_default()
    );
    let h = response.headers_mut();
    for (name, value) in [
        ("referrer-policy", "no-referrer"),
        ("x-frame-options", "DENY"),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "no-store"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        h.insert("content-security-policy", policy);
    }
    response
}

/// `https://api.example:8443` from an address with a path, for a content security policy.
/// `None` for anything that is not a plain http(s) address.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    let safe = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'));
    safe.then(|| format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_origin_is_the_scheme_and_host() {
        assert_eq!(
            super::origin_of("https://api.fluxer.app/v1").as_deref(),
            Some("https://api.fluxer.app")
        );
        assert_eq!(
            super::origin_of("http://127.0.0.1:8080").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(super::origin_of("javascript:alert(1)"), None);
        assert_eq!(super::origin_of("https://a b/"), None);
        assert_eq!(super::origin_of("https://x;script-src *"), None);
    }
}

async fn page() -> Response {
    crate::assets::html(GUEST_HTML)
}

/// The address that connected; `0.0.0.0` when the server was started without addresses (tests).
pub(crate) struct Peer(pub(crate) SocketAddr);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Peer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        Ok(Peer(
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map_or(SocketAddr::from(([0, 0, 0, 0], 0)), |c| c.0),
        ))
    }
}

fn too_many() -> Response {
    api_error(StatusCode::TOO_MANY_REQUESTS, "slow_down", "too many tries")
}

fn refused_code(r: Refused) -> &'static str {
    match r {
        Refused::Unknown => "unknown_invite",
        Refused::Expired => "expired_invite",
        Refused::UsedUp => "used_up",
        Refused::Banned => "banned",
        Refused::TooManyWaiting => "too_many_waiting",
        Refused::Full => "full",
    }
}

/// `GET /guest/api/invite/{token}`: whether the invite still works, and its label.
async fn invite(
    State(state): State<Arc<AppState>>,
    Peer(peer): Peer,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    let ip = state.public.visitor(peer, &headers);
    if !state.public.allow("join", ip, JOIN_PER_MINUTE, now()) {
        return too_many();
    }
    let ready = state.fluxer.oauth().is_some();
    state
        .room
        .read(|room| match room.check_invite(&token, now()) {
            Ok(i) => Json(json!({"ok": true, "label": i.label, "ready": ready})).into_response(),
            Err(r) => Json(json!({"ok": false, "reason": refused_code(r)})).into_response(),
        })
}

/// The signed-in guest, from the session cookie.
pub(crate) fn guest(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let token = cookie(headers, SESSION_COOKIE)?;
    state
        .room
        .change_if(|room| room.use_session(&token, now()))
        .ok()
        .flatten()
}

/// `GET /guest/api/me`: where the signed-in guest stands.
async fn me(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(person) = guest(&state, &headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "signed_out", "not signed in");
    };
    state.room.read(|room| {
        let name = room.profile(&person).map(|p| p.name().to_owned());
        let avatar = room
            .avatar(&person)
            .map(|a| json!({"review": a.review, "name": a.name}));
        let mut me = json!({
            "standing": room.standing(&person),
            "name": name,
            "avatar": avatar,
            "mics": room.settings.guest_mics,
        });
        // Only a member has a say about linked rooms.
        if let Some(m) = room.members.iter().find(|m| m.profile.person == person) {
            me["share_linked"] = json!(m.share_linked);
        }
        Json(me).into_response()
    })
}

#[derive(Deserialize)]
struct ShareBody {
    on: bool,
}

/// `POST /guest/api/share {"on": …}`: whether the member may be shown in rooms linked with
/// this one.
async fn share(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ShareBody>,
) -> Response {
    let Some(person) = guest(&state, &headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "signed_out", "not signed in");
    };
    match state
        .room
        .change(|room| room.share_member(&person, body.on))
    {
        Ok(true) => {
            state.hub.room_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => api_error(StatusCode::FORBIDDEN, "not_a_member", "not in the room yet"),
        Err(e) => crate::http::library_error(e),
    }
}

fn clear(name: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{name}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
    ))
    .expect("cookie")
}

/// `POST /guest/sign-out`.
async fn sign_out(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie(&headers, SESSION_COOKIE) {
        let _ = state.room.change(|room| room.end_session(&token));
    }
    let mut r = Redirect::to("/guest").into_response();
    r.headers_mut()
        .insert(header::SET_COOKIE, clear(SESSION_COOKIE));
    r
}

/// `POST /guest/leave`: the guest leaves the room, or takes back their request.
async fn leave(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(person) = guest(&state, &headers) {
        let name = state
            .room
            .read(|room| room.profile(&person).map(|p| p.name().to_owned()))
            .unwrap_or_default();
        let _ = state.room.change(|room| room.leave(&person));
        crate::guest_avatars::forget(&state, &person).await;
        state.room.log("left", &person, &name);
        state.hub.room_changed();
    }
    let mut r = Redirect::to("/guest").into_response();
    r.headers_mut()
        .insert(header::SET_COOKIE, clear(SESSION_COOKIE));
    r
}

/// Sends a member's avatar file, at most a few a minute.
const AVATARS_PER_MINUTE: u32 = 6;

/// `PUT /guest/avatar` with a `.fluxtuber` file: the member's own avatar.
async fn upload(
    State(state): State<Arc<AppState>>,
    Peer(peer): Peer,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    if !state.public.allow(
        "avatar",
        state.public.visitor(peer, &headers),
        AVATARS_PER_MINUTE,
        now(),
    ) {
        return too_many();
    }
    let Some(person) = guest(&state, &headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "signed_out", "not signed in");
    };
    if state.room.read(|room| room.standing(&person)) != Standing::Member {
        return api_error(StatusCode::FORBIDDEN, "not_a_member", "not in the room yet");
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if content_type != crate::http::UPLOAD_CONTENT_TYPE {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "wrong_content_type",
            crate::http::UPLOAD_CONTENT_TYPE,
        );
    }
    let (bytes, name) = match crate::guest_avatars::check(body.to_vec()).await {
        Ok(checked) => checked,
        Err(_) => {
            return api_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "bad_avatar_file",
                "not a FluxTuber avatar",
            );
        }
    };
    match crate::guest_avatars::receive(&state, &person, bytes, &name).await {
        Ok(review) => Json(json!({"review": review})).into_response(),
        Err(e) => {
            warn!("could not keep a guest's avatar: {e}");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server",
                "could not keep it",
            )
        }
    }
}

#[derive(Deserialize)]
struct StartForm {
    invite: String,
}

/// The Fluxer API of the home instance, from the cache or by asking the instance.
async fn fluxer_api(state: &AppState, instance: &str) -> Option<String> {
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
async fn start(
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
struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// `GET /auth/fluxer/callback`: Fluxer's answer. The state must match this browser's cookie
/// and a sign-in under way, once; then the code tells who signed in.
async fn callback(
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
