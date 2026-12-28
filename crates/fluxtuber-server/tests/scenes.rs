//! Scene layouts: saved, checked, sent to overlays with the stream list, and told to every
//! open overlay when they change.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

async fn start(dir: &std::path::Path) -> String {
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
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("serve") });
    format!("127.0.0.1:{}", addr.port())
}

#[tokio::test]
async fn layouts_are_kept_checked_and_told_to_overlays() {
    let dir = tempfile::tempdir().expect("tempdir");
    let host = start(dir.path()).await;
    let http = reqwest::Client::new();
    let url = |name: &str| format!("http://{host}/api/layouts/{name}");
    let (mut overlay, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("overlay socket");

    let places = json!({"places": {"123": {"x": 0.25, "y": 0.9, "size": 1.5},
                                   "456": {"x": 0.75, "y": 0.95}}});
    let r = http
        .put(url("duo"))
        .json(&places)
        .send()
        .await
        .expect("put");
    assert_eq!(r.status().as_u16(), 200);
    let all: Value = r.json().await.expect("json");
    assert_eq!(all["duo"]["456"]["size"], 1.0, "size 1 when left out");

    // An open overlay hears that it should read the list again.
    let heard = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let Some(Ok(message)) = overlay.next().await else {
                panic!("socket closed");
            };
            let Ok(text) = message.into_text() else {
                continue;
            };
            let ev: Value = serde_json::from_str(&text).unwrap_or_default();
            if ev["t"] == "roster" {
                break;
            }
        }
    })
    .await;
    assert!(heard.is_ok(), "overlays are told");

    let state: Value = http
        .get(format!("http://{host}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(state["layouts"]["duo"]["123"]["x"], 0.25);

    for (name, body) in [
        ("Bad Name", places.clone()),
        ("ok", json!({"places": {"1": {"x": 2.0, "y": 0.5}}})),
        (
            "ok",
            json!({"places": {"1": {"x": 0.5, "y": 0.5, "size": 9.0}}}),
        ),
        ("ok", json!({"places": {"<b>": {"x": 0.5, "y": 0.5}}})),
    ] {
        let r = http.put(url(name)).json(&body).send().await.expect("put");
        assert_eq!(r.status().as_u16(), 400, "{name} {body}");
    }

    // Kept across a restart of the server.
    let again = start(dir.path()).await;
    let kept: Value = http
        .get(format!("http://{again}/api/layouts"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("json");
    assert_eq!(kept["duo"]["123"]["size"], 1.5);

    let r = http.delete(url("duo")).send().await.expect("delete");
    assert_eq!(r.status().as_u16(), 204);
    let r = http.delete(url("duo")).send().await.expect("delete");
    assert_eq!(r.status().as_u16(), 404);
}
