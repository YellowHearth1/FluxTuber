//! What members do in the room: send their own avatar, which the host checks, and talk with
//! their own microphone, which sends only whether they talk and how loud.

mod door;

use axum::http::StatusCode;
use door::*;
use fluxtuber_room::NewInvite;
use fluxtuber_server::room::now;
use serde_json::{Value, json};

const RIG: &[u8] = include_bytes!("../assets/rig.fluxtuber");

#[tokio::test]
async fn a_guest_sends_an_avatar_and_the_host_checks_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    state
        .room
        .change(|room| {
            room.add_invite(
                "invite-token-3",
                NewInvite {
                    id: "i3".into(),
                    auto_approve: true,
                    ..Default::default()
                },
                now(),
            )
            .map(|_| ())
        })
        .expect("saved")
        .expect("invite");
    let sign_in = begin(&http, &door, &fake, "invite-token-3").await;
    let back = come_back(&http, &door, &sign_in, &sign_in, "good").await;
    let session = set_cookie(&back, "__Host-ft_session").expect("session");
    let send = |body: Vec<u8>| {
        via_caddy(http.put(format!("{door}/guest/avatar")))
            .header("cookie", format!("__Host-ft_session={session}"))
            .header("content-type", "application/x-fluxtuber")
            .body(body)
    };
    let broken = send(b"PK not an avatar".to_vec())
        .send()
        .await
        .expect("put");
    assert_eq!(broken.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let sent: Value = send(RIG.to_vec())
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(sent, json!({"review": "pending"}));
    let roster = |http: reqwest::Client, inside: String| async move {
        http.get(format!("{inside}/api/state"))
            .send()
            .await
            .expect("state")
            .json::<Value>()
            .await
            .expect("json")["participants"]
            .clone()
    };
    assert_eq!(
        roster(http.clone(), inside.clone()).await,
        json!([]),
        "nothing shows before the check"
    );

    let person = "777%40fluxer.app";
    let pending: Value = http
        .get(format!("{inside}/api/room/people/{person}/avatar/pending"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    let first = pending["images"][0].as_str().expect("an image").to_owned();
    let picture = http
        .get(format!(
            "{inside}/api/room/people/{person}/avatar/pending/image"
        ))
        .query(&[("path", first.as_str())])
        .send()
        .await
        .expect("get");
    assert_eq!(picture.status(), StatusCode::OK);
    let review_page = http
        .get(format!("{inside}/room-review"))
        .send()
        .await
        .expect("page");
    assert_eq!(review_page.status(), StatusCode::OK);

    let shown = http
        .post(format!("{inside}/api/room/people/{person}/avatar/show"))
        .send()
        .await
        .expect("post");
    assert_eq!(shown.status(), StatusCode::OK);
    let list = roster(http.clone(), inside.clone()).await;
    assert_eq!(
        list[0]["fluxer_user_id"], "777",
        "the home instance's short form"
    );
    assert_eq!(list[0]["display_name"], "Петро");
    let avatar = list[0]["avatar"].as_str().expect("avatar").to_owned();
    assert!(avatar.starts_with("guest-"), "{avatar}");
    let me: Value = via_caddy(http.get(format!("{door}/guest/api/me")))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("me")
        .json()
        .await
        .expect("json");
    assert_eq!(me["avatar"]["review"], "shown");
    let again = http
        .post(format!("{inside}/api/room/people/{person}/avatar/show"))
        .send()
        .await
        .expect("post");
    assert_eq!(again.status(), StatusCode::NOT_FOUND, "nothing waits now");

    // Sending a member out takes them and their avatar off the list.
    let kicked = http
        .post(format!("{inside}/api/room/people/{person}/kick"))
        .send()
        .await
        .expect("post");
    assert_eq!(kicked.status(), StatusCode::OK);
    assert_eq!(roster(http.clone(), inside.clone()).await, json!([]));
    let avatars: Value = http
        .get(format!("{inside}/api/avatars"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert!(
        !avatars.to_string().contains(&avatar),
        "the guest's avatar is gone"
    );
    let late = send(RIG.to_vec()).send().await.expect("put");
    assert_eq!(
        late.status(),
        StatusCode::UNAUTHORIZED,
        "the sign-in ended with the kick"
    );
}

/// Opens the microphone socket of the door as the guest page behind Caddy would.
async fn mic(
    door: &str,
    session: &str,
    origin: &str,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    tokio_tungstenite::tungstenite::Error,
> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let url = format!("{}/guest/ws", door.replace("http://", "ws://"));
    let mut request = url.into_client_request().expect("request");
    let h = request.headers_mut();
    h.insert("host", HOST.parse().expect("host"));
    h.insert("origin", origin.parse().expect("origin"));
    h.insert("x-forwarded-proto", "https".parse().expect("proto"));
    h.insert(
        "cookie",
        format!("__Host-ft_session={session}")
            .parse()
            .expect("cookie"),
    );
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _)| socket)
}

async fn next_text<S>(socket: &mut S) -> Value
where
    S: futures_util::Stream<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    use futures_util::StreamExt as _;
    loop {
        let message = tokio::time::timeout(std::time::Duration::from_secs(10), socket.next())
            .await
            .expect("in time")
            .expect("open")
            .expect("frame");
        if let tokio_tungstenite::tungstenite::Message::Text(text) = message {
            return serde_json::from_str(&text).expect("json");
        }
    }
}

async fn state_of(http: &reqwest::Client, inside: &str) -> Value {
    http.get(format!("{inside}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json")
}

#[tokio::test]
async fn a_guest_talks_with_their_own_microphone() {
    use futures_util::SinkExt as _;
    use tokio_tungstenite::tungstenite::Message;
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    let session = member(&http, &door, &fake, &state, "invite-token-mic").await;

    let foreign = mic(&door, &session, "https://evil.example").await;
    assert!(foreign.is_err(), "a page on another site may not talk");
    let stranger = mic(&door, "not-a-session", "https://tuber.example").await;
    assert!(stranger.is_err(), "nobody who is not signed in may talk");

    let mut socket = mic(&door, &session, "https://tuber.example")
        .await
        .expect("socket");
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "member"})
    );
    socket
        .send(Message::Text(r#"{"t":"sp","on":true,"lv":9}"#.into()))
        .await
        .expect("send");
    let mut talking = false;
    for _ in 0..50 {
        let now = state_of(&http, &inside).await;
        if now["speaking"] == json!(["777"]) {
            assert!(
                now["presence"]["in_voice"]
                    .as_array()
                    .expect("in voice")
                    .contains(&json!("777"))
            );
            talking = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(talking, "the guest talks on stream");
    let room: Value = http
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("room")
        .json()
        .await
        .expect("json");
    assert_eq!(
        room["mics"],
        json!({"777@fluxer.app": 1}),
        "the host sees the guest's microphone"
    );

    // A microphone that says nothing more for 2 s is taken as gone quiet; saying it again
    // brings the mouth back.
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    assert_eq!(state_of(&http, &inside).await["speaking"], json!(["777"]));
    let mut gone_quiet = false;
    for _ in 0..100 {
        if state_of(&http, &inside).await["speaking"] == json!([]) {
            gone_quiet = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(gone_quiet, "a silent microphone falls quiet");
    socket
        .send(Message::Text(r#"{"t":"sp","on":true,"lv":9}"#.into()))
        .await
        .expect("send");
    let mut again = false;
    for _ in 0..50 {
        if state_of(&http, &inside).await["speaking"] == json!(["777"]) {
            again = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(again, "talking again");

    // Three devices at most.
    let second = mic(&door, &session, "https://tuber.example")
        .await
        .expect("2");
    let third = mic(&door, &session, "https://tuber.example")
        .await
        .expect("3");
    assert!(
        mic(&door, &session, "https://tuber.example").await.is_err(),
        "a fourth device waits"
    );
    drop((second, third));

    // Sent out: the socket says so and closes, and the guest falls quiet.
    let kicked = http
        .post(format!("{inside}/api/room/people/777%40fluxer.app/kick"))
        .send()
        .await
        .expect("kick");
    assert_eq!(kicked.status(), StatusCode::OK);
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "outside"})
    );
    let mut quiet = false;
    for _ in 0..100 {
        if state_of(&http, &inside).await["speaking"] == json!([]) {
            quiet = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(quiet, "nobody talks after the guest went");
}

#[tokio::test]
async fn the_host_can_take_no_guest_microphones() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    let session = member(&http, &door, &fake, &state, "invite-token-mics-off").await;
    let mut socket = mic(&door, &session, "https://tuber.example")
        .await
        .expect("socket");
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "member"})
    );
    let off = http
        .put(format!("{inside}/api/room/settings"))
        .json(&json!({"review_avatars": true, "max_members": 25, "guest_mics": false}))
        .send()
        .await
        .expect("settings");
    assert_eq!(off.status(), StatusCode::OK);
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "member", "mics": false}),
        "an open microphone is told and closed"
    );
    assert!(
        mic(&door, &session, "https://tuber.example").await.is_err(),
        "and no new one opens"
    );
    // Settings sent without the switch keep it as it is.
    let keep = http
        .put(format!("{inside}/api/room/settings"))
        .json(&json!({"review_avatars": false, "max_members": 25}))
        .send()
        .await
        .expect("settings");
    let view: Value = keep.json().await.expect("json");
    assert_eq!(view["settings"]["guest_mics"], false);
}

#[tokio::test]
async fn a_guest_can_stay_out_of_linked_rooms() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (_inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    let session = member(&http, &door, &fake, &state, "invite-token-share").await;
    let cookie = format!("__Host-ft_session={session}");
    let me = |http: reqwest::Client, door: String, cookie: String| async move {
        via_caddy(http.get(format!("{door}/guest/api/me")))
            .header("cookie", cookie)
            .send()
            .await
            .expect("me")
            .json::<Value>()
            .await
            .expect("json")
    };
    assert_eq!(
        me(http.clone(), door.clone(), cookie.clone()).await["share_linked"],
        true,
        "on unless they say no"
    );
    let stranger = via_caddy(http.post(format!("{door}/guest/api/share")))
        .json(&json!({"on": false}))
        .send()
        .await
        .expect("post");
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    let no = via_caddy(http.post(format!("{door}/guest/api/share")))
        .header("cookie", &cookie)
        .header("origin", format!("https://{HOST}"))
        .json(&json!({"on": false}))
        .send()
        .await
        .expect("post");
    assert_eq!(no.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        me(http.clone(), door.clone(), cookie.clone()).await["share_linked"],
        false
    );
}
