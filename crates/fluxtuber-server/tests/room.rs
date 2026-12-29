//! The public door and sign-in with Fluxer, against a stand-in Fluxer API: the PKCE challenge
//! matches the verifier, a state works once and only in the browser that started it, bots are
//! refused, the token is revoked, and the door serves nothing of the control page.

mod door;

use axum::http::StatusCode;
use door::*;
use fluxtuber_room::NewInvite;
use fluxtuber_server::room::now;
use serde_json::{Value, json};

#[tokio::test]
async fn a_friend_signs_in_with_fluxer_through_an_invite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    state
        .room
        .change(|room| {
            room.add_invite(
                "invite-token-1",
                NewInvite {
                    id: "i1".into(),
                    label: "Для Петра".into(),
                    uses: Some(1),
                    ..Default::default()
                },
                now(),
            )
            .map(|_| ())
        })
        .expect("saved")
        .expect("invite");

    // The invite page, with the headers that keep the link to itself.
    let page = via_caddy(http.get(format!("{door}/join/invite-token-1")))
        .send()
        .await
        .expect("page");
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()["referrer-policy"], "no-referrer");
    let invite: Value = via_caddy(http.get(format!("{door}/guest/api/invite/invite-token-1")))
        .send()
        .await
        .expect("invite")
        .json()
        .await
        .expect("json");
    assert_eq!(
        invite,
        json!({"ok": true, "label": "Для Петра", "ready": true})
    );

    // A callback from another browser, without the cookie that started it, is refused and
    // does not use the sign-in up.
    let sign_in = begin(&http, &door, &fake, "invite-token-1").await;
    let stranger = come_back(&http, &door, &sign_in, "someone-else", "good").await;
    assert_eq!(location(&stranger), "/guest?e=expired");
    let back = come_back(&http, &door, &sign_in, &sign_in, "good").await;
    assert_eq!(location(&back), "/guest");
    let session = set_cookie(&back, "__Host-ft_session").expect("session");
    assert_eq!(
        fake.lock().expect("lock").revoked,
        1,
        "the Fluxer token is not kept"
    );
    let again = come_back(&http, &door, &sign_in, &sign_in, "good").await;
    assert_eq!(location(&again), "/guest?e=expired", "a state works once");

    let me: Value = via_caddy(http.get(format!("{door}/guest/api/me")))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("me")
        .json()
        .await
        .expect("json");
    assert_eq!(
        me,
        json!({"standing": "waiting", "name": "Петро", "avatar": null, "mics": true})
    );
    let person = state
        .room
        .read(|room| room.requests[0].profile.person.clone());
    assert!(person.starts_with("777@"), "{person}");
    let file = std::fs::read_to_string(dir.path().join("room.json")).expect("room");
    assert!(
        !file.contains(&session) && !file.contains("invite-token-1"),
        "only hashes"
    );

    // The invite had one sign-in.
    let used: Value = via_caddy(http.get(format!("{door}/guest/api/invite/invite-token-1")))
        .send()
        .await
        .expect("invite")
        .json()
        .await
        .expect("json");
    assert_eq!(used, json!({"ok": false, "reason": "used_up"}));

    // A bot is refused, and its token is revoked all the same.
    state
        .room
        .change(|room| {
            room.add_invite(
                "invite-token-2",
                NewInvite {
                    id: "i2".into(),
                    auto_approve: true,
                    ..Default::default()
                },
                now(),
            )
            .map(|_| ())
        })
        .expect("saved")
        .expect("invite");
    let sign_in = begin(&http, &door, &fake, "invite-token-2").await;
    let bot = come_back(&http, &door, &sign_in, &sign_in, "bot").await;
    assert_eq!(location(&bot), "/guest?e=not_a_person");
    assert_eq!(fake.lock().expect("lock").revoked, 2);

    // Fluxer said no.
    let sign_in = begin(&http, &door, &fake, "invite-token-2").await;
    let no = via_caddy(http.get(format!(
        "{door}/auth/fluxer/callback?error=access_denied&state={sign_in}"
    )))
    .header("cookie", format!("__Host-ft_pre={sign_in}"))
    .send()
    .await
    .expect("callback");
    assert_eq!(location(&no), "/guest?e=declined");

    // Without HTTPS from the proxy there is no sign-in.
    let plain = http
        .post(format!("{door}/auth/fluxer/start"))
        .header("host", HOST)
        .form(&[("invite", "invite-token-2")])
        .send()
        .await
        .expect("start");
    assert_eq!(location(&plain), "/guest?e=needs_https");

    // A form from another site is refused.
    let foreign = via_caddy(http.post(format!("{door}/guest/sign-out")))
        .header("origin", "https://evil.example")
        .send()
        .await
        .expect("post");
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);

    // The private address no longer answers to the public name.
    let inside_by_name = http
        .get(format!("{inside}/api/state"))
        .header("host", HOST)
        .send()
        .await
        .expect("inside");
    assert_eq!(inside_by_name.status(), StatusCode::MISDIRECTED_REQUEST);
}

#[tokio::test]
async fn the_public_door_serves_only_its_own_routes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, _fake) = fake_fluxer().await;
    let (_inside, door, _state) = start(dir.path(), &api).await;
    let http = client();
    for path in [
        "/",
        "/overlay",
        "/mic",
        "/editor",
        "/api/state",
        "/api/avatars",
        "/api/fluxer",
        "/api/backup",
        "/assets/overlay.js",
        "/assets/control.js",
    ] {
        let r = via_caddy(http.get(format!("{door}{path}")))
            .send()
            .await
            .expect("get");
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{path}");
    }
    for path in [
        "/api/health",
        "/guest",
        "/assets/guest.js",
        "/assets/style.css",
    ] {
        let r = via_caddy(http.get(format!("{door}{path}")))
            .send()
            .await
            .expect("get");
        assert_eq!(r.status(), StatusCode::OK, "{path}");
    }
    let health: Value = via_caddy(http.get(format!("{door}/api/health")))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(health, json!({"ok": true}), "no version for strangers");
    let other = http
        .get(format!("{door}/guest"))
        .header("host", "other.example")
        .send()
        .await
        .expect("get");
    assert_eq!(other.status(), StatusCode::MISDIRECTED_REQUEST);
    assert_eq!(
        fluxtuber_server::public_http::ROUTES.len(),
        26,
        "a new public route is a decision: add it here on purpose (22: program pairing, 25: collabs, 26: /join of open rooms)"
    );
}

#[tokio::test]
async fn the_host_makes_invites_and_lets_people_in() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, _state) = start(dir.path(), &api).await;
    let http = client();
    let bad = http
        .put(format!("{inside}/api/room/oauth-secret"))
        .json(&json!({"secret": "short"}))
        .send()
        .await
        .expect("put");
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let made: Value = http
        .post(format!("{inside}/api/room/invites"))
        .json(&json!({"label": "Для Петра", "uses": 1, "hours": 48}))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    let link = made["link"].as_str().expect("link");
    let token = link
        .strip_prefix("https://tuber.example/join/")
        .expect("public link");
    assert!(token.len() >= 32, "{token}");
    let room: Value = http
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    let text = room.to_string();
    assert!(!text.contains(token) && !text.contains("token_hash") && !text.contains("sessions"));
    assert_eq!(room["invites"][0]["label"], "Для Петра");
    assert_eq!(room["invites"][0]["open"], true);
    assert_eq!(room["door"]["ready"], true);
    assert_eq!(
        room["door"]["redirect_uri"],
        "https://tuber.example/auth/fluxer/callback"
    );

    let sign_in = begin(&http, &door, &fake, token).await;
    let back = come_back(&http, &door, &sign_in, &sign_in, "good").await;
    let session = set_cookie(&back, "__Host-ft_session").expect("session");
    let me = |session: String| {
        let http = http.clone();
        let door = door.clone();
        async move {
            via_caddy(http.get(format!("{door}/guest/api/me")))
                .header("cookie", format!("__Host-ft_session={session}"))
                .send()
                .await
                .expect("me")
        }
    };
    let person = "777%40tuber.example";
    let wrong = http
        .post(format!("{inside}/api/room/people/{person}/approve"))
        .send()
        .await
        .expect("post");
    assert_eq!(
        wrong.status(),
        StatusCode::NOT_FOUND,
        "the person is on the home instance"
    );
    let home = room_person(&http, &inside).await;
    let approved = http
        .post(format!("{inside}/api/room/people/{home}/approve"))
        .send()
        .await
        .expect("post");
    assert_eq!(approved.status(), StatusCode::OK);
    let standing: Value = me(session.clone()).await.json().await.expect("json");
    assert_eq!(standing["standing"], "member");

    let banned = http
        .post(format!("{inside}/api/room/people/{home}/ban"))
        .send()
        .await
        .expect("post");
    assert_eq!(banned.status(), StatusCode::OK);
    assert_eq!(
        me(session.clone()).await.status(),
        StatusCode::UNAUTHORIZED,
        "a ban ends the sign-in"
    );
    let room: Value = http
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(room["bans"][0]["name"], "Петро");
    assert_eq!(room["members"], json!([]));
    let unbanned = http
        .post(format!("{inside}/api/room/people/{home}/unban"))
        .send()
        .await
        .expect("post");
    assert_eq!(unbanned.status(), StatusCode::OK);

    let id = room["invites"][0]["id"].as_str().expect("id");
    let gone = http
        .delete(format!("{inside}/api/room/invites/{id}"))
        .send()
        .await
        .expect("delete");
    assert_eq!(gone.status(), StatusCode::OK);
    let log = std::fs::read_to_string(dir.path().join("room-log.jsonl")).expect("log");
    for what in ["invite", "waiting", "approved", "banned", "unbanned"] {
        assert!(
            log.contains(&format!("\"what\":\"{what}\"")),
            "{what}: {log}"
        );
    }
    assert!(!log.contains(token));
}

/// The person who asked, as the host's page names them, made safe for a path.
async fn room_person(http: &reqwest::Client, inside: &str) -> String {
    let room: Value = http
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    room["requests"][0]["person"]
        .as_str()
        .expect("person")
        .replace('@', "%40")
}
