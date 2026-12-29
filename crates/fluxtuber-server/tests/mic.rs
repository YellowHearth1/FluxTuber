//! The microphone page's socket and its hotkeys: hold to talk and switching the microphone
//! reach an open page, and nothing is sent when no page is open.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::Message;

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
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("message in time")
            .expect("stream open")
            .expect("valid frame");
        if let Message::Text(text) = msg {
            return serde_json::from_str(&text).expect("json");
        }
    }
}

#[tokio::test]
async fn hotkeys_reach_the_open_microphone_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_with_state(dir.path()).await;
    let http = reqwest::Client::new();
    let control = |body: Value| {
        http.post(format!("http://{host}/api/people/42/mic"))
            .json(&body)
            .send()
    };
    let r = control(json!({ "hold": true })).await.expect("no page");
    assert_eq!(r.status(), 404);
    assert_eq!(
        r.json::<Value>().await.expect("json")["error"],
        "no_mic_page"
    );

    let (mut page, _) = tokio_tungstenite::connect_async(format!("ws://{host}/api/mic"))
        .await
        .expect("socket");
    // The page speaks for 42 first, so the server knows the page is there.
    page.send(Message::Text(
        json!({ "t": "mic", "fluxer_user_id": "42", "speaking": true, "level": 0.5 })
            .to_string()
            .into(),
    ))
    .await
    .expect("send");
    for _ in 0..50 {
        if state.hub.is_speaking("42") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(state.hub.is_speaking("42"), "the page made 42 talk");

    let r = control(json!({ "hold": true })).await.expect("hold");
    assert_eq!(r.status(), 204);
    assert_eq!(
        next_json(&mut page).await,
        json!({ "t": "mic_control", "fluxer_user_id": "42", "hold": true })
    );
    let r = control(json!({ "mute": "flip" })).await.expect("flip");
    assert_eq!(r.status(), 204);
    assert_eq!(
        next_json(&mut page).await,
        json!({ "t": "mic_control", "fluxer_user_id": "42", "mute": "flip" })
    );
    assert_eq!(control(json!({})).await.expect("empty").status(), 400);
    assert!(
        control(json!({ "mute": "sideways" }))
            .await
            .expect("bad")
            .status()
            .is_client_error()
    );

    // Closing the page makes the person quiet.
    page.close(None).await.expect("close");
    for _ in 0..50 {
        if !state.hub.is_speaking("42") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!state.hub.is_speaking("42"), "quiet once the page closed");
}

#[tokio::test]
async fn the_person_chooses_which_source_their_avatar_follows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_with_state(dir.path()).await;
    let http = reqwest::Client::new();
    let choose = |voice: &'static str| {
        http.put(format!("http://{host}/api/participants/42"))
            .json(&json!({ "display_name": "Ліна", "avatar": "example-rig", "voice": voice }))
            .send()
    };
    assert_eq!(choose("fluxer").await.expect("put").status(), 204);
    let (mut page, _) = tokio_tungstenite::connect_async(format!("ws://{host}/api/mic"))
        .await
        .expect("socket");
    page.send(Message::Text(
        json!({ "t": "mic", "fluxer_user_id": "42", "speaking": true, "level": 0.5 })
            .to_string()
            .into(),
    ))
    .await
    .expect("send");
    let heard = |want: bool| {
        let state = state.clone();
        async move {
            for _ in 0..50 {
                if state.hub.is_speaking("42") == want {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            false
        }
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(heard(false).await, "only Fluxer voice counts");
    assert_eq!(choose("mic").await.expect("put").status(), 204);
    assert!(heard(true).await, "now the microphone page counts");
    let roster: Value = http
        .get(format!("http://{host}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(roster["participants"][0]["voice"], "mic");
    // Left out, the choice stays as it was.
    let r = http
        .put(format!("http://{host}/api/participants/42"))
        .json(&json!({ "display_name": "Ліна", "avatar": "example-rig" }))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    assert!(heard(true).await);
    assert_eq!(choose("loud").await.expect("put").status(), 422);
}

#[tokio::test]
async fn the_program_microphone_checks_its_settings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start_with_state(dir.path()).await;
    let http = reqwest::Client::new();
    let put = |body: Value| {
        http.put(format!("http://{host}/api/local-mic"))
            .json(&body)
            .send()
    };
    let r = put(json!({ "enabled": false, "threshold": 2.0 }))
        .await
        .expect("put");
    assert!(r.status().is_client_error(), "threshold beyond 1");
    let r = put(json!({ "enabled": true })).await.expect("put");
    assert!(r.status().is_client_error(), "nobody to speak for");
    let r = put(json!({ "enabled": false, "person": "bad id" }))
        .await
        .expect("put");
    assert_eq!(r.status(), 400);
    let r = put(json!({ "enabled": false, "person": "42", "threshold": 0.5, "hold_ms": 400 }))
        .await
        .expect("put");
    assert_eq!(r.status(), 200);
    let view: Value = r.json().await.expect("json");
    assert_eq!(view["settings"]["person"], "42");
    assert_eq!(view["settings"]["threshold"], 0.5);
    assert_eq!(view["status"]["listening"], false);
    assert_eq!(view["available"], cfg!(feature = "local-mic"));
    assert_eq!(view["quiet"]["measuring"], false);
    let r = http
        .post(format!("http://{host}/api/local-mic/quiet"))
        .send()
        .await
        .expect("post");
    assert_eq!(
        r.status(),
        409,
        "the quiet is measured only while the microphone listens"
    );
}
