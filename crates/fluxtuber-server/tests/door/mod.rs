//! What the tests of the public door share: a stand-in Fluxer API, a FluxTuber with its door
//! open, and the steps of signing in through the host's Caddy.
#![allow(dead_code)]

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

pub const HOST: &str = "tuber.example";

/// What the stand-in Fluxer saw.
#[derive(Default)]
pub struct Fake {
    pub challenge: Option<String>,
    pub used_codes: Vec<String>,
    pub revoked: u32,
}

pub type Shared = Arc<Mutex<Fake>>;

pub async fn token(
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

pub async fn userinfo(headers: HeaderMap) -> Json<Value> {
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

pub async fn revoke(State(fake): State<Shared>) -> StatusCode {
    fake.lock().expect("lock").revoked += 1;
    StatusCode::OK
}

pub async fn fake_fluxer() -> (String, Shared) {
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
pub async fn start(dir: &std::path::Path, api: &str) -> (String, String, Arc<AppState>) {
    start_named(dir, api, HOST).await
}

/// [`start`] with the door answering to `host` instead of [`HOST`].
pub async fn start_named(
    dir: &std::path::Path,
    api: &str,
    host: &str,
) -> (String, String, Arc<AppState>) {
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
        public_host: Some(host.into()),
        redeems: Redeems::open(dir, Endpoints::default()).expect("redeems"),
        fluxer: fluxtuber_server::fluxer::Fluxer::open(dir).expect("fluxer"),
        autostart: Err(Unavailable::Container),
        room: fluxtuber_server::room::RoomStore::open(dir).expect("room"),
        public,
        local_mic: Default::default(),
        face: Default::default(),
        member_link: fluxtuber_server::member_link::MemberLink::open(dir).expect("link"),
        collab: fluxtuber_server::federation::Collab::open(dir).expect("key"),
        p2p: fluxtuber_server::p2p::P2p::open(dir, "127.0.0.1:0".parse().ok()).expect("p2p"),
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

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

/// A request through the host's Caddy: the public name, over HTTPS.
pub fn via_caddy(r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    r.header("host", HOST)
        .header("x-forwarded-proto", "https")
        .header("x-forwarded-for", "198.51.100.7")
}

pub fn location(r: &reqwest::Response) -> String {
    r.headers()["location"]
        .to_str()
        .expect("location")
        .to_owned()
}

pub fn set_cookie(r: &reqwest::Response, name: &str) -> Option<String> {
    r.headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{name}=")) && !v.contains("Max-Age=0"))
        .map(|v| v.split(';').next().expect("pair")[name.len() + 1..].to_owned())
}

pub fn query(url: &str, key: &str) -> String {
    url.split_once('?')
        .expect("query")
        .1
        .split('&')
        .find_map(|p| p.strip_prefix(&format!("{key}=")))
        .expect("key")
        .to_owned()
}

/// Starts a sign-in with `invite` and returns the state Fluxer would send back.
pub async fn begin(http: &reqwest::Client, door: &str, fake: &Shared, invite: &str) -> String {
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

pub async fn come_back(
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

/// Makes an invite that lets people in at once and signs Петро in through it; the session.
pub async fn member(
    http: &reqwest::Client,
    door: &str,
    fake: &Shared,
    state: &AppState,
    token: &str,
) -> String {
    state
        .room
        .change(|room| {
            room.add_invite(
                token,
                NewInvite {
                    id: format!("auto-{token}"),
                    auto_approve: true,
                    ..Default::default()
                },
                now(),
            )
            .map(|_| ())
        })
        .expect("saved")
        .expect("invite");
    let sign_in = begin(http, door, fake, token).await;
    let back = come_back(http, door, &sign_in, &sign_in, "good").await;
    set_cookie(&back, "__Host-ft_session").expect("session")
}
