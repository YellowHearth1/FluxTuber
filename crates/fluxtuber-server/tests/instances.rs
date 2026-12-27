//! Fluxer IDs across instances: the full form `123@host`, one stored form per person, and
//! moving the home instance without anyone on the roster or in a rule changing who they are.

use std::sync::Arc;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::fluxer::Fluxer;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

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
    tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("serve") });
    format!("http://127.0.0.1:{}", addr.port())
}

async fn put(http: &reqwest::Client, url: String, body: Value) -> u16 {
    http.put(url)
        .json(&body)
        .send()
        .await
        .expect("put")
        .status()
        .as_u16()
}

async fn get(http: &reqwest::Client, url: String) -> Value {
    http.get(url)
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

fn person(name: &str) -> Value {
    json!({"display_name": name, "avatar": "example-rig", "visible": true})
}

fn roster_ids(state: &Value) -> Vec<String> {
    state["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .map(|p| p["fluxer_user_id"].as_str().expect("id").to_owned())
        .collect()
}

#[tokio::test]
async fn people_keep_who_they_are_when_the_home_instance_moves() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = start_server(dir.path()).await;
    let http = reqwest::Client::new();

    // Home is fluxer.app until the streamer says otherwise.
    let fluxer = get(&http, format!("{base}/api/fluxer")).await;
    assert_eq!(fluxer["home_host"], "fluxer.app");

    // Someone at home, someone on another instance, and the home one written in full: that is
    // the same person as the bare ID, so it is stored short.
    for (id, name) in [
        ("1", "Home"),
        ("2@Chat.Example.org", "Away"),
        ("3@fluxer.app", "Full"),
    ] {
        assert_eq!(
            put(&http, format!("{base}/api/participants/{id}"), person(name)).await,
            204
        );
    }
    let state = get(&http, format!("{base}/api/state")).await;
    assert_eq!(roster_ids(&state), ["1", "2@chat.example.org", "3"]);
    assert_eq!(
        put(
            &http,
            format!("{base}/api/participants/4@bad_host"),
            person("Bad")
        )
        .await,
        400
    );

    let rules = json!([{"reward": "Bonk", "effect": "bonk",
        "target": {"kind": "person", "fluxer_user_id": "1"}}]);
    assert_eq!(
        put(&http, format!("{base}/api/redeems/rules"), rules).await,
        200
    );
    let follow = json!({"fluxer_user_id": "1"});
    assert_eq!(
        put(&http, format!("{base}/api/fluxer/follow"), follow).await,
        200
    );
    // The bot sees only its own instance, so it cannot follow someone elsewhere.
    let elsewhere = json!({"fluxer_user_id": "2@chat.example.org"});
    assert_eq!(
        put(&http, format!("{base}/api/fluxer/follow"), elsewhere).await,
        400
    );

    // Move home to chat.example.org: the old bare IDs now carry fluxer.app, and the person
    // who was "away" is at home and loses the host.
    let address = json!({"instance": "chat.example.org"});
    assert_eq!(
        put(&http, format!("{base}/api/fluxer/address"), address).await,
        200
    );
    let fluxer = get(&http, format!("{base}/api/fluxer")).await;
    assert_eq!(fluxer["home_host"], "chat.example.org");
    assert_eq!(
        fluxer["follow"],
        Value::Null,
        "the old account is not followed"
    );
    let state = get(&http, format!("{base}/api/state")).await;
    assert_eq!(roster_ids(&state), ["1@fluxer.app", "2", "3@fluxer.app"]);
    let redeems = get(&http, format!("{base}/api/redeems")).await;
    assert_eq!(
        redeems["rules"][0]["target"]["fluxer_user_id"],
        "1@fluxer.app"
    );

    // The files say the same after a restart.
    let again = start_server(dir.path()).await;
    let state = get(&http, format!("{again}/api/state")).await;
    assert_eq!(roster_ids(&state), ["1@fluxer.app", "2", "3@fluxer.app"]);
}
