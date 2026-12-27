//! Real-path test of redeems: a real server, a real overlay socket, and a small imitation of a
//! SyrnykCast site for the pairing and event flow.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message as AxMessage, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_redeems::{Redemption, Source};
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::{self, Redeems};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

const WAIT: Duration = Duration::from_secs(10);

async fn start_in(dir: &std::path::Path) -> (String, Arc<AppState>) {
    let state = Arc::new(AppState {
        library: RwLock::new(Library::open(dir).expect("library")),
        hub: Hub::new(),
        access: AccessMode::Private,
        public_host: None,
        redeems: Redeems::open(dir, Endpoints::default()).expect("redeems"),
        fluxer: fluxtuber_server::fluxer::Fluxer::open(dir).expect("fluxer"),
        autostart: Err(Unavailable::Container),
        room: fluxtuber_server::room::RoomStore::open(dir).expect("room"),
        public: Default::default(),
        local_mic: Default::default(),
        face: Default::default(),
        member_link: Default::default(),
        collab: Default::default(),
        p2p: Default::default(),
    });
    redeems::start(&state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = state.clone();
    tokio::spawn(async move { axum::serve(listener, router(serving)).await.expect("serve") });
    (format!("127.0.0.1:{}", addr.port()), state)
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Opens the overlay socket and adds Olya (42) and Oleh (43), skipping the roster noise.
async fn overlay_with_people(host: &str) -> Ws {
    let http = reqwest::Client::new();
    for (id, name) in [("42", "Olya"), ("43", "Oleh")] {
        let r = http
            .put(format!("http://{host}/api/participants/{id}"))
            .json(&json!({"display_name": name, "avatar": "example-rig"}))
            .send()
            .await
            .expect("put");
        assert_eq!(r.status(), 204);
    }
    let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");
    ws
}

/// The next event that is not a snapshot or roster reload.
async fn next_effect(ws: &mut Ws) -> Value {
    loop {
        let msg = tokio::time::timeout(WAIT, ws.next())
            .await
            .expect("event in time")
            .expect("open")
            .expect("frame");
        let v: Value = serde_json::from_str(msg.to_text().expect("text")).expect("json");
        if v["t"] != "snapshot" && v["t"] != "roster" {
            return v;
        }
    }
}

fn redemption(id: &str, title: &str, input: &str) -> Redemption {
    Redemption {
        source: Source::Twitch,
        id: id.into(),
        reward_id: "R".into(),
        reward_title: title.into(),
        viewer: "Ann".into(),
        input: input.into(),
        happened: Default::default(),
    }
}

#[tokio::test]
async fn rules_test_buttons_redemptions_and_stop() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    let mut ws = overlay_with_people(&host).await;

    let bad = http
        .put(format!("http://{host}/api/redeems/rules"))
        .json(&json!([{"reward": "Bonk", "effect": "bonk", "target": {"kind": "person", "fluxer_user_id": "abc"}}]))
        .send()
        .await
        .expect("put");
    assert_eq!(bad.status(), 400, "Fluxer ID must be a number");
    let unknown = http
        .put(format!("http://{host}/api/redeems/rules"))
        .json(&json!([{"reward": "Boom", "effect": "explode", "target": {"kind": "everyone"}}]))
        .send()
        .await
        .expect("put");
    assert_eq!(
        unknown.status(),
        400,
        "effects the overlay can not play are refused"
    );

    let rules: Value = http
        .put(format!("http://{host}/api/redeems/rules"))
        .json(&json!([
            {"reward": " Bonk ", "effect": "bonk", "target": {"kind": "from_text"}},
            {"reward": "Love", "effect": "hearts", "target": {"kind": "everyone"}, "cooldown_seconds": 60},
        ]))
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(rules[0]["id"], "r1");
    assert_eq!(rules[0]["reward"], "Bonk", "spaces are trimmed");
    assert_eq!(rules[1]["id"], "r2");

    // Test button of a rule: the typed name finds Oleh.
    let r = http
        .post(format!("http://{host}/api/redeems/rules/r1/test"))
        .json(&json!({"input": "@oleh"}))
        .send()
        .await
        .expect("test");
    assert_eq!(r.status(), 200);
    let e = next_effect(&mut ws).await;
    assert_eq!(
        (
            e["t"].as_str(),
            e["fluxer_user_id"].as_str(),
            e["effect"].as_str()
        ),
        (Some("effect"), Some("43"), Some("bonk"))
    );
    let r = http
        .post(format!("http://{host}/api/redeems/rules/r1/test"))
        .json(&json!({"input": "nobody"}))
        .send()
        .await
        .expect("test");
    assert_eq!(r.status(), 409, "nobody matched");

    // A redemption as a platform would deliver it.
    let to_dispatcher = redeems::sender(&state);
    to_dispatcher
        .send(redemption("e1", "bonk", "Olya"))
        .await
        .expect("send");
    let e = next_effect(&mut ws).await;
    assert_eq!(
        (e["fluxer_user_id"].as_str(), e["viewer"].as_str()),
        (Some("42"), Some("Ann"))
    );
    to_dispatcher
        .send(redemption("e2", "LOVE", ""))
        .await
        .expect("send");
    let mut hearts = [next_effect(&mut ws).await, next_effect(&mut ws).await];
    hearts.sort_by_key(|v| v["fluxer_user_id"].as_str().unwrap_or_default().to_owned());
    assert_eq!(
        hearts
            .iter()
            .map(|v| v["fluxer_user_id"].clone())
            .collect::<Vec<_>>(),
        [json!("42"), json!("43")]
    );
    // The cooldown of 60 seconds skips the next one; the log says why.
    to_dispatcher
        .send(redemption("e3", "love", ""))
        .await
        .expect("send");
    let mut log = Value::Null;
    for _ in 0..50 {
        let view: Value = http
            .get(format!("http://{host}/api/redeems"))
            .send()
            .await
            .expect("get")
            .json()
            .await
            .expect("json");
        if view["log"].as_array().map_or(0, Vec::len) == 3 {
            log = view["log"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        log[0]["outcome"],
        json!({"result": "skipped", "reason": "cooldown"})
    );
    assert_eq!(log[1]["outcome"]["result"], "fired");

    // Stop button and the try-an-effect row.
    let r = http
        .post(format!("http://{host}/api/effects/stop"))
        .json(&json!({}))
        .send()
        .await
        .expect("stop");
    assert_eq!(r.status(), 204);
    assert_eq!(next_effect(&mut ws).await, json!({"t": "stop_effects"}));
    let r = http
        .post(format!("http://{host}/api/effects"))
        .json(&json!({"effect": "spin", "fluxer_user_id": "42"}))
        .send()
        .await
        .expect("play");
    assert_eq!(r.status(), 204);
    let spin = next_effect(&mut ws).await;
    assert_eq!(spin["effect"], "spin");
    assert!(
        spin["seed"].as_u64().is_some(),
        "every play carries its seed: {spin}"
    );
    let r = http
        .post(format!("http://{host}/api/effects"))
        .json(&json!({"effect": "explode"}))
        .send()
        .await
        .expect("play");
    assert_eq!(r.status(), 400, "unknown effects are refused");
    let body: serde_json::Value = r.json().await.expect("error body");
    assert_eq!(body["error"], "unknown_effect");

    // The overlay reads effect files by id.
    let r = http
        .get(format!("http://{host}/api/effects/bonk"))
        .send()
        .await
        .expect("effect file");
    assert_eq!(r.status(), 200);
    let file: Value = r.json().await.expect("effect json");
    assert_eq!(file["id"], "bonk");
    assert!(file["layers"].is_array(), "layers are sent as written");
    let r = http
        .get(format!("http://{host}/api/effects/explode"))
        .send()
        .await
        .expect("effect file");
    assert_eq!(r.status(), 404);

    // Rules survive a restart.
    drop(state);
    let (host2, _state2) = start_in(dir.path()).await;
    let view: Value = http
        .get(format!("http://{host2}/api/redeems"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(view["rules"].as_array().map(Vec::len), Some(2));
    assert_eq!(view["effects"].as_array().map(Vec::len), Some(8));
}

#[derive(Default)]
struct Site {
    open: Mutex<bool>,
    marked: Mutex<Vec<String>>,
}

fn site(state: Arc<Site>) -> Router {
    let ok = |h: &HeaderMap| {
        h.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer sca_site")
    };
    Router::new()
        .route("/api/v1/app/pair", post(|State(s): State<Arc<Site>>| async move {
            if !*s.open.lock().expect("lock") {
                return (StatusCode::FORBIDDEN, Json(json!({"error": "closed", "code": "pairing_closed", "approve_path": "/admin#rewards"}))).into_response();
            }
            Json(json!({"id": "q", "secret": "s", "code": "ZX12", "expires_in_ms": 60000, "approve_path": "/admin#rewards"})).into_response()
        }))
        .route("/api/v1/app/pair/collect", post(|| async { Json(json!({"status": "approved", "token": "sca_site"})) }))
        .route("/api/v1/app/whoami", get(move |h: HeaderMap| async move {
            if !ok(&h) { return StatusCode::UNAUTHORIZED.into_response(); }
            Json(json!({"site_name": "Сирник"})).into_response()
        }))
        .route("/api/v1/app/redemptions", get(|| async { Json(json!([])) }))
        .route("/api/v1/app/redemptions/{id}", put(|State(s): State<Arc<Site>>, Path(id): Path<String>| async move {
            s.marked.lock().expect("lock").push(id);
            Json(json!({}))
        }))
        .route("/api/v1/app/events", get(move |h: HeaderMap, ws: WebSocketUpgrade| async move {
            if !ok(&h) { return StatusCode::UNAUTHORIZED.into_response(); }
            ws.on_upgrade(|mut socket| async move {
                let frame = json!({"t": "redemption", "redemption": {"id": "sc1", "reward_id": "w", "reward_title": "Pet",
                    "color": "#fff", "person_id": "p", "display_name": "Bo", "input": "", "cost": 1,
                    "status": "unfulfilled", "created_at": 1, "updated_at": 1}});
                // Wait a moment so the overlay socket in the test is surely listening.
                tokio::time::sleep(Duration::from_millis(300)).await;
                let _ = socket.send(AxMessage::Text(frame.to_string().into())).await;
                tokio::time::sleep(WAIT * 2).await;
            }).into_response()
        }))
        .with_state(state)
}

#[tokio::test]
async fn syrnykcast_pairing_keeps_the_token_private_and_plays_redemptions() {
    let site_state = Arc::new(Site::default());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let site_addr = listener.local_addr().expect("addr");
    let app = site(site_state.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });

    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    let mut ws = overlay_with_people(&host).await;
    let r = http
        .put(format!("http://{host}/api/redeems/rules"))
        .json(&json!([{"reward": "pet", "effect": "pet", "source": "syrnykcast", "target": {"kind": "person", "fluxer_user_id": "42"}, "mark_done": true}]))
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 200);

    let url = format!("http://{site_addr}");
    let closed = http
        .post(format!("http://{host}/api/redeems/syrnykcast"))
        .json(&json!({"url": url}))
        .send()
        .await
        .expect("post");
    assert_eq!(closed.status(), 502);
    assert_eq!(
        closed.json::<Value>().await.expect("json")["error"],
        "pairing_closed"
    );

    *site_state.open.lock().expect("lock") = true;
    let pairing: Value = http
        .post(format!("http://{host}/api/redeems/syrnykcast"))
        .json(&json!({"url": url}))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert_eq!(
        pairing,
        json!({"state": "pairing", "code": "ZX12", "approve_url": format!("{url}/admin#rewards")})
    );

    let e = next_effect(&mut ws).await;
    assert_eq!(
        (
            e["fluxer_user_id"].as_str(),
            e["effect"].as_str(),
            e["viewer"].as_str()
        ),
        (Some("42"), Some("pet"), Some("Bo"))
    );
    let view: Value = http
        .get(format!("http://{host}/api/redeems"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(
        view["syrnykcast"]["link"],
        json!({"state": "connected", "name": "Сирник"})
    );
    assert!(
        !view.to_string().contains("sca_site"),
        "the token never reaches the browser"
    );

    let secrets = dir.path().join("secrets.json");
    assert!(
        std::fs::read_to_string(&secrets)
            .expect("secrets")
            .contains("sca_site")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&secrets)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    for _ in 0..50 {
        if !site_state.marked.lock().expect("lock").is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        *site_state.marked.lock().expect("lock"),
        ["sc1"],
        "marked as done"
    );

    let r = http
        .delete(format!("http://{host}/api/redeems/syrnykcast"))
        .send()
        .await
        .expect("delete");
    assert_eq!(r.status(), 204);
    assert!(
        !std::fs::read_to_string(&secrets)
            .expect("secrets")
            .contains("sca_site")
    );
}

#[tokio::test]
async fn per_person_costume_choices_go_with_the_play_and_survive_a_restart() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    let mut ws = overlay_with_people(&host).await;
    let url = |effect: &str, person: &str| {
        format!("http://{host}/api/redeems/costumes/{effect}/{person}")
    };

    let r = http
        .put(url("bonk", "42"))
        .json(&json!({"costume": "frog"}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    let r = http
        .put(url("bonk", "43"))
        .json(&json!({"skip": true}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    let r = http
        .put(url("explode", "42"))
        .json(&json!({"skip": true}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 400, "unknown effects are refused");
    let r = http
        .put(url("bonk", "42"))
        .json(&json!({"costume": "frog", "skip": true}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 400, "a choice says one thing");

    for (person, wanted) in [
        ("42", json!({"costume": "frog"})),
        ("43", json!({"skip": true})),
    ] {
        let r = http
            .post(format!("http://{host}/api/effects"))
            .json(&json!({"effect": "bonk", "fluxer_user_id": person}))
            .send()
            .await
            .expect("play");
        assert_eq!(r.status(), 204);
        let played = next_effect(&mut ws).await;
        assert_eq!(played["costume"], wanted, "{played}");
    }

    let r = http.delete(url("bonk", "43")).send().await.expect("delete");
    assert_eq!(r.status(), 204);
    let view: Value = http
        .get(format!("http://{host}/api/redeems"))
        .send()
        .await
        .expect("view")
        .json()
        .await
        .expect("json");
    assert_eq!(
        view["costume_overrides"],
        json!({"bonk": {"42": {"costume": "frog"}}})
    );
    let reopened = Redeems::open(dir.path(), Endpoints::default()).expect("reopen");
    assert_eq!(
        reopened
            .costume_choice("bonk", "42")
            .and_then(|c| c.costume)
            .as_deref(),
        Some("frog"),
        "kept in redeems.json"
    );
}

#[tokio::test]
async fn cheers_and_raids_play_their_rules_and_the_log_names_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    let mut ws = overlay_with_people(&host).await;
    let rules: Value = http
        .put(format!("http://{host}/api/redeems/rules"))
        .json(&json!([
            {"trigger": {"kind": "cheer", "at_least": 1}, "effect": "hearts", "target": {"kind": "from_text"}},
            {"trigger": {"kind": "cheer", "at_least": 500}, "effect": "tomato", "target": {"kind": "everyone"}},
            {"trigger": {"kind": "raid", "at_least": 10}, "effect": "shake", "target": {"kind": "everyone"}},
        ]))
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(rules[0]["trigger"]["kind"], "cheer", "{rules}");
    let send = |id: &str, happened: fluxtuber_redeems::Happened, input: &str| Redemption {
        happened,
        ..redemption(id, "", input)
    };
    let to_dispatcher = redeems::sender(&state);
    // A small cheer with a name in its message plays the small rule on that person.
    to_dispatcher
        .send(send(
            "c1",
            fluxtuber_redeems::Happened::Cheer { bits: 100 },
            "Olya you rock",
        ))
        .await
        .expect("send");
    let e = next_effect(&mut ws).await;
    assert_eq!(
        (e["effect"].as_str(), e["fluxer_user_id"].as_str()),
        (Some("hearts"), Some("42"))
    );
    // A small raid plays nothing; the log says which raid it was.
    to_dispatcher
        .send(send(
            "r1",
            fluxtuber_redeems::Happened::Raid { viewers: 3 },
            "",
        ))
        .await
        .expect("send");
    let mut log = Value::Null;
    for _ in 0..50 {
        let view: Value = http
            .get(format!("http://{host}/api/redeems"))
            .send()
            .await
            .expect("get")
            .json()
            .await
            .expect("json");
        if view["log"].as_array().map_or(0, Vec::len) == 2 {
            log = view["log"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        (log[0]["trigger"].as_str(), log[0]["amount"].as_u64()),
        (Some("raid"), Some(3))
    );
    assert_eq!(log[0]["outcome"]["result"], "skipped", "{log}");
    assert_eq!(
        (log[1]["trigger"].as_str(), log[1]["amount"].as_u64()),
        (Some("cheer"), Some(100))
    );
}
