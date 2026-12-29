//! Real-path test of the Fluxer side of the server: the settings API, the voice key, and the
//! voice socket of the listening overlay, against a small pretend Fluxer instance.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message as AxMessage, WebSocket, WebSocketUpgrade};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::fluxer::Fluxer;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{RwLock, mpsc};
use tokio_tungstenite::tungstenite::Message;

const WAIT: Duration = Duration::from_secs(5);
const BOT: &str = "900";
const STREAMER: &str = "100";

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn start_server(dir: &std::path::Path) -> String {
    let state = Arc::new(AppState {
        library: RwLock::new(Library::open(dir).expect("library")),
        hub: Hub::new(),
        access: AccessMode::Private,
        public_host: None,
        redeems: Redeems::open(dir, Endpoints::default()).expect("redeems"),
        fluxer: Fluxer::open(dir).expect("fluxer"),
        autostart: Err(Unavailable::Container),
        room: fluxtuber_server::room::RoomStore::open(dir).expect("room"),
        public: Default::default(),
        local_mic: Default::default(),
        face: Default::default(),
        member_link: Default::default(),
        collab: Default::default(),
        p2p: Default::default(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    fluxtuber_server::presence::start(&state);
    tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("serve") });
    format!("127.0.0.1:{}", addr.port())
}

/// A pretend Fluxer instance that hands the test a way to push frames to the bot and keeps
/// every frame the bot sent.
#[derive(Clone, Default)]
struct Fake {
    port: u16,
    received: Arc<Mutex<Vec<Value>>>,
    push: Arc<Mutex<Option<mpsc::UnboundedSender<Value>>>>,
}

async fn discovery(State(fake): State<Fake>) -> Response {
    axum::Json(json!({
        "endpoints": { "gateway": format!("ws://127.0.0.1:{}/gateway", fake.port), "webapp": "https://chat.example/",
                       "media": "https://media.example", "api": format!("http://127.0.0.1:{}", fake.port) }
    }))
    .into_response()
}

async fn gateway(State(fake): State<Fake>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| session(socket, fake))
}

async fn session(mut socket: WebSocket, fake: Fake) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    *fake.push.lock().expect("lock") = Some(tx);
    let hello = json!({"op": 10, "d": {"heartbeat_interval": 1000}});
    if socket
        .send(AxMessage::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some(out) = out else { return };
                if socket.send(AxMessage::Text(out.to_string().into())).await.is_err() {
                    return;
                }
            }
            incoming = socket.recv() => {
                let Some(Ok(AxMessage::Text(text))) = incoming else { return };
                let frame: Value = serde_json::from_str(&text).expect("bot sends JSON");
                if frame["op"] == 1 {
                    let ack = json!({"op": 11});
                    let _ = socket.send(AxMessage::Text(ack.to_string().into())).await;
                }
                fake.received.lock().expect("lock").push(frame);
            }
        }
    }
}

/// Community 1's member list, for the bot's own token only.
async fn members(
    axum::extract::Path(id): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bot bot.token") {
        return axum::http::StatusCode::UNAUTHORIZED.into_response();
    }
    if id != "1" {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    axum::Json(json!([
        {"user": {"id": STREAMER, "username": "streamer", "global_name": "Стрімер"}, "nick": null},
        {"user": {"id": "200", "username": "friend"}, "nick": "Подруга"},
        {"user": {"id": BOT, "username": "bot", "bot": true}},
    ]))
    .into_response()
}

async fn start_fake() -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let fake = Fake {
        port: listener.local_addr().expect("addr").port(),
        ..Fake::default()
    };
    let app = Router::new()
        .route("/.well-known/fluxer", get(discovery))
        .route("/gateway", get(gateway))
        .route("/v1/guilds/{id}/members", get(members))
        .with_state(fake.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    fake
}

fn push(fake: &Fake, frame: Value) {
    let sender = fake
        .push
        .lock()
        .expect("lock")
        .clone()
        .expect("bot connected");
    sender.send(frame).expect("socket open");
}

fn dispatch(name: &str, seq: u64, d: Value) -> Value {
    json!({"op": 0, "t": name, "s": seq, "d": d})
}

fn voice_state(user: &str, conn: &str, channel: &str) -> Value {
    json!({
        "guild_id": "1", "channel_id": channel, "user_id": user, "connection_id": conn,
        "session_id": if user == BOT { "sess" } else { "other" }, "version": 1,
        "mute": false, "deaf": false, "self_mute": false, "self_deaf": false
    })
}

async fn wait_until<F: Fn() -> bool>(what: &str, check: F) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never saw {what}");
}

async fn next_json(ws: &mut Ws) -> Value {
    let msg = tokio::time::timeout(WAIT, ws.next())
        .await
        .expect("message in time")
        .expect("stream open")
        .expect("valid frame");
    serde_json::from_str(msg.to_text().expect("text frame")).expect("json")
}

/// The next speaking event on the overlay stream, skipping snapshots and roster reloads.
async fn next_of(ws: &mut Ws, kind: &str) -> Value {
    loop {
        let event = next_json(ws).await;
        if event["t"] == kind {
            return event;
        }
    }
}

async fn next_speaking(ws: &mut Ws) -> Value {
    loop {
        let event = next_json(ws).await;
        if event["t"] == "speaking" {
            return event;
        }
    }
}

async fn send_json(ws: &mut Ws, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .expect("send");
}

/// Points the server at the fake instance, sets the streamer to follow and the token, and
/// returns the overlay's voice key.
async fn set_up_bot(http: &reqwest::Client, host: &str, fake: &Fake) -> String {
    let (_, view) = put(
        http,
        format!("http://{host}/api/fluxer/address"),
        json!({"instance": format!("http://127.0.0.1:{}", fake.port)}),
    )
    .await;
    put(
        http,
        format!("http://{host}/api/fluxer/follow"),
        json!({"fluxer_user_id": STREAMER}),
    )
    .await;
    put(
        http,
        format!("http://{host}/api/fluxer/token"),
        json!({"token": "bot.token"}),
    )
    .await;
    view["voice_key"].as_str().expect("key").to_owned()
}

/// Waits for the bot to connect to the fake and signs it in.
async fn bot_ready(fake: &Fake) {
    wait_until("the bot connect", || {
        fake.push.lock().expect("lock").is_some()
    })
    .await;
    push(
        fake,
        dispatch(
            "READY",
            1,
            json!({"session_id": "sess", "user": {"id": BOT, "username": "bot"}, "guilds": [{"id": "1", "unavailable": true}]}),
        ),
    );
}

async fn put(http: &reqwest::Client, url: String, body: Value) -> (u16, Value) {
    let r = http.put(url).json(&body).send().await.expect("put");
    let status = r.status().as_u16();
    (status, r.json().await.expect("json"))
}

#[tokio::test]
async fn settings_check_what_they_get_and_keep_the_token_private() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start_server(dir.path()).await;
    let http = reqwest::Client::new();

    let view: Value = http
        .get(format!("http://{host}/api/fluxer"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(view["has_token"], false);
    let key = view["voice_key"].as_str().expect("voice key");
    assert_eq!(key.len(), 32, "{key}");
    assert!(key.bytes().all(|b| b.is_ascii_hexdigit()), "{key}");

    let (status, body) = put(
        &http,
        format!("http://{host}/api/fluxer/token"),
        json!({"token": "  "}),
    )
    .await;
    assert_eq!((status, body["error"].as_str()), (400, Some("bad_token")));
    let (status, body) = put(
        &http,
        format!("http://{host}/api/fluxer/follow"),
        json!({"fluxer_user_id": "abc"}),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("bad_fluxer_id"))
    );
    let (status, body) = put(
        &http,
        format!("http://{host}/api/fluxer/address"),
        json!({"gateway_url": "http://example.com"}),
    )
    .await;
    assert_eq!((status, body["error"].as_str()), (400, Some("bad_gateway")));

    // An address nobody answers on, so the bot stays offline during the test.
    let (status, _) = put(
        &http,
        format!("http://{host}/api/fluxer/address"),
        json!({"gateway_url": "ws://127.0.0.1:9/gateway"}),
    )
    .await;
    assert_eq!(status, 200);
    let (status, body) = put(
        &http,
        format!("http://{host}/api/fluxer/token"),
        json!({"token": "Bot secret.token.1"}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body["has_token"], true);
    assert!(!body.to_string().contains("secret.token"), "{body}");

    let secrets = dir.path().join("fluxer-secrets.json");
    let saved = std::fs::read_to_string(&secrets).expect("secrets");
    assert!(
        saved.contains("\"secret.token.1\""),
        "the prefix is dropped"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&secrets)
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let settings = std::fs::read_to_string(dir.path().join("fluxer.json")).expect("settings");
    assert!(!settings.contains("secret"), "{settings}");

    let r = http
        .delete(format!("http://{host}/api/fluxer/token"))
        .send()
        .await
        .expect("delete");
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["has_token"], false);
    // The key survives a restart of the server.
    let again = Fluxer::open(dir.path()).expect("reopen");
    assert_eq!(again.view()["voice_key"], key);
}

#[tokio::test]
async fn one_overlay_gets_the_grant_and_reports_who_speaks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start_server(dir.path()).await;
    let fake = start_fake().await;
    let http = reqwest::Client::new();

    let key = set_up_bot(&http, &host, &fake).await;

    // A wrong key is turned away before the socket opens.
    let refused = tokio_tungstenite::connect_async(format!("ws://{host}/ws/voice?key=nope")).await;
    match refused {
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => assert_eq!(r.status(), 403),
        other => panic!("wrong key let in: {:?}", other.map(|_| ())),
    }

    let (mut overlay, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("overlay");
    let (mut first, _) =
        tokio_tungstenite::connect_async(format!("ws://{host}/ws/voice?key={key}"))
            .await
            .expect("voice");
    assert_eq!(next_json(&mut first).await, json!({"t": "no_grant"}));
    let (mut second, _) =
        tokio_tungstenite::connect_async(format!("ws://{host}/ws/voice?key={key}"))
            .await
            .expect("voice 2");
    assert_eq!(next_json(&mut second).await, json!({"t": "standby"}));

    // The bot signs in, finds the streamer in voice and joins.
    bot_ready(&fake).await;
    push(
        &fake,
        dispatch(
            "GUILD_CREATE",
            2,
            json!({"id": "1", "properties": {"name": "Кухня"}, "channels": [{"id": "10", "name": "Голос"}],
                   "voice_states": [voice_state(STREAMER, "a", "10")]}),
        ),
    );
    wait_until("a join", || {
        fake.received
            .lock()
            .expect("lock")
            .iter()
            .any(|f| f["op"] == 4 && f["d"]["channel_id"] == "10")
    })
    .await;
    push(
        &fake,
        dispatch("VOICE_STATE_UPDATE", 3, voice_state(BOT, "b", "10")),
    );
    push(
        &fake,
        dispatch(
            "VOICE_SERVER_UPDATE",
            4,
            json!({"token": "lk-token", "endpoint": "wss://voice.example", "connection_id": "b",
                   "channel_id": "10", "guild_id": "1"}),
        ),
    );
    let grant = next_json(&mut first).await;
    assert_eq!(grant["t"], "grant");
    assert_eq!(grant["token"], "lk-token");
    assert_eq!(grant["endpoint"], "wss://voice.example");
    assert_eq!(grant["bot_user_id"], BOT);

    // The settings API shows the bot in voice but never the grant.
    let view: Value = http
        .get(format!("http://{host}/api/fluxer"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(view["listening"], true);
    // The token "bot.token" has no numeric application id, so there is no invite link.
    assert_eq!(view["invite_url"], Value::Null);
    assert_eq!(view["bot"]["webapp"], "https://chat.example");
    assert!(!view.to_string().contains("lk-token"), "{view}");

    // The bot itself and broken IDs are ignored; the streamer's voice reaches every overlay.
    send_json(
        &mut first,
        json!({"t": "speaking", "fluxer_user_id": BOT, "speaking": true}),
    )
    .await;
    send_json(
        &mut first,
        json!({"t": "speaking", "fluxer_user_id": "x", "speaking": true}),
    )
    .await;
    send_json(
        &mut first,
        json!({"t": "speaking", "fluxer_user_id": STREAMER, "speaking": true}),
    )
    .await;
    assert_eq!(
        next_speaking(&mut overlay).await,
        json!({"t": "speaking", "fluxer_user_id": STREAMER, "speaking": true})
    );
    // The vowel the listening overlay hears reaches every overlay while the streamer speaks;
    // one for someone who is not speaking is dropped.
    send_json(
        &mut first,
        json!({"t": "vowel", "fluxer_user_id": "1234", "vowel": "o"}),
    )
    .await;
    send_json(
        &mut first,
        json!({"t": "vowel", "fluxer_user_id": STREAMER, "vowel": "a"}),
    )
    .await;
    let vowel = loop {
        let event = next_json(&mut overlay).await;
        if event["t"] == "vowel" {
            break event;
        }
    };
    assert_eq!(vowel["fluxer_user_id"], STREAMER);
    assert_eq!(vowel["vowel"], "a");
    // So does the loudness, for jumps and screams; it drops to 0 when the streamer stops.
    send_json(
        &mut first,
        json!({"t": "level", "fluxer_user_id": STREAMER, "level": 0.8}),
    )
    .await;
    let level = next_of(&mut overlay, "level").await;
    assert_eq!(
        (level["fluxer_user_id"].clone(), level["level"].clone()),
        (json!(STREAMER), json!(0.8))
    );

    send_json(
        &mut first,
        json!({"t": "speaking", "fluxer_user_id": STREAMER, "speaking": false}),
    )
    .await;
    assert_eq!(next_of(&mut overlay, "level").await["level"], json!(0.0));
    send_json(
        &mut first,
        json!({"t": "speaking", "fluxer_user_id": STREAMER, "speaking": true}),
    )
    .await;

    // When the listening overlay closes, the mouth closes and the waiting one takes over.
    first.close(None).await.expect("close");
    assert_eq!(
        next_speaking(&mut overlay).await,
        json!({"t": "speaking", "fluxer_user_id": STREAMER, "speaking": false})
    );
    assert_eq!(next_json(&mut second).await["token"], "lk-token");
}

#[tokio::test]
async fn overlays_learn_who_is_in_voice_and_who_is_muted() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start_server(dir.path()).await;
    let fake = start_fake().await;
    let http = reqwest::Client::new();

    // Without a bot nobody is filtered.
    let state = get_state(&http, &host).await;
    assert_eq!(state["presence"]["active"], false);

    set_up_bot(&http, &host, &fake).await;
    let (mut overlay, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("overlay");
    bot_ready(&fake).await;
    let mut muted = voice_state("200", "m", "10");
    muted["self_mute"] = json!(true);
    muted["member"] = json!({"user": {"id": "200", "avatar": "ab12"}});
    push(
        &fake,
        dispatch(
            "GUILD_CREATE",
            2,
            json!({"id": "1", "channels": [{"id": "10"}, {"id": "11"}],
                   "voice_states": [voice_state(STREAMER, "a", "10"), muted,
                                    voice_state("300", "o", "11")]}),
        ),
    );
    let presence = next_presence(&mut overlay, |p| {
        p["in_voice"].as_array().is_some_and(|a| a.len() == 2)
    })
    .await;
    assert_eq!(presence["active"], true);
    assert_eq!(presence["in_voice"], json!([STREAMER, "200"]));
    assert_eq!(presence["muted"], json!(["200"]));
    assert_eq!(
        presence["pictures"],
        json!({"200": "https://media.example/avatars/200/ab12.webp?size=320"})
    );
    assert_eq!(
        get_state(&http, &host).await["presence"]["in_voice"],
        json!([STREAMER, "200"])
    );

    // The friend leaves the channel: only the streamer stays.
    let mut left = voice_state("200", "m", "10");
    left["channel_id"] = Value::Null;
    left["version"] = json!(2);
    push(&fake, dispatch("VOICE_STATE_UPDATE", 3, left));
    let presence = next_presence(&mut overlay, |p| p["in_voice"] == json!([STREAMER])).await;
    assert_eq!(presence["muted"], json!([]));
}

async fn get_state(http: &reqwest::Client, host: &str) -> Value {
    http.get(format!("http://{host}/api/state"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

/// The next presence on the overlay stream that passes `check`, from a snapshot or an event.
async fn next_presence(ws: &mut Ws, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let event = next_json(ws).await;
        let presence = match event["t"].as_str() {
            Some("presence") => event,
            Some("snapshot") => event["presence"].clone(),
            _ => continue,
        };
        if check(&presence) {
            return presence;
        }
    }
}

#[tokio::test]
async fn a_friend_can_be_picked_from_a_community_the_bot_is_in() {
    let dir = tempfile::tempdir().expect("dir");
    let host = start_server(dir.path()).await;
    let fake = start_fake().await;
    let http = reqwest::Client::new();
    let url = |id: &str| format!("http://{host}/api/fluxer/communities/{id}/members");

    let r = http.get(url("1")).send().await.expect("get");
    assert_eq!(r.status().as_u16(), 409, "no token yet");

    set_up_bot(&http, &host, &fake).await;
    bot_ready(&fake).await;
    push(
        &fake,
        dispatch(
            "GUILD_CREATE",
            2,
            json!({"id": "1", "properties": {"name": "Кухня"}, "channels": [], "voice_states": []}),
        ),
    );
    let mut view = Value::Null;
    for _ in 0..50 {
        view = http
            .get(format!("http://{host}/api/fluxer"))
            .send()
            .await
            .expect("get")
            .json()
            .await
            .expect("json");
        if view["bot"]["communities"][0]["name"] == "Кухня" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        view["bot"]["communities"],
        json!([{"id": "1", "name": "Кухня"}])
    );

    let listed: Value = http
        .get(url("1"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(
        listed,
        json!({"people": [{"fluxer_user_id": STREAMER, "name": "Стрімер"},
                          {"fluxer_user_id": "200", "name": "Подруга"}], "cut": false})
    );

    // Only communities the bot is in, and nothing that is not an id.
    for id in ["2", "..%2F..%2Fusers"] {
        let r = http.get(url(id)).send().await.expect("get");
        assert_eq!(r.status().as_u16(), 404, "{id}");
    }
}
