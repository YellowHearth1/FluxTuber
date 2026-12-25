//! This FluxTuber joins a friend's room from the program (DESIGN.md §5.3, §6.2): it pairs with
//! the friend's door, then sends the friend its microphone's talking over the device token.

mod door;

use std::sync::Arc;
use std::time::Duration;

use door::*;
use fluxtuber_room::{NewInvite, Profile};
use fluxtuber_server::http::AppState;
use fluxtuber_server::room::now;
use serde_json::{Value, json};

/// The friend's FluxTuber: its door answers to 127.0.0.1, so plain HTTP on this computer works.
async fn friend(dir: &std::path::Path) -> (String, String, Arc<AppState>) {
    let (api, _fake) = fake_fluxer().await;
    start_named(dir, &api, "127.0.0.1").await
}

/// Lets Петро into the friend's room as if he had signed in; his session cookie.
fn let_in(state: &AppState) -> String {
    state
        .room
        .change(|room| {
            room.add_invite(
                "invite-token-link",
                NewInvite {
                    id: "open".into(),
                    auto_approve: true,
                    ..NewInvite::default()
                },
                now(),
            )
            .ok();
            let profile = Profile {
                person: "777@fluxer.app".parse().expect("person"),
                username: "petro".into(),
                global_name: None,
                avatar: None,
            };
            room.sign_in("invite-token-link", profile, now())
                .expect("in");
            room.add_session("session-of-petro", "777@fluxer.app", now());
        })
        .expect("saved");
    "session-of-petro".into()
}

async fn link_of(http: &reqwest::Client, inside: &str) -> Value {
    http.get(format!("{inside}/api/member-link"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

async fn until(what: &str, mut ok: impl AsyncFnMut() -> bool) {
    for _ in 0..200 {
        if ok().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what} did not happen");
}

#[tokio::test]
async fn the_program_joins_a_friends_room_and_leaves_it() {
    let http = client();
    let friend_dir = tempfile::tempdir().expect("tempdir");
    let (friend_inside, friend_door, friend_state) = friend(friend_dir.path()).await;
    let session = let_in(&friend_state);
    let my_dir = tempfile::tempdir().expect("tempdir");
    let (my_api, _fake) = fake_fluxer().await;
    let (inside, _door, mine) = start(my_dir.path(), &my_api).await;

    let bad = http
        .post(format!("{inside}/api/member-link"))
        .json(&json!({"link": "http://friend.example"}))
        .send()
        .await
        .expect("post");
    assert_eq!(bad.status(), 422, "only HTTPS away from this computer");

    let pairing: Value = http
        .post(format!("{inside}/api/member-link"))
        .json(&json!({"link": format!("{friend_door}/guest"), "device_name": "Ноутбук"}))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert_eq!(pairing["state"], "pairing");
    assert_eq!(pairing["room"], friend_door);
    let code = pairing["code"].as_str().expect("code").to_owned();
    let url = pairing["sign_in_url"].as_str().expect("url").to_owned();
    assert!(
        url.starts_with(&format!("{friend_door}/guest?pair=")),
        "{url}"
    );
    let id = url.rsplit_once("pair=").expect("pair").1.to_owned();

    // The streamer compares the code on the friend's page and says yes.
    let asked: Value = http
        .get(format!("{friend_door}/guest/api/pair/{id}"))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(asked, json!({"code": code, "device_name": "Ноутбук"}));
    let yes = http
        .post(format!("{friend_door}/guest/pair/{id}/approve"))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("post");
    assert_eq!(yes.status(), 204);

    until("the link connects", async || {
        link_of(&http, &inside).await["state"] == "connected"
    })
    .await;
    let view = link_of(&http, &inside).await;
    assert_eq!(view["person"], "777@fluxer.app");
    assert!(!view.to_string().contains("token"), "{view}");
    let saved = std::fs::read_to_string(my_dir.path().join("member-link.json")).expect("saved");
    assert!(saved.contains("\"token\""));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(my_dir.path().join("member-link.json"))
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "only the owner reads the token");
    }
    let room: Value = http
        .get(format!("{friend_inside}/api/room"))
        .send()
        .await
        .expect("room")
        .json()
        .await
        .expect("json");
    assert_eq!(room["devices"][0]["name"], "Ноутбук");
    assert_eq!(room["mics"], json!({"777@fluxer.app": 1}));
    drop(mine);

    // The friend takes the program back: the link stops and forgets the token.
    let device = room["devices"][0]["id"].as_str().expect("id").to_owned();
    http.delete(format!("{friend_inside}/api/room/devices/{device}"))
        .send()
        .await
        .expect("delete");
    until("the link stops", async || {
        link_of(&http, &inside).await["state"] == "failed"
    })
    .await;
    let view = link_of(&http, &inside).await;
    assert_eq!(view["error"], "revoked");
    assert!(view.get("person").is_none(), "{view}");
    let left = http
        .delete(format!("{inside}/api/member-link"))
        .send()
        .await
        .expect("delete");
    assert_eq!(left.status(), 200);
    assert_eq!(link_of(&http, &inside).await, json!({"state": "off"}));
}
