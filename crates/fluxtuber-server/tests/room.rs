//! The public door and sign-in with Fluxer, against a stand-in Fluxer API: the PKCE challenge
//! matches the verifier, a state works once and only in the browser that started it, bots are
//! refused, the token is revoked, and the door serves nothing of the control page.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_room::NewInvite;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::public::Public;
use fluxtuber_server::redeems::Redeems;
use fluxtuber_server::room::now;
use serde_json::{Value, json};
use std::collections::HashMap;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

const HOST: &str = "tuber.example";

/// What the stand-in Fluxer saw.
#[derive(Default)]
struct Fake {
    challenge: Option<String>,
    used_codes: Vec<String>,
    revoked: u32,
}

type Shared = Arc<Mutex<Fake>>;

async fn token(
    State(fake): State<Shared>,
    Form(form): Form<HashMap<String, String>>,
) -> axum::response::Response {
    use axum::response::IntoResponse as _;
    let mut fake = fake.lock().expect("lock");
    let refuse = |e: &str| (StatusCode::BAD_REQUEST, Json(json!({"error": e}))).into_response();
    if form.get("client_id").map(String::as_str) != Some("123456")
        || form.get("client_secret").map(String::as_str) != Some("client-secret-1")
    {
        return refuse("invalid_client");
    }
    let code = form.get("code").cloned().unwrap_or_default();
    if fake.used_codes.contains(&code) {
        return refuse("invalid_grant");
    }
    fake.used_codes.push(code.clone());
    let verifier = form.get("code_verifier").cloned().unwrap_or_default();
    let made = fluxtuber_room::b64::url(&fluxtuber_room::sha256::sha256(verifier.as_bytes()));
    if Some(made) != fake.challenge {
        return refuse("invalid_grant");
    }
    if form.get("redirect_uri").map(String::as_str)
        != Some("https://tuber.example/auth/fluxer/callback")
    {
        return refuse("invalid_grant");
    }
    Json(json!({"access_token": format!("tok-{code}"), "token_type": "Bearer"})).into_response()
}

async fn userinfo(headers: HeaderMap) -> Json<Value> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let bot = auth.ends_with("tok-bot");
    Json(json!({
        "sub": "777", "id": "777", "username": "petro", "discriminator": "0001",
        "global_name": "Петро", "avatar": null, "bot": bot, "system": false
    }))
}

async fn revoke(State(fake): State<Shared>) -> StatusCode {
    fake.lock().expect("lock").revoked += 1;
    StatusCode::OK
}

async fn fake_fluxer() -> (String, Shared) {
    let fake = Shared::default();
    let app = Router::new()
        .route("/v1/oauth2/token", post(token))
        .route("/v1/oauth2/userinfo", get(userinfo))
        .route("/v1/oauth2/token/revoke", post(revoke))
        .with_state(fake.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
    (format!("http://{addr}"), fake)
}

/// The private address and the public door, with the bot token and client secret set.
async fn start(dir: &std::path::Path, api: &str) -> (String, String, Arc<AppState>) {
    std::fs::write(
        dir.join("fluxer-secrets.json"),
        r#"{"token":"123456.bot-secret","oauth_secret":"client-secret-1","voice_key":"k"}"#,
    )
    .expect("secrets");
    let private: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    let mut public = Public::new(Some(private), Some("127.0.0.1".parse().expect("ip")));
    public.fluxer_api = Some(api.to_owned());
    let state = Arc::new(AppState {
        library: RwLock::new(Library::open(dir).expect("library")),
        hub: Hub::new(),
        access: AccessMode::Private,
        public_host: Some(HOST.into()),
        redeems: Redeems::open(dir, Endpoints::default()).expect("redeems"),
        fluxer: fluxtuber_server::fluxer::Fluxer::open(dir).expect("fluxer"),
        autostart: Err(Unavailable::Container),
        room: fluxtuber_server::room::RoomStore::open(dir).expect("room"),
        public,
    });
    let inside = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let inside_addr = inside.local_addr().expect("addr");
    let serving = state.clone();
    tokio::spawn(async move { axum::serve(inside, router(serving)).await.expect("serve") });
    let door = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let door_addr = door.local_addr().expect("addr");
    let serving = fluxtuber_server::public_http::router(state.clone());
    tokio::spawn(async move {
        axum::serve(
            door,
            serving.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .expect("serve")
    });
    (
        format!("http://{inside_addr}"),
        format!("http://{door_addr}"),
        state,
    )
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

/// A request through the host's Caddy: the public name, over HTTPS.
fn via_caddy(r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    r.header("host", HOST)
        .header("x-forwarded-proto", "https")
        .header("x-forwarded-for", "198.51.100.7")
}

fn location(r: &reqwest::Response) -> String {
    r.headers()["location"]
        .to_str()
        .expect("location")
        .to_owned()
}

fn set_cookie(r: &reqwest::Response, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{name}=")) && !v.contains("Max-Age=0"))
        .map(|v| v.split(';').next().expect("pair")[name.len() + 1..].to_owned())
}

fn query(url: &str, key: &str) -> String {
    url.split_once('?')
        .expect("query")
        .1
        .split('&')
        .find_map(|p| p.strip_prefix(&format!("{key}=")))
        .expect("key")
        .to_owned()
}

/// Starts a sign-in with `invite` and returns the state Fluxer would send back.
async fn begin(http: &reqwest::Client, door: &str, fake: &Shared, invite: &str) -> String {
    let r = via_caddy(http.post(format!("{door}/auth/fluxer/start")))
        .form(&[("invite", invite)])
        .send()
        .await
        .expect("start");
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    let to = location(&r);
    assert!(
        to.contains("/v1/oauth2/authorize?response_type=code&client_id=123456"),
        "{to}"
    );
    assert!(to.contains("scope=identify"), "{to}");
    fake.lock().expect("lock").challenge = Some(query(&to, "code_challenge"));
    let state = query(&to, "state");
    assert_eq!(
        set_cookie(&r, "__Host-ft_pre").as_deref(),
        Some(state.as_str())
    );
    state
}

async fn come_back(
    http: &reqwest::Client,
    door: &str,
    state: &str,
    cookie: &str,
    code: &str,
) -> reqwest::Response {
    via_caddy(http.get(format!(
        "{door}/auth/fluxer/callback?code={code}&state={state}"
    )))
    .header("cookie", format!("__Host-ft_pre={cookie}"))
    .send()
    .await
    .expect("callback")
}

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
        json!({"standing": "waiting", "name": "Петро", "avatar": null})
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
        13,
        "a new public route is a decision: add it here on purpose"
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
