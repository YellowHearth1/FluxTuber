//! Expressions and toggles over HTTP: switching them, refusing what the avatar lacks, and
//! every overlay hearing the change, also one that connects later.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_format::{AvatarArchive, Expression, Toggle};
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, UPLOAD_CONTENT_TYPE, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::Message;

const RIG: &[u8] = include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");

async fn start(dir: &std::path::Path) -> String {
    start_with_state(dir).await.0
}

async fn start_with_state(dir: &std::path::Path) -> (String, Arc<AppState>) {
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
    fluxtuber_server::redeems::start(&state);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = state.clone();
    tokio::spawn(async move { axum::serve(listener, router(serving)).await.expect("serve") });
    (format!("127.0.0.1:{}", addr.port()), state)
}

async fn next_json<S>(ws: &mut S) -> Value
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("event in time")
        .expect("stream open")
        .expect("valid frame");
    serde_json::from_str(msg.to_text().expect("text frame")).expect("json")
}

/// The test rig with a sleepy mood and two hats that take turns.
fn moody_rig() -> Vec<u8> {
    let mut archive = AvatarArchive::read(RIG).expect("fixture");
    archive.manifest.name = "Moody".into();
    archive.manifest.expressions = vec![Expression {
        name: "sleepy".into(),
        hide: vec!["eyes_open".into()],
        ..Expression::default()
    }];
    let hat = |name: &str, part: &str| Toggle {
        name: name.into(),
        label: None,
        parts: vec![part.into()],
        on: false,
        group: Some("hats".into()),
    };
    archive.manifest.toggles = vec![hat("cap", "mouth_open"), hat("crown", "mouth_closed")];
    archive.write().expect("write")
}

#[tokio::test]
async fn moods_switch_and_reach_every_overlay() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start(dir.path()).await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");

    let r = http
        .post(format!("{base}/api/avatars"))
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(moody_rig())
        .send()
        .await
        .expect("upload");
    assert_eq!(r.status(), 201);
    let avatar = r.json::<Value>().await.expect("json")["id"].clone();
    let r = http
        .put(format!("{base}/api/participants/42"))
        .json(&json!({ "display_name": "Друг", "avatar": avatar }))
        .send()
        .await
        .expect("participant");
    assert_eq!(r.status(), 204);

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");
    let snapshot = next_json(&mut ws).await;
    assert_eq!(snapshot["moods"], json!({}));
    assert_eq!(next_json(&mut ws).await["t"], "roster");

    let expression = |who: &str, body: Value| {
        http.put(format!("{base}/api/people/{who}/expression"))
            .json(&body)
            .send()
    };
    let r = expression("42", json!({ "expression": "sleepy" }))
        .await
        .expect("sleepy");
    assert_eq!(r.status(), 200);
    assert_eq!(
        next_json(&mut ws).await,
        json!({ "t": "mood", "fluxer_user_id": "42", "expression": "sleepy" })
    );

    let toggle = |name: &str, body: Value| {
        http.post(format!("{base}/api/people/42/toggles/{name}"))
            .json(&body)
            .send()
    };
    assert_eq!(toggle("cap", json!({})).await.expect("cap").status(), 200);
    assert_eq!(next_json(&mut ws).await["toggles"], json!(["cap"]));
    let r = toggle("crown", json!({ "on": true })).await.expect("crown");
    assert_eq!(
        r.json::<Value>().await.expect("json"),
        json!({ "expression": "sleepy", "toggles": ["crown"] })
    );
    assert_eq!(next_json(&mut ws).await["toggles"], json!(["crown"]));

    // What the avatar lacks, nobody on the list and a plain form are refused.
    let r = expression("42", json!({ "expression": "angry" }))
        .await
        .expect("angry");
    assert_eq!(r.status(), 404);
    assert_eq!(
        r.json::<Value>().await.expect("json")["error"],
        "unknown_expression"
    );
    assert_eq!(toggle("hat", json!({})).await.expect("hat").status(), 404);
    let r = expression("7", json!({ "expression": "sleepy" }))
        .await
        .expect("nobody");
    assert_eq!(
        r.json::<Value>().await.expect("json")["error"],
        "unknown_person"
    );
    let r = http
        .put(format!("{base}/api/people/42/expression"))
        .header("content-type", "text/plain")
        .body(r#"{"expression":null}"#)
        .send()
        .await
        .expect("form");
    assert_eq!(r.status(), 415);

    // An overlay that connects now gets the moods with its first message.
    let (mut late, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");
    assert_eq!(
        next_json(&mut late).await["moods"]["42"],
        json!({ "expression": "sleepy", "toggles": ["crown"] })
    );

    // Back to the avatar as drawn; the toggles stay as they are.
    let r = expression("42", json!({ "expression": null }))
        .await
        .expect("plain");
    assert_eq!(
        r.json::<Value>().await.expect("json"),
        json!({ "toggles": ["crown"] })
    );
    let moods: Value = http
        .get(format!("{base}/api/moods"))
        .send()
        .await
        .expect("moods")
        .json()
        .await
        .expect("json");
    assert_eq!(moods, json!({ "42": { "toggles": ["crown"] } }));

    // The program reads the moods with the state, and the names with the avatars.
    let state: Value = http
        .get(format!("{base}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(state["moods"], moods);
    let avatars: Vec<Value> = http
        .get(format!("{base}/api/avatars"))
        .send()
        .await
        .expect("avatars")
        .json()
        .await
        .expect("json");
    let moody = avatars.iter().find(|a| a["id"] == avatar).expect("listed");
    assert_eq!(moody["expressions"], json!([{ "name": "sleepy" }]));
    assert_eq!(
        moody["toggles"][1],
        json!({ "name": "crown", "on": false, "group": "hats" })
    );
}

#[tokio::test]
async fn a_reward_switches_an_expression_for_a_while() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_with_state(dir.path()).await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");
    let r = http
        .post(format!("{base}/api/avatars"))
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(moody_rig())
        .send()
        .await
        .expect("upload");
    let avatar = r.json::<Value>().await.expect("json")["id"].clone();
    for id in ["42", "43"] {
        // 43 wears an avatar without moods: the rule leaves it alone.
        let wears = if id == "42" {
            avatar.clone()
        } else {
            json!("example-rig")
        };
        http.put(format!("{base}/api/participants/{id}"))
            .json(&json!({ "display_name": id, "avatar": wears }))
            .send()
            .await
            .expect("participant");
    }
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(&json!([
            { "reward": "Сонний", "effect": "", "target": { "kind": "everyone" },
              "mood": { "expression": "sleepy", "seconds": 1 } },
            { "reward": "Корона", "effect": "", "target": { "kind": "everyone" },
              "mood": { "toggle": "crown" } },
            { "reward": "Нічого", "effect": "", "target": { "kind": "everyone" } }
        ]))
        .send()
        .await
        .expect("rules");
    assert_eq!(
        r.status(),
        400,
        "a rule with no effect and no mood does nothing"
    );
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(&json!([
            { "reward": "Сонний", "effect": "", "target": { "kind": "everyone" },
              "mood": { "expression": "sleepy", "seconds": 1 } },
            { "reward": "Корона", "effect": "", "target": { "kind": "everyone" },
              "mood": { "toggle": "crown" } }
        ]))
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 200);

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");
    next_json(&mut ws).await;
    next_json(&mut ws).await;
    let send = fluxtuber_server::redeems::sender(&state);
    let redeem = |id: &str, title: &str| fluxtuber_redeems::Redemption {
        source: fluxtuber_redeems::Source::Twitch,
        id: id.into(),
        reward_id: "R".into(),
        reward_title: title.into(),
        viewer: "Ann".into(),
        input: String::new(),
        happened: Default::default(),
    };
    send.send(redeem("1", "Сонний")).await.expect("send");
    assert_eq!(
        next_json(&mut ws).await,
        json!({ "t": "mood", "fluxer_user_id": "42", "expression": "sleepy" })
    );
    send.send(redeem("2", "Корона")).await.expect("send");
    assert_eq!(next_json(&mut ws).await["toggles"], json!(["crown"]));
    // A second later the expression goes back; the crown, set for good, stays.
    assert_eq!(
        next_json(&mut ws).await,
        json!({ "t": "mood", "fluxer_user_id": "42", "toggles": ["crown"] })
    );
    assert_eq!(state.hub.moods_now().len(), 1, "43 was left alone");
}

#[tokio::test]
async fn another_avatar_is_put_on_as_drawn() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start(dir.path()).await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");
    let r = http
        .post(format!("{base}/api/avatars"))
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(moody_rig())
        .send()
        .await
        .expect("upload");
    let moody = r.json::<Value>().await.expect("json")["id"].clone();
    let r = http
        .put(format!("{base}/api/participants/42"))
        .json(&json!({ "display_name": "Друг", "avatar": moody }))
        .send()
        .await
        .expect("participant");
    assert_eq!(r.status(), 204);
    let r = http
        .put(format!("{base}/api/people/42/expression"))
        .json(&json!({ "expression": "sleepy" }))
        .send()
        .await
        .expect("sleepy");
    assert_eq!(r.status(), 200);

    let wear = |who: &str, avatar: Value| {
        http.put(format!("{base}/api/people/{who}/avatar"))
            .json(&json!({ "avatar": avatar }))
            .send()
    };
    let r = wear("42", json!("example-rig")).await.expect("wear");
    assert_eq!(r.status(), 204);
    let state: Value = http
        .get(format!("{base}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(state["participants"][0]["avatar"], "example-rig");
    assert_eq!(
        state["participants"][0]["display_name"], "Друг",
        "the rest stays"
    );
    assert_eq!(
        state["moods"],
        json!({}),
        "the old expression does not carry over"
    );

    assert_eq!(
        wear("42", json!("example-rig"))
            .await
            .expect("same")
            .status(),
        204
    );
    assert_eq!(
        wear("7", json!("example-rig"))
            .await
            .expect("nobody")
            .status(),
        404
    );
    let r = wear("42", json!("no-such-avatar")).await.expect("unknown");
    assert!(r.status().is_client_error(), "{}", r.status());
    let r = http
        .put(format!("{base}/api/people/42/avatar"))
        .body(r#"{"avatar":"example-rig"}"#)
        .send()
        .await
        .expect("not json");
    assert_eq!(
        r.status(),
        415,
        "only JSON, so other websites can not send it"
    );
}

#[tokio::test]
async fn one_button_steps_round_the_expressions_and_a_group() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start(dir.path()).await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");
    let r = http
        .post(format!("{base}/api/avatars"))
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(moody_rig())
        .send()
        .await
        .expect("upload");
    let avatar = r.json::<Value>().await.expect("json")["id"].clone();
    http.put(format!("{base}/api/participants/42"))
        .json(&json!({ "display_name": "Друг", "avatar": avatar }))
        .send()
        .await
        .expect("participant");

    let step = |route: String| {
        let http = http.clone();
        async move {
            let r = http
                .post(route)
                .json(&json!({}))
                .send()
                .await
                .expect("step");
            (r.status().as_u16(), r.json::<Value>().await.expect("json"))
        }
    };
    let hats = format!("{base}/api/people/42/groups/hats/next");
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(step(hats.clone()).await.1["toggles"].clone());
    }
    assert_eq!(seen, [json!(["cap"]), json!(["crown"]), json!([])]);
    let moods = format!("{base}/api/people/42/expression/next");
    assert_eq!(step(moods.clone()).await.1["expression"], "sleepy");
    assert_eq!(step(moods.clone()).await.1.get("expression"), None);

    let (status, body) = step(format!("{base}/api/people/42/groups/shoes/next")).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("unknown_group"))
    );
    let (status, body) = step(format!("{base}/api/people/7/expression/next")).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (404, Some("unknown_person"))
    );
    let r = http
        .post(&moods)
        .header("content-type", "text/plain")
        .body("{}")
        .send()
        .await
        .expect("form");
    assert_eq!(r.status(), 415);
}
