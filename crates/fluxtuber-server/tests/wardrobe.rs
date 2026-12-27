//! A person's avatars to switch between (`wardrobe`): kept when a page leaves it out, stepped
//! through by one button and by a reward for a while, and cleaned up when an avatar is deleted.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, UPLOAD_CONTENT_TYPE, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

const RIG: &[u8] = include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");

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

#[tokio::test]
async fn a_person_steps_through_their_avatars() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start_with_state(dir.path()).await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");
    let r = http
        .post(format!("{base}/api/avatars"))
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(RIG)
        .send()
        .await
        .expect("upload");
    let own = r.json::<Value>().await.expect("json")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let put = |body: Value| {
        http.put(format!("{base}/api/participants/42"))
            .json(&body)
            .send()
    };
    let r = put(json!({ "display_name": "Друг", "avatar": "example-rig",
                        "wardrobe": [own, "example-frames"] }))
    .await
    .expect("participant");
    assert_eq!(r.status(), 204);
    let r = put(json!({ "display_name": "Друг", "avatar": "example-rig",
                        "wardrobe": ["example-frames", "example-frames"] }))
    .await
    .expect("twice");
    assert_eq!(r.status(), 400, "an avatar listed twice is refused");
    // A page that knows nothing of the wardrobe keeps it.
    let r = put(json!({ "display_name": "Друзяка", "avatar": "example-rig" }))
        .await
        .expect("rename");
    assert_eq!(r.status(), 204);
    let roster = |state: &Arc<AppState>| {
        let state = state.clone();
        async move { state.library.read().await.roster()[0].clone() }
    };
    assert_eq!(
        roster(&state).await.wardrobe,
        [own.as_str(), "example-frames"]
    );

    let next = || {
        http.post(format!("{base}/api/people/42/avatar/next"))
            .json(&json!({}))
            .send()
    };
    let worn = |r: reqwest::Response| async move {
        r.json::<Value>().await.expect("json")["avatar"].clone()
    };
    assert_eq!(worn(next().await.expect("next")).await, json!(own));
    assert_eq!(
        worn(next().await.expect("next")).await,
        json!("example-frames")
    );
    assert_eq!(
        worn(next().await.expect("next")).await,
        json!(own),
        "round the list"
    );

    // A reward puts on the next one for a second, then the one before comes back.
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(
            &json!([{ "reward": "Інший", "effect": "", "target": { "kind": "everyone" },
                        "mood": { "next_avatar": true, "seconds": 1 } }]),
        )
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 200);
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(
            &json!([{ "reward": "Х", "effect": "", "target": { "kind": "everyone" },
                        "mood": { "next_avatar": true, "expression": "sad" } }]),
        )
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 400, "one change per rule");
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(
            &json!([{ "reward": "Інший", "effect": "", "target": { "kind": "everyone" },
                        "mood": { "next_avatar": true, "seconds": 1 } }]),
        )
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 200);
    let send = fluxtuber_server::redeems::sender(&state);
    send.send(fluxtuber_redeems::Redemption {
        source: fluxtuber_redeems::Source::Twitch,
        id: "1".into(),
        reward_id: "R".into(),
        reward_title: "Інший".into(),
        viewer: "Ann".into(),
        input: String::new(),
        happened: Default::default(),
    })
    .await
    .expect("send");
    let mut seen = None;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let avatar = roster(&state).await.avatar;
        if avatar != own {
            seen = Some(avatar);
            break;
        }
    }
    assert_eq!(
        seen.as_deref(),
        Some("example-frames"),
        "the reward put on the next one"
    );
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(
        roster(&state).await.avatar,
        own,
        "and the one before came back"
    );

    // A deleted avatar leaves every wardrobe; the one worn can not be deleted.
    let r = http
        .post(format!("{base}/api/people/42/avatar/next"))
        .json(&json!({}))
        .send()
        .await;
    assert_eq!(worn(r.expect("next")).await, json!("example-frames"));
    let r = http
        .delete(format!("{base}/api/avatars/{own}"))
        .send()
        .await
        .expect("delete");
    assert!(r.status().is_success(), "{}", r.status());
    assert_eq!(roster(&state).await.wardrobe, ["example-frames"]);
    let r = next().await.expect("next");
    assert_eq!(worn(r).await, Value::Null, "nothing else to switch to");
}
