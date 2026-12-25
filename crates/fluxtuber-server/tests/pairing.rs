//! A guest's own FluxTuber program pairs with the room through the browser, then talks with
//! its device token (docs/instance-voice/DESIGN.md §5.3).

mod door;

use axum::http::StatusCode;
use door::*;
use serde_json::{Value, json};

async fn post_json(http: &reqwest::Client, url: String, body: Value) -> reqwest::Response {
    via_caddy(http.post(url))
        .json(&body)
        .send()
        .await
        .expect("post")
}

/// The program's microphone socket: no cookie, no page origin, only its token.
async fn device_socket(
    door: &str,
    token: &str,
) -> Result<
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    tokio_tungstenite::tungstenite::Error,
> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let url = format!("{}/guest/ws", door.replace("http://", "ws://"));
    let mut request = url.into_client_request().expect("request");
    let h = request.headers_mut();
    h.insert("host", HOST.parse().expect("host"));
    h.insert("x-forwarded-proto", "https".parse().expect("proto"));
    h.insert(
        "authorization",
        format!("Bearer {token}").parse().expect("bearer"),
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

#[tokio::test]
async fn a_guests_program_pairs_through_the_browser_and_talks() {
    use futures_util::SinkExt as _;
    use tokio_tungstenite::tungstenite::Message;
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (inside, door, state) = start(dir.path(), &api).await;
    let http = client();

    // 1. The program asks to pair and gets a code to show and an address to open.
    let started: Value = post_json(
        &http,
        format!("{door}/guest/pair"),
        json!({"device_name": "Ноутбук\u{7}", "invite": "invite-token-pair"}),
    )
    .await
    .json()
    .await
    .expect("json");
    let id = started["pair_id"].as_str().expect("id").to_owned();
    let secret = started["pair_secret"].as_str().expect("secret").to_owned();
    let code = started["code"].as_str().expect("code").to_owned();
    assert_eq!(
        started["sign_in_url"],
        format!("https://{HOST}/join/invite-token-pair?pair={id}")
    );
    let collect = |secret: String| {
        post_json(
            &http,
            format!("{door}/guest/pair/collect"),
            json!({"pair_id": id, "pair_secret": secret}),
        )
    };
    let waiting: Value = collect(secret.clone()).await.json().await.expect("json");
    assert_eq!(waiting, json!({"state": "waiting"}));
    let wrong: Value = collect("guess".into()).await.json().await.expect("json");
    assert_eq!(wrong, json!({"state": "gone"}), "the secret must match");

    // 2. In the browser the guest signs in and sees the same code and name.
    let session = member(&http, &door, &fake, &state, "invite-token-pair").await;
    let cookie = format!("__Host-ft_session={session}");
    let shown: Value = via_caddy(http.get(format!("{door}/guest/api/pair/{id}")))
        .header("cookie", &cookie)
        .send()
        .await
        .expect("show")
        .json()
        .await
        .expect("json");
    assert_eq!(shown, json!({"code": code, "device_name": "Ноутбук"}));
    let stranger = via_caddy(http.post(format!("{door}/guest/pair/{id}/approve")))
        .send()
        .await
        .expect("post");
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    let yes = via_caddy(http.post(format!("{door}/guest/pair/{id}/approve")))
        .header("cookie", &cookie)
        .header("origin", format!("https://{HOST}"))
        .send()
        .await
        .expect("approve");
    assert_eq!(yes.status(), StatusCode::NO_CONTENT);

    // 3. The program collects its token, once.
    let approved: Value = collect(secret.clone()).await.json().await.expect("json");
    assert_eq!(approved["state"], "approved");
    assert_eq!(approved["person"], "777@fluxer.app");
    let token = approved["device_token"].as_str().expect("token").to_owned();
    let again: Value = collect(secret).await.json().await.expect("json");
    assert_eq!(
        again,
        json!({"state": "gone"}),
        "a token is handed out once"
    );
    let room: Value = http
        .get(format!("{inside}/api/room"))
        .send()
        .await
        .expect("room")
        .json()
        .await
        .expect("json");
    let device = &room["devices"][0];
    assert_eq!(device["name"], "Ноутбук");
    assert_eq!(device["person"], "777@fluxer.app");
    assert!(
        !room.to_string().contains(&token),
        "the host never sees the token"
    );
    assert!(device.get("hash").is_none());

    // The program talks with its token alone.
    assert!(device_socket(&door, "not-a-token").await.is_err());
    let mut socket = device_socket(&door, &token).await.expect("socket");
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "member"})
    );
    socket
        .send(Message::Text(r#"{"t":"sp","on":true,"lv":5}"#.into()))
        .await
        .expect("send");
    let mut talking = false;
    for _ in 0..50 {
        let now: Value = http
            .get(format!("{inside}/api/state"))
            .send()
            .await
            .expect("state")
            .json()
            .await
            .expect("json");
        if now["speaking"] == json!(["777"]) {
            talking = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(talking, "the guest talks through their program");

    // The host takes the program back: its socket says so and closes.
    let device_id = device["id"].as_str().expect("id");
    let revoked = http
        .delete(format!("{inside}/api/room/devices/{device_id}"))
        .send()
        .await
        .expect("delete");
    assert_eq!(revoked.status(), StatusCode::OK);
    assert_eq!(
        next_text(&mut socket).await,
        json!({"t": "status", "standing": "revoked"})
    );
    assert!(device_socket(&door, &token).await.is_err());
}

#[tokio::test]
async fn a_guest_can_say_no_to_a_pairing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (api, fake) = fake_fluxer().await;
    let (_inside, door, state) = start(dir.path(), &api).await;
    let http = client();
    let started: Value = post_json(&http, format!("{door}/guest/pair"), json!({}))
        .await
        .json()
        .await
        .expect("json");
    let id = started["pair_id"].as_str().expect("id").to_owned();
    assert_eq!(
        started["sign_in_url"],
        format!("https://{HOST}/guest?pair={id}")
    );
    let bad = post_json(
        &http,
        format!("{door}/guest/pair"),
        json!({"invite": "../x"}),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let session = member(&http, &door, &fake, &state, "invite-token-no").await;
    let no = via_caddy(http.post(format!("{door}/guest/pair/{id}/deny")))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("deny");
    assert_eq!(no.status(), StatusCode::NO_CONTENT);
    let answer: Value = post_json(
        &http,
        format!("{door}/guest/pair/collect"),
        json!({"pair_id": id, "pair_secret": started["pair_secret"]}),
    )
    .await
    .json()
    .await
    .expect("json");
    assert_eq!(answer, json!({"state": "denied"}));
    let gone = via_caddy(http.get(format!("{door}/guest/api/pair/{id}")))
        .header("cookie", format!("__Host-ft_session={session}"))
        .send()
        .await
        .expect("show");
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
}
