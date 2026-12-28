//! The bot against a pretend Fluxer instance: discovery, Identify with the raw token, a
//! heartbeat, joining the streamer's channel, the voice grant, following a move, a refusal,
//! and a bad token.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use fluxtuber_fluxer::{BotCommand, BotConfig, LinkState, VoiceView};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};

const TOKEN: &str = "bot.token.123";
const BOT: &str = "900";
const STREAMER: &str = "100";

#[derive(Clone, Default)]
struct Fake {
    port: u16,
    /// Every frame the bot sent, in order.
    received: Arc<Mutex<Vec<Value>>>,
    /// Frames to push to the bot, fed by the test.
    push: Arc<Mutex<Option<mpsc::UnboundedSender<Value>>>>,
}

async fn discovery(State(fake): State<Fake>) -> Response {
    axum::Json(json!({
        "endpoints": { "gateway": format!("ws://127.0.0.1:{}/gateway", fake.port), "webapp": "https://chat.example/" }
    }))
    .into_response()
}

async fn gateway(
    State(fake): State<Fake>,
    Query(query): Query<Vec<(String, String)>>,
    ws: WebSocketUpgrade,
) -> Response {
    assert!(
        query.contains(&("v".into(), "1".into())),
        "version missing: {query:?}"
    );
    ws.on_upgrade(move |socket| session(socket, fake))
}

async fn session(mut socket: WebSocket, fake: Fake) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    *fake.push.lock().expect("lock") = Some(tx);
    let hello = json!({"op": 10, "d": {"heartbeat_interval": 1000}});
    if socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some(out) = out else { return };
                if out == json!("close-4004") {
                    let _ = socket.send(Message::Close(Some(CloseFrame { code: 4004, reason: "Invalid token".into() }))).await;
                    return;
                }
                if socket.send(Message::Text(out.to_string().into())).await.is_err() {
                    return;
                }
            }
            incoming = socket.recv() => {
                let Some(Ok(Message::Text(text))) = incoming else { return };
                let frame: Value = serde_json::from_str(&text).expect("bot sends JSON");
                if frame["op"] == 1 {
                    let ack = json!({"op": 11});
                    let _ = socket.send(Message::Text(ack.to_string().into())).await;
                }
                fake.received.lock().expect("lock").push(frame);
            }
        }
    }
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

fn voice_state(user: &str, conn: &str, channel: Option<&str>, version: u64) -> Value {
    json!({
        "guild_id": "1", "channel_id": channel, "user_id": user, "connection_id": conn,
        "session_id": if user == BOT { "sess" } else { "other" }, "version": version,
        "mute": false, "deaf": false, "self_mute": false, "self_deaf": false
    })
}

async fn wait_for<F: Fn(&Value) -> bool>(fake: &Fake, what: &str, check: F) -> Value {
    for _ in 0..200 {
        if let Some(found) = fake
            .received
            .lock()
            .expect("lock")
            .iter()
            .find(|f| check(f))
        {
            return found.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the bot never sent {what}");
}

async fn wait_view<F: Fn(&VoiceView) -> bool>(
    view: &mut watch::Receiver<VoiceView>,
    what: &str,
    check: F,
) {
    let found = tokio::time::timeout(Duration::from_secs(5), view.wait_for(|v| check(v)))
        .await
        .is_ok_and(|r| r.is_ok());
    assert!(found, "view never showed {what}: {:?}", *view.borrow());
}

async fn wait_connected(fake: &Fake) {
    for _ in 0..200 {
        if fake.push.lock().expect("lock").is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the bot never connected");
}

#[tokio::test]
async fn follows_the_streamer_and_passes_on_the_grant() {
    let fake = start_fake().await;
    let (view_tx, mut view) = watch::channel(VoiceView::default());
    let config = BotConfig {
        instance: format!("http://127.0.0.1:{}", fake.port),
        gateway_url: None,
        token: TOKEN.into(),
    };
    let bot = fluxtuber_fluxer::start(config, Some(STREAMER.into()), view_tx);
    wait_connected(&fake).await;

    let identify = wait_for(&fake, "Identify", |f| f["op"] == 2).await;
    assert_eq!(identify["d"]["token"], TOKEN, "raw token, no prefix");

    push(
        &fake,
        dispatch(
            "READY",
            1,
            json!({"session_id": "sess", "user": {"id": BOT, "username": "fluxtuber-bot"}, "guilds": [{"id": "1", "unavailable": true}]}),
        ),
    );
    push(
        &fake,
        dispatch(
            "GUILD_CREATE",
            2,
            json!({
                "id": "1", "properties": {"name": "Кухня"},
                "channels": [{"id": "10", "name": "Голос"}, {"id": "11", "name": "Інший"}],
                "voice_states": [voice_state(STREAMER, "a", Some("10"), 1)]
            }),
        ),
    );
    wait_view(&mut view, "connected", |v| matches!(&v.link, LinkState::Connected { name } if name.as_deref() == Some("fluxtuber-bot"))).await;

    let join = wait_for(&fake, "a join", |f| {
        f["op"] == 4 && f["d"]["channel_id"] == "10"
    })
    .await;
    assert_eq!(join["d"]["self_mute"], true);
    assert_eq!(join["d"]["guild_id"], "1");

    push(
        &fake,
        dispatch(
            "VOICE_STATE_UPDATE",
            3,
            voice_state(BOT, "b", Some("10"), 1),
        ),
    );
    push(
        &fake,
        dispatch(
            "VOICE_SERVER_UPDATE",
            4,
            json!({
                "token": "lk-token", "endpoint": "wss://voice.example", "connection_id": "b",
                "channel_id": "10", "guild_id": "1", "room": "guild_1_channel_10"
            }),
        ),
    );
    wait_view(&mut view, "the grant", |v| {
        v.joined && v.grant.as_ref().is_some_and(|g| g.token == "lk-token")
    })
    .await;
    {
        let v = view.borrow();
        assert_eq!(v.target_channel_name.as_deref(), Some("Голос"));
        assert_eq!(v.webapp.as_deref(), Some("https://chat.example"));
        assert_eq!(v.people.len(), 1, "the bot itself is not listed");
        assert_eq!(v.people[0].fluxer_user_id, STREAMER);
        // The control page never sees the token.
        let public = serde_json::to_string(&*v).expect("json");
        assert!(!public.contains("lk-token"), "{public}");
    }

    // A heartbeat goes out on time with the last sequence.
    let beat = wait_for(&fake, "a heartbeat", |f| f["op"] == 1).await;
    assert!(beat["d"].as_u64().is_some_and(|s| s >= 1), "{beat}");

    // The streamer moves; the bot moves the same connection.
    push(
        &fake,
        dispatch(
            "VOICE_STATE_UPDATE",
            5,
            voice_state(STREAMER, "a", Some("11"), 2),
        ),
    );
    let moved = wait_for(&fake, "a move", |f| {
        f["op"] == 4 && f["d"]["channel_id"] == "11"
    })
    .await;
    assert_eq!(moved["d"]["connection_id"], "b");

    // Fluxer refuses: the reason shows and no join is repeated right away.
    push(
        &fake,
        json!({"op": 12, "d": {"code": "VOICE_CHANNEL_FULL", "message": "Voice channel is full"}}),
    );
    wait_view(&mut view, "the refusal", |v| {
        v.refused.as_deref() == Some("VOICE_CHANNEL_FULL")
    })
    .await;

    // The streamer stops being followed: the bot leaves.
    bot.commands
        .send(BotCommand::Follow(None))
        .await
        .expect("bot running");
    let leave = wait_for(&fake, "a leave", |f| {
        f["op"] == 4 && f["d"]["channel_id"].is_null()
    })
    .await;
    assert_eq!(leave["d"]["connection_id"], "b");
    bot.task.abort();
}

#[tokio::test]
async fn a_bad_token_stops_with_a_reason() {
    let fake = start_fake().await;
    let (view_tx, mut view) = watch::channel(VoiceView::default());
    let config = BotConfig {
        instance: "unused".into(),
        gateway_url: Some(format!("ws://127.0.0.1:{}/gateway", fake.port)),
        token: "wrong".into(),
    };
    let bot = fluxtuber_fluxer::start(config, None, view_tx);
    wait_connected(&fake).await;
    wait_for(&fake, "Identify", |f| f["op"] == 2).await;
    push(&fake, json!("close-4004"));
    wait_view(
        &mut view,
        "bad token",
        |v| matches!(&v.link, LinkState::NeedsSetup { reason } if reason == "bad_token"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        bot.task.is_finished(),
        "the bot stops instead of retrying a bad token"
    );
}

#[tokio::test]
async fn an_unreachable_fluxer_is_told_while_the_bot_keeps_trying() {
    // Nothing listens on this port yet.
    let free = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
    let port = free.local_addr().expect("addr").port();
    drop(free);
    let (view_tx, mut view) = watch::channel(VoiceView::default());
    let config = BotConfig {
        instance: format!("http://127.0.0.1:{port}"),
        gateway_url: None,
        token: TOKEN.into(),
    };
    let bot = fluxtuber_fluxer::start(config, None, view_tx);
    wait_view(&mut view, "unreachable", |v| v.unreachable).await;
    assert!(
        matches!(view.borrow().link, LinkState::Connecting),
        "it keeps trying"
    );
    bot.task.abort();
}
