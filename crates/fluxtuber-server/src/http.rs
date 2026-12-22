//! HTTP routes: the control page, the OBS overlay, the JSON API and the event WebSocket.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_format::{Anchors, AvatarArchive, ChromaKey, ImageKind};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{RwLock, broadcast};
use tracing::debug;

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
        .route("/assets/overlay.js", get(|| asset(OVERLAY_JS, JS)))
        .route("/assets/control.js", get(|| asset(CONTROL_JS, JS)))
        .route("/assets/i18n.js", get(|| asset(I18N_JS, JS)))
        .route("/assets/zip.js", get(|| asset(ZIP_JS, JS)))
        .route("/assets/chroma.js", get(|| asset(CHROMA_JS, JS)))
        .route("/assets/effects.js", get(|| asset(EFFECTS_JS, JS)))
        .route("/assets/costumes.js", get(|| asset(COSTUMES_JS, JS)))
        .route("/assets/expressions.js", get(|| asset(EXPRESSIONS_JS, JS)))
        .route("/assets/animation.js", get(|| asset(ANIMATION_JS, JS)))
        .route("/assets/mic.js", get(|| asset(MIC_JS, JS)))
        .route("/assets/bounce.js", get(|| asset(BOUNCE_JS, JS)))
        .route("/assets/mic-worklet.js", get(|| asset(MIC_WORKLET_JS, JS)))
        .route(
            "/assets/effects-core.js",
            get(|| asset(EFFECTS_CORE_JS, JS)),
        )
        .route("/assets/redeems.js", get(|| asset(REDEEMS_JS, JS)))
        .route("/assets/editor.js", get(|| asset(EDITOR_JS, JS)))
        .route("/assets/voice.js", get(|| asset(VOICE_JS, JS)))
        .route(
            "/assets/vendor/livekit-client.umd.js",
            get(|| asset(LIVEKIT_JS, JS)),
        )
        .route("/assets/editor-core.js", get(|| asset(EDITOR_CORE_JS, JS)))
        .route(
            "/assets/editor-texts.js",
            get(|| asset(EDITOR_TEXTS_JS, JS)),
        )
        .route(
            "/assets/chroma-panel.js",
            get(|| asset(CHROMA_PANEL_JS, JS)),
        )
        .route(
            "/assets/style.css",
            get(|| asset(STYLE_CSS, "text/css; charset=utf-8")),
        )
        .route("/api/health", get(health))
        .route("/api/state", get(get_state))
        .route("/api/avatars", get(list_avatars).post(upload_avatar))
        .route("/api/import", post(import_avatar))
        .route("/api/drawing-template", get(drawing_template))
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
        .merge(crate::autostart_http::routes())
        .merge(crate::fluxer_http::routes())
        .layer(DefaultBodyLimit::max(
            fluxtuber_format::archive::MAX_ARCHIVE_BYTES,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), host_guard))
        .with_state(state)
}

const JS: &str = "text/javascript; charset=utf-8";
const CONTROL_HTML: &str = include_str!("../assets/control.html");
const OVERLAY_HTML: &str = include_str!("../assets/overlay.html");
const OVERLAY_JS: &str = include_str!("../assets/overlay.js");
const CONTROL_JS: &str = include_str!("../assets/control.js");
const I18N_JS: &str = include_str!("../assets/i18n.js");
const ZIP_JS: &str = include_str!("../assets/zip.js");
const CHROMA_JS: &str = include_str!("../assets/chroma.js");
const CHROMA_PANEL_JS: &str = include_str!("../assets/chroma-panel.js");
const EFFECTS_JS: &str = include_str!("../assets/effects.js");
const COSTUMES_JS: &str = include_str!("../assets/costumes.js");
const EXPRESSIONS_JS: &str = include_str!("../assets/expressions.js");
const ANIMATION_JS: &str = include_str!("../assets/animation.js");
const MIC_JS: &str = include_str!("../assets/mic.js");
const BOUNCE_JS: &str = include_str!("../assets/bounce.js");
const MIC_WORKLET_JS: &str = include_str!("../assets/mic-worklet.js");
const MIC_HTML: &str = include_str!("../assets/mic.html");
const EFFECTS_CORE_JS: &str = include_str!("../assets/effects-core.js");
const REDEEMS_JS: &str = include_str!("../assets/redeems.js");
const EDITOR_HTML: &str = include_str!("../assets/editor.html");
const EDITOR_JS: &str = include_str!("../assets/editor.js");
const EDITOR_CORE_JS: &str = include_str!("../assets/editor-core.js");
const EDITOR_TEXTS_JS: &str = include_str!("../assets/editor-texts.js");
const VOICE_JS: &str = include_str!("../assets/voice.js");
/// The official LiveKit browser client, unchanged (see `assets/vendor/README.md`).
const LIVEKIT_JS: &str = include_str!("../assets/vendor/livekit-client.umd.js");
const STYLE_CSS: &str = include_str!("../assets/style.css");

async fn asset(body: &'static str, content_type: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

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
    if host_allowed(host, state.public_host.as_deref()) {
        next.run(req).await
    } else {
        debug!("refused request for host {host:?}");
        (StatusCode::MISDIRECTED_REQUEST, "unknown host name").into_response()
    }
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
    Json(json!({
        "participants": lib.roster(),
        "speaking": state.hub.speaking_now(),
        "presence": state.hub.presence(),
        "moods": state.hub.moods_now(),
        "mic_pages": state.hub.mic_pages(),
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

/// Query of `POST /api/import`.
#[derive(Debug, Deserialize)]
struct ImportQuery {
    /// Avatar name when the file carries none; usually the picked file's name.
    #[serde(default)]
    name: String,
}

async fn import_avatar(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if content_type(&headers) != IMPORT_CONTENT_TYPE {
        return api_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "wrong_content_type",
            IMPORT_CONTENT_TYPE,
        );
    }
    // Unpacking and converting is plain CPU work; keep it off the async threads.
    let converted = tokio::task::spawn_blocking(move || {
        fluxtuber_import::import_any(&body, &query.name).map(|(source, mut imported)| {
            fluxtuber_import::trim_rig(&mut imported.archive);
            (source, imported)
        })
    })
    .await;
    let (source, imported) = match converted {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => return import_error(e),
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    };
    let parts = fluxtuber_import::found_parts(&imported.archive);
    let added = state.library.write().await.add_archive(imported.archive);
    match added {
        Ok(id) => {
            state.hub.roster_changed();
            let reply = json!({
                "id": id,
                "source": source,
                "warnings": imported.warnings,
                "parts": parts,
            });
            (StatusCode::CREATED, Json(reply)).into_response()
        }
        Err(e) => library_error(e),
    }
}

#[derive(Deserialize)]
struct TemplateQuery {
    /// "uk" for Ukrainian layer names; anything else gives English ones.
    #[serde(default)]
    lang: String,
    /// Canvas side in pixels, one of `fluxtuber_import::ora::TEMPLATE_SIDES`; others give 1080.
    #[serde(default)]
    side: u32,
}

/// An empty layered drawing to start from, with one named layer per part (`.ora`).
async fn drawing_template(Query(q): Query<TemplateQuery>) -> Response {
    // Making the empty layers of an 8K canvas takes a moment, so it runs off the async threads.
    let made =
        tokio::task::spawn_blocking(move || fluxtuber_import::ora::template(&q.lang, q.side)).await;
    let Ok(made) = made else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", "template");
    };
    match made {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "image/openraster"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"fluxtuber-template.ora\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "server", e),
    }
}

fn import_error(e: fluxtuber_import::ImportError) -> Response {
    let reply = json!({
        "error": e.code(),
        "message": e.to_string(),
        "picture": e.missing_picture(),
    });
    (StatusCode::UNPROCESSABLE_ENTITY, Json(reply)).into_response()
}

pub(crate) fn content_type(headers: &HeaderMap) -> &str {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
}

async fn avatar_manifest(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    match state.library.read().await.avatar(&id) {
        Some(a) => Json(&a.manifest).into_response(),
        None => api_error(StatusCode::NOT_FOUND, "no_such_avatar", id),
    }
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
    let p = Participant {
        fluxer_user_id: id,
        display_name: body.display_name,
        avatar: body.avatar,
        visible: body.visible,
    };
    let result = state.library.write().await.upsert_participant(p);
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
    let result = state.library.write().await.remove_participant(&id);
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
    StatusCode::NO_CONTENT.into_response()
}

async fn websocket(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| stream_events(socket, state))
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
    use super::host_allowed;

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
