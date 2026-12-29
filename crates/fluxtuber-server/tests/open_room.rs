//! Open and moderated rooms: the public door's lasting page `/join` leads to the invite every
//! visitor may use, which lets people straight in or has them wait for the host; a private room
//! has no such page.

mod door;

use axum::http::StatusCode;
use door::*;
use fluxtuber_room::DoorMode;
use fluxtuber_server::open_door;
use fluxtuber_server::room::now;

async fn open_as(state: &fluxtuber_server::http::AppState, mode: DoorMode) -> String {
    let token = open_door::set_up(&state.room, mode, now())
        .expect("set up")
        .expect("a token");
    state.public.set_door(Some(token.clone()));
    token
}

#[tokio::test]
async fn a_private_room_has_no_join_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, _fake) = fake_fluxer().await;
    let (inside, door, _state) = start(dir.path(), &api).await;
    let r = via_caddy(client().get(format!("{door}/join")))
        .send()
        .await
        .expect("get");
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    let view: serde_json::Value = client()
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("room")
        .json()
        .await
        .expect("json");
    assert!(view["door"]["join_page"].is_null());
}

#[tokio::test]
async fn in_a_moderated_room_anyone_signs_in_on_the_join_page_and_waits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    // The host turns the page on in the Room settings.
    let view: serde_json::Value = http
        .put(format!("{inside}/api/room/settings"))
        .json(&serde_json::json!({"review_avatars": true, "max_members": 25, "door": "moderated"}))
        .send()
        .await
        .expect("settings")
        .json()
        .await
        .expect("json");
    assert_eq!(view["settings"]["door"], "moderated");
    assert_eq!(view["door"]["join_page"], "https://tuber.example/join");
    assert_eq!(view["door"]["door_from_command_line"], false);
    let token = state.public.door().expect("the page is open");
    // Saving the other settings again keeps the same page.
    http.put(format!("{inside}/api/room/settings"))
        .json(&serde_json::json!({"review_avatars": false, "max_members": 25, "door": "moderated"}))
        .send()
        .await
        .expect("settings");
    assert_eq!(state.public.door().as_deref(), Some(token.as_str()));
    let r = via_caddy(http.get(format!("{door}/join")))
        .send()
        .await
        .expect("get");
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(location(&r), format!("/join/{token}"));
    let page = via_caddy(http.get(format!("{door}{}", location(&r))))
        .send()
        .await
        .expect("page");
    assert_eq!(page.status(), StatusCode::OK);
    let sign_in = begin(&http, &door, &fake, &token).await;
    let back = come_back(&http, &door, &sign_in, &sign_in, "good").await;
    assert_eq!(back.status(), StatusCode::SEE_OTHER);
    state.room.read(|room| {
        assert_eq!(room.requests.len(), 1, "waits for the host");
        assert!(room.members.is_empty());
    });
}

#[tokio::test]
async fn in_an_open_room_people_come_straight_in_and_a_new_run_changes_the_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (_inside, door, state) = start(dir.path(), &api).await;
    let first = open_as(&state, DoorMode::Open).await;
    let token = open_as(&state, DoorMode::Open).await;
    let http = client();
    let r = via_caddy(http.post(format!("{door}/auth/fluxer/start")))
        .form(&[("invite", first.as_str())])
        .send()
        .await
        .expect("start");
    assert!(
        location(&r).starts_with("/guest?e="),
        "the last run's page is closed: {}",
        location(&r)
    );
    let sign_in = begin(&http, &door, &fake, &token).await;
    come_back(&http, &door, &sign_in, &sign_in, "good").await;
    state.room.read(|room| {
        assert_eq!(room.members.len(), 1, "an open room lets people in");
        assert!(room.requests.is_empty());
    });
}

#[tokio::test]
async fn closing_the_page_in_the_settings_closes_it_at_once() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, _fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    let put = |mode: &str| {
        http.put(format!("{inside}/api/room/settings"))
            .json(&serde_json::json!({"review_avatars": true, "max_members": 25, "door": mode}))
            .send()
    };
    put("open").await.expect("open");
    let token = state.public.door().expect("open");
    put("off").await.expect("off");
    assert_eq!(state.public.door(), None);
    let r = via_caddy(http.get(format!("{door}/join")))
        .send()
        .await
        .expect("get");
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    state
        .room
        .read(|room| assert!(room.check_invite(&token, now()).is_err()));
}
