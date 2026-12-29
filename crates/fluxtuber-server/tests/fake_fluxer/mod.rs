//! The pretend Fluxer instance and the socket helpers the Fluxer tests share.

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

pub const WAIT: Duration = Duration::from_secs(5);
pub const BOT: &str = "900";
pub const STREAMER: &str = "100";

pub type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn start_server(dir: &std::path::Path) -> String {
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
pub struct Fake {
    pub port: u16,
    pub received: Arc<Mutex<Vec<Value>>>,
    pub push: Arc<Mutex<Option<mpsc::UnboundedSender<Value>>>>,
}

pub async fn discovery(State(fake): State<Fake>) -> Response {
    axum::Json(json!({
        "endpoints": { "gateway": format!("ws://127.0.0.1:{}/gateway", fake.port), "webapp": "https://chat.example/",
                       "media": "https://media.example", "api": format!("http://127.0.0.1:{}", fake.port) }
    }))
    .into_response()
}

pub async fn gateway(State(fake): State<Fake>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| session(socket, fake))
}

pub async fn session(mut socket: WebSocket, fake: Fake) {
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
pub async fn members(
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

pub async fn start_fake() -> Fake {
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

pub fn push(fake: &Fake, frame: Value) {
    let sender = fake
        .push
        .lock()
        .expect("lock")
        .clone()
        .expect("bot connected");
    sender.send(frame).expect("socket open");
}

pub fn dispatch(name: &str, seq: u64, d: Value) -> Value {
    json!({"op": 0, "t": name, "s": seq, "d": d})
}

pub fn voice_state(user: &str, conn: &str, channel: &str) -> Value {
    json!({
        "guild_id": "1", "channel_id": channel, "user_id": user, "connection_id": conn,
        "session_id": if user == BOT { "sess" } else { "other" }, "version": 1,
        "mute": false, "deaf": false, "self_mute": false, "self_deaf": false
    })
}

pub async fn wait_until<F: Fn() -> bool>(what: &str, check: F) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never saw {what}");
}

pub async fn next_json(ws: &mut Ws) -> Value {
    let msg = tokio::time::timeout(WAIT, ws.next())
        .await
        .expect("message in time")
        .expect("stream open")
        .expect("valid frame");
    serde_json::from_str(msg.to_text().expect("text frame")).expect("json")
}

/// The next speaking event on the overlay stream, skipping snapshots and roster reloads.
pub async fn next_of(ws: &mut Ws, kind: &str) -> Value {
    loop {
        let event = next_json(ws).await;
        if event["t"] == kind {
            return event;
        }
    }
}

pub async fn next_speaking(ws: &mut Ws) -> Value {
    loop {
        let event = next_json(ws).await;
        if event["t"] == "speaking" {
            return event;
        }
    }
}

pub async fn send_json(ws: &mut Ws, value: Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .expect("send");
}

/// Points the server at the fake instance, sets the streamer to follow and the token, and
/// returns the overlay's voice key.
pub async fn set_up_bot(http: &reqwest::Client, host: &str, fake: &Fake) -> String {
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
pub async fn bot_ready(fake: &Fake) {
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

pub async fn put(http: &reqwest::Client, url: String, body: Value) -> (u16, Value) {
    let r = http.put(url).json(&body).send().await.expect("put");
    let status = r.status().as_u16();
    (status, r.json().await.expect("json"))
}

pub async fn get_state(http: &reqwest::Client, host: &str) -> Value {
    http.get(format!("http://{host}/api/state"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

/// The next presence on the overlay stream that passes `check`, from a snapshot or an event.
pub async fn next_presence(ws: &mut Ws, check: impl Fn(&Value) -> bool) -> Value {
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
