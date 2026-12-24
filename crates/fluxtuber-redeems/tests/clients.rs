//! The SyrnykCast and Twitch clients against small local imitations of both services.
//!
//! The imitations follow the documented messages (SyrnykCast source, dev.twitch.tv); they are
//! not the real services, so a live test with real accounts is still needed.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_redeems::link::{LinkError, LinkState};
use fluxtuber_redeems::syrnykcast::SyrnykCast;
use fluxtuber_redeems::twitch::{Endpoints, Tokens, Twitch};
use fluxtuber_redeems::{Redemption, Source};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

const WAIT: Duration = Duration::from_secs(10);

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    format!("127.0.0.1:{}", addr.port())
}

async fn next(rx: &mut mpsc::Receiver<Redemption>) -> Redemption {
    tokio::time::timeout(WAIT, rx.recv())
        .await
        .expect("in time")
        .expect("open")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_millis() as i64
}

// ---------- SyrnykCast ----------

#[derive(Default)]
struct Sc {
    collects: Mutex<u32>,
    connects: Mutex<u32>,
    marked: Mutex<Vec<String>>,
}

fn sc_redemption(id: &str, created_at: i64) -> Value {
    json!({"id": id, "reward_id": "w1", "reward_title": "Bonk", "color": "#ff0000", "person_id": "p",
           "display_name": "Ann", "input": "Olya", "cost": 5, "status": "unfulfilled",
           "created_at": created_at, "updated_at": created_at})
}

fn authorized(headers: &HeaderMap) -> bool {
    headers.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer sca_test")
}

fn syrnykcast_mock(state: Arc<Sc>) -> Router {
    Router::new()
        .route(
            "/api/v1/app/pair",
            post(|Json(body): Json<Value>| async move {
                assert_eq!(body["name"], "FluxTuber");
                Json(
                    json!({"id": "req1", "secret": "s3cret", "code": "K7Q2", "expires_in_ms": 60000,
                        "approve_path": "/admin#rewards", "local_admin_url": null}),
                )
            }),
        )
        .route(
            "/api/v1/app/pair/collect",
            post(
                |State(s): State<Arc<Sc>>, Json(body): Json<Value>| async move {
                    assert_eq!(
                        (body["id"].as_str(), body["secret"].as_str()),
                        (Some("req1"), Some("s3cret"))
                    );
                    let mut n = s.collects.lock().expect("lock");
                    *n += 1;
                    if *n < 2 {
                        Json(json!({"status": "waiting"}))
                    } else {
                        Json(json!({"status": "approved", "token": "sca_test"}))
                    }
                },
            ),
        )
        .route(
            "/api/v1/app/whoami",
            get(|headers: HeaderMap| async move {
                if !authorized(&headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                Json(json!({"token_name": "FluxTuber", "site_name": "Сирник", "api_version": 1}))
                    .into_response()
            }),
        )
        .route(
            "/api/v1/app/redemptions",
            get(|headers: HeaderMap| async move {
                if !authorized(&headers) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                // One recent missed redemption and one too old to replay.
                Json(json!([
                    sc_redemption("missed", now_ms() - 5_000),
                    sc_redemption("ancient", now_ms() - 3_600_000)
                ]))
                .into_response()
            }),
        )
        .route(
            "/api/v1/app/redemptions/{id}",
            put(
                |State(s): State<Arc<Sc>>,
                 headers: HeaderMap,
                 Path(id): Path<String>,
                 Json(body): Json<Value>| async move {
                    assert!(authorized(&headers));
                    assert_eq!(body["status"], "fulfilled");
                    s.marked.lock().expect("lock").push(id);
                    Json(json!({}))
                },
            ),
        )
        .route(
            "/api/v1/app/events",
            get(
                |State(s): State<Arc<Sc>>, headers: HeaderMap, ws: WebSocketUpgrade| async move {
                    if !authorized(&headers) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    let n = {
                        let mut c = s.connects.lock().expect("lock");
                        *c += 1;
                        *c
                    };
                    ws.on_upgrade(move |socket| sc_socket(socket, n))
                        .into_response()
                },
            ),
        )
        .with_state(state)
}

async fn sc_socket(mut socket: WebSocket, connection: u32) {
    let send = |v: Value| Message::Text(v.to_string().into());
    let _ = socket
        .send(send(
            json!({"t": "hello", "token_name": "FluxTuber", "api_version": 1}),
        ))
        .await;
    let _ = socket.send(send(json!({"t": "rewards_changed"}))).await;
    let id = format!("live{connection}");
    let _ = socket
        .send(send(
            json!({"t": "redemption", "redemption": sc_redemption(&id, now_ms())}),
        ))
        .await;
    if connection == 1 {
        // Close as SyrnykCast does when a program lags; the client must come back.
        let _ = socket.send(Message::Close(None)).await;
    } else {
        tokio::time::sleep(WAIT * 2).await;
    }
}

#[tokio::test]
async fn syrnykcast_pairs_receives_replays_and_reconnects() {
    let state = Arc::new(Sc::default());
    let addr = serve(syrnykcast_mock(state.clone())).await;
    let client = SyrnykCast::new(&format!("http://{addr}/")).expect("client");

    let start = client.pair().await.expect("pair");
    assert_eq!(start.code, "K7Q2");
    assert_eq!(start.approve_url, format!("http://{addr}/admin#rewards"));
    let token = client.wait_for_approval(&start).await.expect("approved");
    assert_eq!(token, "sca_test");

    let (tx, mut rx) = mpsc::channel(16);
    let (state_tx, state_rx) = watch::channel(LinkState::Off);
    let runner = client.clone();
    let task = tokio::spawn(async move { runner.run(&token, tx, state_tx).await });

    let mut ids = Vec::new();
    for _ in 0..4 {
        let r = next(&mut rx).await;
        assert_eq!(
            (r.source, r.reward_title.as_str(), r.viewer.as_str()),
            (Source::Syrnykcast, "Bonk", "Ann")
        );
        ids.push(r.id);
    }
    // Missed queue first, then the live frame; the old one is never replayed. The second
    // connection replays "missed" again, which the dispatcher drops as a repeat.
    assert_eq!(ids, ["missed", "live1", "missed", "live2"]);
    assert!(matches!(&*state_rx.borrow(), LinkState::Connected { name: Some(n) } if n == "Сирник"));

    client.mark_done("sca_test", "live2").await.expect("marked");
    assert_eq!(*state.marked.lock().expect("lock"), ["live2"]);
    task.abort();
}

#[tokio::test]
async fn syrnykcast_refused_token_stops_and_asks_for_setup() {
    let addr = serve(syrnykcast_mock(Arc::new(Sc::default()))).await;
    let client = SyrnykCast::new(&format!("http://{addr}")).expect("client");
    let (tx, _rx) = mpsc::channel(4);
    let (state_tx, state_rx) = watch::channel(LinkState::Off);
    let ended = tokio::time::timeout(WAIT, client.run("sca_wrong", tx, state_tx))
        .await
        .expect("in time");
    assert!(matches!(ended, LinkError::Unauthorized));
    assert_eq!(
        *state_rx.borrow(),
        LinkState::NeedsSetup {
            reason: "token_refused".into()
        }
    );
}

#[test]
fn syrnykcast_addresses_are_checked() {
    for bad in [
        "cast.example.org",
        "ftp://x",
        "http://",
        "http://a b",
        "https://x/?q=1",
        "https://user@x",
    ] {
        assert!(SyrnykCast::new(bad).is_err(), "{bad}");
    }
    assert_eq!(
        SyrnykCast::new(" https://x.org/ ").expect("ok").base_url(),
        "https://x.org"
    );
}

// ---------- Twitch ----------

#[derive(Default)]
struct Tw {
    polls: Mutex<u32>,
    subscriptions: Mutex<Vec<String>>,
    addr: Mutex<String>,
}

fn welcome(id: &str) -> Value {
    json!({"metadata": {"message_id": format!("w-{id}"), "message_type": "session_welcome", "message_timestamp": "t"},
           "payload": {"session": {"id": id, "status": "connected", "keepalive_timeout_seconds": 10, "reconnect_url": null, "connected_at": "t"}}})
}

fn notification(event_id: &str) -> Value {
    json!({"metadata": {"message_id": format!("n-{event_id}"), "message_type": "notification", "message_timestamp": "t",
                        "subscription_type": "channel.channel_points_custom_reward_redemption.add", "subscription_version": "1"},
           "payload": {"subscription": {}, "event": {"id": event_id, "broadcaster_user_id": "77", "user_id": "9", "user_login": "ann",
               "user_name": "Ann", "user_input": "Oleh", "status": "unfulfilled", "redeemed_at": "t",
               "reward": {"id": "R1", "title": "Pet", "cost": 50, "prompt": ""}}}})
}

fn twitch_mock(state: Arc<Tw>) -> Router {
    Router::new()
        .route("/oauth2/device", post(|Form(f): Form<Vec<(String, String)>>| async move {
            assert!(f.contains(&("scopes".into(), "channel:read:redemptions bits:read".into())));
            Json(json!({"device_code": "dev1", "expires_in": 60, "interval": 1, "user_code": "ABCD-EFGH",
                        "verification_uri": "https://www.twitch.tv/activate?public=true&device-code=ABCD-EFGH"}))
        }))
        .route("/oauth2/token", post(|State(s): State<Arc<Tw>>, Form(f): Form<Vec<(String, String)>>| async move {
            let get = |k: &str| f.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone()).unwrap_or_default();
            if get("grant_type") == "refresh_token" {
                assert_eq!(get("refresh_token"), "refresh-old");
                return Json(json!({"access_token": "access-new", "refresh_token": "refresh-new", "expires_in": 14000,
                                   "scope": ["channel:read:redemptions", "bits:read"], "token_type": "bearer"})).into_response();
            }
            assert_eq!(get("device_code"), "dev1");
            let mut n = s.polls.lock().expect("lock");
            *n += 1;
            if *n < 2 {
                return (StatusCode::BAD_REQUEST, Json(json!({"status": 400, "message": "authorization_pending"}))).into_response();
            }
            Json(json!({"access_token": "access-old", "refresh_token": "refresh-old", "expires_in": 14000,
                        "scope": ["channel:read:redemptions", "bits:read"], "token_type": "bearer"})).into_response()
        }))
        .route("/oauth2/validate", get(|headers: HeaderMap| async move {
            // The first token is treated as expired, so the client has to refresh.
            match headers.get("authorization").and_then(|v| v.to_str().ok()) {
                Some("OAuth access-new") => Json(json!({"client_id": "cid", "login": "streamer", "user_id": "77", "scopes": [], "expires_in": 14000})).into_response(),
                _ => StatusCode::UNAUTHORIZED.into_response(),
            }
        }))
        .route("/helix/eventsub/subscriptions", post(|State(s): State<Arc<Tw>>, headers: HeaderMap, Json(body): Json<Value>| async move {
            assert_eq!(headers.get("client-id").and_then(|v| v.to_str().ok()), Some("cid"));
            assert_eq!(headers.get("authorization").and_then(|v| v.to_str().ok()), Some("Bearer access-new"));
            let kind = body["type"].as_str().unwrap_or_default().to_owned();
            let channel = if kind == "channel.raid" { &body["condition"]["to_broadcaster_user_id"] } else { &body["condition"]["broadcaster_user_id"] };
            assert_eq!(channel, "77", "{kind}");
            let session = body["transport"]["session_id"].as_str().unwrap_or_default();
            s.subscriptions.lock().expect("lock").push(format!("{session} {kind}"));
            (StatusCode::ACCEPTED, Json(json!({"data": []})))
        }))
        .route("/ws", get(|State(s): State<Arc<Tw>>, ws: WebSocketUpgrade| async move {
            let addr = s.addr.lock().expect("lock").clone();
            ws.on_upgrade(move |socket| tw_first(socket, addr))
        }))
        .route("/ws2", get(|ws: WebSocketUpgrade| async move { ws.on_upgrade(tw_second) }))
        .with_state(state)
}

async fn tw_first(mut socket: WebSocket, addr: String) {
    let send = |v: Value| Message::Text(v.to_string().into());
    let _ = socket.send(send(welcome("S1"))).await;
    // Give the client time to subscribe before events flow.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let _ = socket.send(send(notification("E1"))).await;
    let _ = socket.send(send(json!({"metadata": {"message_id": "cheer-1", "message_type": "notification", "message_timestamp": "t",
        "subscription_type": "channel.cheer", "subscription_version": "1"},
        "payload": {"subscription": {}, "event": {"is_anonymous": false, "user_name": "Cy", "message": "bonk Oleh", "bits": 300}}}))).await;
    let _ = socket
        .send(send(
            json!({"metadata": {"message_type": "session_keepalive"}, "payload": {}}),
        ))
        .await;
    let _ = socket.send(send(json!({"metadata": {"message_type": "session_reconnect"},
        "payload": {"session": {"id": "S1", "status": "reconnecting", "reconnect_url": format!("ws://{addr}/ws2")}}}))).await;
    tokio::time::sleep(WAIT).await;
}

async fn tw_second(mut socket: WebSocket) {
    let send = |v: Value| Message::Text(v.to_string().into());
    let _ = socket.send(send(welcome("S2"))).await;
    let _ = socket.send(send(notification("E2"))).await;
    let _ = socket
        .send(send(json!({"metadata": {"message_type": "revocation"},
        "payload": {"subscription": {"status": "authorization_revoked"}}})))
        .await;
    tokio::time::sleep(WAIT).await;
}

#[tokio::test]
async fn twitch_signs_in_refreshes_subscribes_and_follows_reconnect() {
    let state = Arc::new(Tw::default());
    let addr = serve(twitch_mock(state.clone())).await;
    *state.addr.lock().expect("lock") = addr.clone();
    let endpoints = Endpoints {
        id_base: format!("http://{addr}"),
        api_base: format!("http://{addr}"),
        eventsub_url: format!("ws://{addr}/ws"),
    };
    let twitch = Twitch::new("cid", endpoints).expect("client");

    let start = twitch
        .device_start(&fluxtuber_redeems::twitch::scopes_for(&[serde_json::from_str(
            r#"{"trigger":{"kind":"cheer","at_least":100},"effect":"spin","target":{"kind":"everyone"}}"#,
        )
        .expect("a rule")]))
        .await
        .expect("device");
    assert_eq!(start.user_code, "ABCD-EFGH");
    let tokens = tokio::time::timeout(WAIT, twitch.wait_for_sign_in(&start))
        .await
        .expect("in time")
        .expect("signed in");
    assert_eq!(tokens.refresh_token, "refresh-old");

    let saved: Arc<Mutex<Vec<Tokens>>> = Arc::default();
    let saved_in = saved.clone();
    let (tx, mut rx) = mpsc::channel(8);
    let (state_tx, state_rx) = watch::channel(LinkState::Off);
    let task = tokio::spawn(async move {
        twitch
            .run(
                tokens,
                move |t| saved_in.lock().expect("lock").push(t.clone()),
                tx,
                state_tx,
            )
            .await
    });

    let first = next(&mut rx).await;
    assert_eq!(
        (
            first.id.as_str(),
            first.reward_title.as_str(),
            first.input.as_str()
        ),
        ("E1", "Pet", "Oleh")
    );
    let cheer = next(&mut rx).await;
    assert_eq!(
        (cheer.happened, cheer.input.as_str()),
        (
            fluxtuber_redeems::Happened::Cheer { bits: 300 },
            "bonk Oleh"
        )
    );
    assert_eq!(
        next(&mut rx).await.id,
        "E2",
        "events keep coming after session_reconnect"
    );
    let ended = tokio::time::timeout(WAIT, task)
        .await
        .expect("in time")
        .expect("joined");
    assert!(
        matches!(ended, LinkError::Refused(ref r) if r == "revoked_authorization_revoked"),
        "{ended:?}"
    );
    assert_eq!(
        *state_rx.borrow(),
        LinkState::NeedsSetup {
            reason: "revoked_authorization_revoked".into()
        }
    );
    assert_eq!(
        *state.subscriptions.lock().expect("lock"),
        [
            "S1 channel.channel_points_custom_reward_redemption.add",
            "S1 channel.cheer",
            "S1 channel.raid"
        ],
        "bits as the sign-in allows, raids always, and no new subscription after a reconnect"
    );
    assert_eq!(
        saved
            .lock()
            .expect("lock")
            .last()
            .map(|t| t.refresh_token.as_str()),
        Some("refresh-new")
    );
}
