//! HTTP routes: the control page, the OBS overlay, the JSON API and the event WebSocket.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_format::{Anchors, AvatarArchive, ChromaKey, ImageKind};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{RwLock, broadcast};
use tracing::debug;

use crate::assets::asset;
use crate::config::AccessMode;
use crate::hub::{Event, Hub};
use crate::library::{Library, LibraryError, Participant, valid_fluxer_id};

/// Content type an avatar upload must carry. A custom type makes the browser ask for permission
/// (a CORS preflight) before another website could send one to this server, and we never grant it.
pub const UPLOAD_CONTENT_TYPE: &str = "application/x-fluxtuber";

/// Content type of an import: a `.fluxtuber`, a `.pngRemix`, or a zip of several picked files.
pub const IMPORT_CONTENT_TYPE: &str = "application/x-fluxtuber-import";

/// Shared state of the server.
#[derive(Debug)]
pub struct AppState {
    /// Avatars and participants.
    pub library: RwLock<Library>,
    /// Speaking state and event stream.
    pub hub: Hub,
    /// Who may use the server.
    pub access: AccessMode,
    /// Extra host name accepted besides loopback names and IP addresses.
    pub public_host: Option<String>,
    /// Redeem rules and platform connections.
    pub redeems: crate::redeems::Redeems,
    /// The Fluxer bot and the voice lease.
    pub fluxer: crate::fluxer::Fluxer,
    /// The "start at login" file, or why there is none.
    pub autostart: Result<crate::autostart::Autostart, crate::autostart::Unavailable>,
    /// Who may come in through the public door.
    pub room: crate::room::RoomStore,
    /// The public door's sign-ins under way and its rate limits.
    pub public: crate::public::Public,
    /// The streamer's microphone inside the program.
    pub local_mic: crate::local_mic::LocalMic,
    /// Face tracking.
    pub face: crate::face::Face,
    /// This FluxTuber as a guest in a friend's room.
    pub member_link: crate::member_link::MemberLink,
    /// Collabs with other FluxTubers, and this one's instance key.
    pub collab: crate::federation::Collab,
    /// Collabs by key, with no domain.
    pub p2p: crate::p2p::P2p,
}

/// Builds every route.
pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(|| asset(CONTROL_HTML, "text/html; charset=utf-8")))
        .route("/mic", get(|| asset(MIC_HTML, "text/html; charset=utf-8")))
        .route(
            "/overlay",
            get(|| asset(OVERLAY_HTML, "text/html; charset=utf-8")),
        )
        .route(
            "/editor",
            get(|| asset(EDITOR_HTML, "text/html; charset=utf-8")),
        )
        .route(
            "/room-review",
            get(|| asset(REVIEW_HTML, "text/html; charset=utf-8")),
        )
        .merge(crate::assets::routes())
        .route("/api/health", get(health))
        .route("/api/state", get(get_state))
        .route("/api/avatars", get(list_avatars).post(upload_avatar))
        .route("/api/avatars/{id}/manifest", get(avatar_manifest))
        .route("/api/avatars/{id}/image", get(avatar_image))
        .route("/api/avatars/{id}/chroma-key", put(set_chroma_key))
        .route("/api/avatars/{id}/anchors", put(set_anchors))
        .route(
            "/api/participants/{id}",
            put(put_participant).delete(delete_participant),
        )
        .route("/api/speaking", post(post_speaking))
        .route("/ws", get(websocket))
        .merge(crate::redeems_http::routes())
        .merge(crate::effects_http::routes())
        .merge(crate::moods_http::routes())
        .merge(crate::mic_http::routes())
        .merge(crate::avatars_http::routes())
        .merge(crate::backup_http::routes())
        .merge(crate::import_http::routes())
        .merge(crate::autostart_http::routes())
        .merge(crate::fluxer_http::routes())
        .merge(crate::p2p_http::routes())
        .merge(crate::room_http::routes())
        .merge(crate::local_mic_http::routes())
        .merge(crate::face_http::routes())
        .merge(crate::member_link_http::routes())
        .merge(crate::federation_http::routes())
        .merge(crate::scenes_http::routes())
        .layer(DefaultBodyLimit::max(
            fluxtuber_format::archive::MAX_ARCHIVE_BYTES,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), host_guard))
        .with_state(state)
}

const CONTROL_HTML: &str = include_str!("../assets/control.html");
const OVERLAY_HTML: &str = include_str!("../assets/overlay.html");
const MIC_HTML: &str = include_str!("../assets/mic.html");
const EDITOR_HTML: &str = include_str!("../assets/editor.html");
const REVIEW_HTML: &str = include_str!("../assets/review.html");

/// Refuses requests whose `Host` header is a domain name we were not told about.
///
/// A web page on another site can point a domain name at 127.0.0.1 ("DNS rebinding") and then
/// talk to this server as if it were the same site. IP addresses, `localhost` and the configured
/// public host are fine; any other name is refused.
async fn host_guard(State(state): State<Arc<AppState>>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    // With a public door, the public name belongs to it alone: the control page answers only
    // to this computer's names and addresses.
    let public = state
        .public_host
        .as_deref()
        .filter(|_| state.public.listening.is_none());
    if !host_allowed(host, public) {
        debug!("refused request for host {host:?}");
        return (StatusCode::MISDIRECTED_REQUEST, "unknown host name").into_response();
    }
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .map(|o| o.to_str().unwrap_or("?"));
    let changes = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS)
        || req.headers().contains_key(header::UPGRADE);
    if changes && !same_site(origin, host) {
        debug!("refused a request from another site: {origin:?}");
        return api_error(
            StatusCode::FORBIDDEN,
            "other_site",
            "only FluxTuber's own pages and programs may change things here",
        );
    }
    next.run(req).await
}

/// Whether a request that changes something, or opens a socket, comes from FluxTuber's own
/// pages or programs. A page on any other site can make the browser send a form or a `fetch`
/// here, with the streamer's own access to this computer, and the browser sends its `Origin`
/// with every such request: it must be this very address. The settings window, the server's
/// other clients and tools like curl send no `Origin` at all.
pub fn same_site(origin: Option<&str>, host: &str) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    ["http://", "https://"]
        .into_iter()
        .any(|scheme| origin.strip_prefix(scheme) == Some(host))
}

/// See [`host_guard`].
pub fn host_allowed(host: &str, public_host: Option<&str>) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        // IPv6 literal, for example [::1]:7878.
        return rest
            .split(']')
            .next()
            .is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok());
    } else {
        host.rsplit_once(':').map_or(host, |(name, _port)| name)
    };
    if name.is_empty() {
        return false;
    }
    name.eq_ignore_ascii_case("localhost")
        || name.parse::<std::net::Ipv4Addr>().is_ok()
        || public_host.is_some_and(|p| name.eq_ignore_ascii_case(p))
}

pub(crate) fn api_error(
    status: StatusCode,
    code: &str,
    message: impl std::fmt::Display,
) -> Response {
    (
        status,
        Json(json!({ "error": code, "message": message.to_string() })),
    )
        .into_response()
}

pub(crate) fn library_error(e: LibraryError) -> Response {
    match e {
        LibraryError::Format(e) => {
            api_error(StatusCode::UNPROCESSABLE_ENTITY, "bad_avatar_file", e)
        }
        LibraryError::Invalid(m) => api_error(StatusCode::BAD_REQUEST, "invalid", m),
        other => api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", other),
    }
}

async fn health(State(state): State<Arc<AppState>>) -> Response {
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION"), "access": state.access }))
        .into_response()
}

async fn get_state(State(state): State<Arc<AppState>>) -> Response {
    let lib = state.library.read().await;
    let mut participants: Vec<Value> = lib
        .roster()
        .iter()
        .filter_map(|p| serde_json::to_value(p).ok())
        .collect();
    // People from linked rooms, once their avatars are here: read-only, with where they came.
    let links: std::collections::HashMap<String, fluxtuber_room::collab::Linked> = state
        .room
        .read(|r| r.links.iter().map(|l| (l.key.clone(), l.clone())).collect());
    for (key, r) in state.collab.remote_people() {
        let Some(theirs) = r.avatar else { continue };
        let link = links.get(&key);
        // The host's own avatar for them, while it is still in the library.
        let own = link
            .and_then(|l| l.own_avatars.get(&r.person))
            .filter(|id| lib.avatar(id).is_some());
        participants.push(json!({
            "fluxer_user_id": r.id,
            "display_name": r.name,
            "avatar": own.cloned().unwrap_or(theirs),
            "own_avatar": own,
            "visible": !link.is_some_and(|l| l.hidden.contains(&r.person)),
            "via": link.map(|l| l.name.clone()).unwrap_or_default(),
            "link": key,
            "person": r.person,
        }));
    }
    Json(json!({
        "participants": participants,
        "speaking": state.hub.speaking_now(),
        "presence": state.hub.presence(),
        "moods": state.hub.moods_now(),
        "mic_pages": state.hub.mic_pages(),
        "overlays": state.hub.overlays(),
        "layouts": lib.scenes(),
    }))
    .into_response()
}

async fn list_avatars(State(state): State<Arc<AppState>>) -> Response {
    Json(state.library.read().await.avatars()).into_response()
}

async fn upload_avatar(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if content_type(&headers) != UPLOAD_CONTENT_TYPE {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "wrong_content_type",
            UPLOAD_CONTENT_TYPE,
        );
    }
    // Reading and trimming pictures is plain CPU work; keep it off the async threads.
    let read = tokio::task::spawn_blocking(move || {
        let mut archive = AvatarArchive::read(&body)?;
        let trimmed = fluxtuber_import::trim_rig(&mut archive);
        Ok::<_, fluxtuber_format::FormatError>((archive, trimmed))
    })
    .await;
    let (archive, trimmed) = match read {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => return library_error(e.into()),
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    };
    let result = state.library.write().await.add_archive(archive);
    match result {
        Ok(id) => {
            state.hub.roster_changed();
            let reply = json!({ "id": id, "trimmed": trimmed.pictures });
            (StatusCode::CREATED, Json(reply)).into_response()
        }
        Err(e) => library_error(e),
    }
}

/// `PUT /api/avatars/{id}/chroma-key` with the settings as JSON, or `null` to switch it off.
async fn set_chroma_key(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(key): Json<Option<ChromaKey>>,
) -> Response {
    let result = state.library.write().await.set_chroma_key(&id, key);
    match result {
        Ok(()) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => library_error(e),
    }
}

async fn set_anchors(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(anchors): Json<Option<Anchors>>,
) -> Response {
    let result = state.library.write().await.set_anchors(&id, anchors);
    match result {
        Ok(()) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => library_error(e),
    }
}

pub(crate) fn content_type(headers: &HeaderMap) -> &str {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

/// `GET /api/avatars/{id}/manifest`, with the avatar's version in `x-avatar-version`: it
/// changes whenever the manifest or any picture does. Pages put it into picture addresses,
/// because a browser page keeps a picture it has shown by its address and would go on drawing
/// the old one after the avatar was changed, for example shrunk.
async fn avatar_manifest(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let Some(a) = state.library.read().await.avatar(&id) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_avatar", id);
    };
    let version = avatar_version(&a);
    ([("x-avatar-version", version)], Json(&a.manifest)).into_response()
}

/// A short fingerprint of everything in an avatar.
fn avatar_version(a: &AvatarArchive) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(&a.manifest)
        .unwrap_or_default()
        .hash(&mut hasher);
    a.images.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

#[derive(Deserialize)]
struct ImageQuery {
    path: String,
}

async fn avatar_image(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(q): Query<ImageQuery>,
    headers: HeaderMap,
) -> Response {
    let Some(avatar) = state.library.read().await.avatar(&id) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_avatar", id);
    };
    let Some(bytes) = avatar.images.get(&q.path) else {
        return api_error(StatusCode::NOT_FOUND, "no_such_image", q.path);
    };
    let mime = ImageKind::sniff(bytes).map_or("application/octet-stream", ImageKind::mime);
    picture(&headers, mime, bytes.clone())
}

/// A picture for a page. A changed avatar or effect keeps its pictures' paths, so a browser
/// must ask each time whether its copy is still the same; the answer is a short "not
/// modified" while it is. Pictures are checked on upload, so `nosniff` only adds safety for old
/// browsers.
pub(crate) fn picture(request: &HeaderMap, mime: &'static str, bytes: Vec<u8>) -> Response {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let tag = format!("\"{:016x}\"", hasher.finish());
    let same = request
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    let common = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        (header::CACHE_CONTROL, "no-cache".to_owned()),
        (header::ETAG, tag),
    ];
    if same {
        return (StatusCode::NOT_MODIFIED, common).into_response();
    }
    (common, [(header::CONTENT_TYPE, mime)], bytes).into_response()
}

#[derive(Deserialize)]
struct ParticipantBody {
    display_name: String,
    avatar: String,
    #[serde(default = "default_true")]
    visible: bool,
    /// Avatars to switch between; left out, the list stays as it is.
    #[serde(default)]
    wardrobe: Option<Vec<String>>,
    /// Where their talking comes from; left out, it stays as it is.
    #[serde(default)]
    voice: Option<crate::hub::VoiceFrom>,
    /// How long their own microphone waits, in milliseconds; left out, it stays as it is.
    #[serde(default)]
    voice_delay_ms: Option<u16>,
}

fn default_true() -> bool {
    true
}

/// The stored form of an ID that came in from a page or a tool, so `42@fluxer.app` and `42`
/// are one person while fluxer.app is home. Anything that is not an ID comes back unchanged
/// and fails the usual check later.
/// The answer for a Fluxer ID that is neither `123` nor `123@host`; the pages translate the code.
pub(crate) fn bad_fluxer_id() -> Response {
    api_error(StatusCode::BAD_REQUEST, "bad_fluxer_id", "not a Fluxer ID")
}

pub(crate) fn stored_id(state: &AppState, id: String) -> String {
    state.fluxer.stored_id(&id).unwrap_or(id)
}

async fn put_participant(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<ParticipantBody>,
) -> Response {
    let id = stored_id(&state, id);
    if !valid_fluxer_id(&id) {
        return bad_fluxer_id();
    }
    let mut library = state.library.write().await;
    let before = library
        .roster()
        .iter()
        .find(|p| p.fluxer_user_id == id)
        .cloned();
    let wardrobe = body.wardrobe.unwrap_or_else(|| {
        before
            .as_ref()
            .map(|p| p.wardrobe.clone())
            .unwrap_or_default()
    });
    let voice = body
        .voice
        .unwrap_or_else(|| before.as_ref().map(|p| p.voice).unwrap_or_default());
    let voice_delay_ms = body
        .voice_delay_ms
        .unwrap_or_else(|| before.as_ref().map(|p| p.voice_delay_ms).unwrap_or(0));
    let p = Participant {
        fluxer_user_id: id,
        display_name: body.display_name,
        avatar: body.avatar,
        visible: body.visible,
        wardrobe,
        voice,
        voice_delay_ms,
    };
    let result = library.upsert_participant(p);
    state.hub.set_voice_rules(library.voice_rules());
    state.hub.set_voice_delays(library.voice_delays());
    drop(library);
    match result {
        Ok(()) => {
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => library_error(e),
    }
}

async fn delete_participant(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Response {
    let id = stored_id(&state, id);
    let result = {
        let mut library = state.library.write().await;
        let result = library.remove_participant(&id);
        state.hub.set_voice_rules(library.voice_rules());
        state.hub.set_voice_delays(library.voice_delays());
        result
    };
    match result {
        Ok(true) => {
            state.hub.set_speaking(&id, false);
            state.hub.roster_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "no_such_participant", id),
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct SpeakingBody {
    fluxer_user_id: String,
    speaking: bool,
    /// The vowel the person makes, for local tools that hear it; only while speaking.
    #[serde(default)]
    vowel: Option<fluxtuber_format::Vowel>,
}

/// Sets someone's speaking state by hand. The control page's test buttons use it, and so can
/// any local tool. Fluxer voice will feed the same hub.
async fn post_speaking(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SpeakingBody>,
) -> Response {
    let id = stored_id(&state, body.fluxer_user_id);
    if !valid_fluxer_id(&id) {
        return bad_fluxer_id();
    }
    state.hub.set_speaking(&id, body.speaking);
    state.hub.set_vowel(&id, body.vowel);
    StatusCode::NO_CONTENT.into_response()
}

/// Query of `/ws`: an overlay says it is one, so the window can count them.
#[derive(Debug, Default, Deserialize)]
struct EventsQuery {
    #[serde(default)]
    overlay: bool,
}

async fn websocket(
    State(state): State<Arc<AppState>>,
    Query(q): Query<EventsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| async move {
        if q.overlay {
            state.hub.overlay(true);
        }
        stream_events(socket, state.clone()).await;
        if q.overlay {
            state.hub.overlay(false);
        }
    })
}

/// Sends a snapshot, then every change. A browser that falls behind gets a fresh snapshot
/// instead of a gap in the story.
async fn stream_events(mut socket: WebSocket, state: Arc<AppState>) {
    let mut rx = state.hub.subscribe();
    if send_snapshot(&mut socket, &state).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            event = rx.recv() => {
                let sent = match event {
                    Ok(event) => send_json(&mut socket, &event).await,
                    Err(broadcast::error::RecvError::Lagged(_)) => send_snapshot(&mut socket, &state).await,
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                if sent.is_err() {
                    return;
                }
            }
            incoming = socket.recv() => match incoming {
                // The overlay never needs to send anything; we only watch for the close.
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

async fn send_snapshot(socket: &mut WebSocket, state: &AppState) -> Result<(), axum::Error> {
    let snapshot = json!({
        "t": "snapshot",
        "speaking": state.hub.speaking_now(),
        "presence": state.hub.presence(),
        "moods": state.hub.moods_now(),
    });
    send_json(socket, &snapshot).await?;
    send_json(socket, &Event::Roster).await
}

async fn send_json(
    socket: &mut WebSocket,
    value: &impl serde::Serialize,
) -> Result<(), axum::Error> {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "{}".into());
    socket.send(Message::Text(text.into())).await
}

#[cfg(test)]
mod tests {
    use super::{host_allowed, same_site};

    #[test]
    fn only_this_very_address_may_change_things_from_a_browser() {
        let host = "127.0.0.1:7878";
        assert!(same_site(None, host), "programs send no Origin");
        assert!(same_site(Some("http://127.0.0.1:7878"), host));
        assert!(same_site(
            Some("https://tuber.example.org"),
            "tuber.example.org"
        ));
        for bad in [
            "https://evil.example",
            "http://127.0.0.1:7879",
            "http://localhost:7878",
            "http://127.0.0.1:7878.evil.example",
            "null",
            "?",
            "",
        ] {
            assert!(!same_site(Some(bad), host), "{bad}");
        }
    }

    #[test]
    fn host_guard_accepts_local_and_ip_and_configured_name() {
        for ok in [
            "localhost:7878",
            "127.0.0.1:7878",
            "[::1]:7878",
            "192.168.1.10:7878",
            "LOCALHOST",
        ] {
            assert!(host_allowed(ok, None), "{ok}");
        }
        assert!(host_allowed("tuber.example.org", Some("tuber.example.org")));
        for bad in [
            "evil.example",
            "evil.example:7878",
            "",
            "localhost.evil.example:1",
        ] {
            assert!(!host_allowed(bad, None), "{bad}");
        }
    }
}
