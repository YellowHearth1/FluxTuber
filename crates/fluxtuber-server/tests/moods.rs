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
    let state = Arc::new(AppState {
        library: RwLock::new(Library::open(dir).expect("library")),
        hub: Hub::new(),
        access: AccessMode::Private,
        public_host: None,
        redeems: Redeems::open(dir, Endpoints::default()).expect("redeems"),
        fluxer: fluxtuber_server::fluxer::Fluxer::open(dir).expect("fluxer"),
        autostart: Err(Unavailable::Container),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("serve") });
    format!("127.0.0.1:{}", addr.port())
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
