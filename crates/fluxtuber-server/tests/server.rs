//! Real-path test: a real server on a real port, a real WebSocket client and real HTTP calls.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, IMPORT_CONTENT_TYPE, UPLOAD_CONTENT_TYPE, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio_tungstenite::tungstenite::Message;

const RIG: &[u8] = include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");

async fn start() -> (String, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start_in(dir.path()).await;
    (host, dir)
}

/// Starts a server on a data folder, as `main` does, and returns its address and state.
async fn start_in(dir: &std::path::Path) -> (String, Arc<AppState>) {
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
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("event in time")
        .expect("stream open")
        .expect("valid frame");
    serde_json::from_str(msg.to_text().expect("text frame")).expect("json")
}

#[tokio::test]
async fn overlay_sees_participant_talk() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");
    assert_eq!(next_json(&mut ws).await["t"], "snapshot");
    assert_eq!(next_json(&mut ws).await["t"], "roster");

    let r = http
        .put(format!("http://{host}/api/participants/42"))
        .json(&json!({"display_name": "Друг", "avatar": "example-rig"}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    assert_eq!(next_json(&mut ws).await, json!({"t": "roster"}));

    let r = http
        .post(format!("http://{host}/api/speaking"))
        .json(&json!({"fluxer_user_id": "42", "speaking": true}))
        .send()
        .await
        .expect("post");
    assert_eq!(r.status(), 204);
    assert_eq!(
        next_json(&mut ws).await,
        json!({"t": "speaking", "fluxer_user_id": "42", "speaking": true})
    );

    let state: Value = http
        .get(format!("http://{host}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(state["speaking"], json!(["42"]));
    assert_eq!(state["participants"][0]["display_name"], "Друг");
}

#[tokio::test]
async fn serves_manifest_and_pictures() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let m: Value = http
        .get(format!("http://{host}/api/avatars/example-rig/manifest"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(m["avatar"]["kind"], "rig");
    let r = http
        .get(format!(
            "http://{host}/api/avatars/example-rig/image?path=images/body.png"
        ))
        .send()
        .await
        .expect("image");
    assert_eq!(r.headers()["content-type"], "image/png");
    assert_eq!(
        r.headers()["cache-control"],
        "no-cache",
        "a replaced avatar shows at once"
    );
    let tag = r.headers()["etag"].clone();
    assert!(r.bytes().await.expect("bytes").starts_with(b"\x89PNG"));
    let again = http
        .get(format!(
            "http://{host}/api/avatars/example-rig/image?path=images/body.png"
        ))
        .header("if-none-match", tag)
        .send()
        .await
        .expect("image again");
    assert_eq!(
        again.status(),
        304,
        "an unchanged picture is not sent again"
    );
    let r = http
        .get(format!(
            "http://{host}/api/avatars/example-rig/image?path=../../etc/passwd"
        ))
        .send()
        .await
        .expect("bad image");
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn upload_needs_the_right_type_and_a_valid_file() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let url = format!("http://{host}/api/avatars");
    let r = http
        .post(&url)
        .header("content-type", "application/octet-stream")
        .body(RIG)
        .send()
        .await
        .expect("post");
    assert_eq!(r.status(), 415);
    let r = http
        .post(&url)
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body("junk")
        .send()
        .await
        .expect("post");
    assert_eq!(r.status(), 422);
    let r = http
        .post(&url)
        .header("content-type", UPLOAD_CONTENT_TYPE)
        .body(RIG)
        .send()
        .await
        .expect("post");
    assert_eq!(r.status(), 201);
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["id"], "avatar");
    assert!(
        body["trimmed"].is_u64(),
        "says how many pictures were trimmed"
    );
}

/// A RahiTuber layer file sent without its pictures.
const RAHI_XML: &[u8] =
    include_bytes!("../../fluxtuber-import/tests/fixtures/rahi_basic/layers.xml");
/// A small PNGTuber Remix avatar written by the independent Python fixture writer.
const REMIX: &[u8] = include_bytes!("../../fluxtuber-import/tests/fixtures/remix_basic.pngRemix");

#[tokio::test]
async fn imports_a_remix_avatar_and_lists_it() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let url = format!("http://{host}/api/import?name=Fox");
    let post = |ct: &'static str, body: &'static [u8]| {
        http.post(&url).header("content-type", ct).body(body).send()
    };
    assert_eq!(
        post(UPLOAD_CONTENT_TYPE, REMIX)
            .await
            .expect("post")
            .status(),
        415
    );
    let r = post(IMPORT_CONTENT_TYPE, b"not an avatar")
        .await
        .expect("post");
    assert_eq!(r.status(), 422);
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["error"], "not_recognised");

    let r = post(IMPORT_CONTENT_TYPE, RAHI_XML).await.expect("post");
    assert_eq!(r.status(), 422);
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["error"], "missing_picture");
    assert!(
        body["picture"].is_string(),
        "the page needs the picture's name"
    );

    let r = post(IMPORT_CONTENT_TYPE, REMIX).await.expect("post");
    assert_eq!(r.status(), 201);
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["source"], "remix");
    assert_eq!(body["id"], "fox");
    assert_eq!(body["warnings"][0]["code"], "extra_states_ignored");

    let manifest: Value = http
        .get(format!("http://{host}/api/avatars/fox/manifest"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(manifest["avatar"]["kind"], "rig");
    assert_eq!(manifest["name"], "Fox");
}

#[tokio::test]
async fn chroma_key_can_be_switched_on_and_off() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("http://{host}/api/import?name=Fox"))
        .header("content-type", IMPORT_CONTENT_TYPE)
        .body(REMIX)
        .send()
        .await
        .expect("import");
    assert_eq!(r.status(), 201);
    let put = |id: &str, body: Value| {
        http.put(format!("http://{host}/api/avatars/{id}/chroma-key"))
            .json(&body)
            .send()
    };
    let green = serde_json::json!({ "color": "#00ff00", "similarity": 0.3 });
    assert_eq!(put("fox", green).await.expect("put").status(), 204);
    let list: Value = http
        .get(format!("http://{host}/api/avatars"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("json");
    let fox = list
        .as_array()
        .expect("array")
        .iter()
        .find(|a| a["id"] == "fox")
        .expect("fox listed");
    assert_eq!(fox["chroma_key"]["similarity"], 0.3);
    assert!(fox["preview"].is_string());

    let bad = serde_json::json!({ "color": "green" });
    assert_eq!(put("fox", bad).await.expect("put").status(), 422);
    let example = serde_json::json!({ "color": "#00ff00" });
    assert_eq!(
        put("example-rig", example).await.expect("put").status(),
        400
    );
    assert_eq!(put("fox", Value::Null).await.expect("put").status(), 204);
}

#[tokio::test]
async fn hit_points_are_kept_in_the_avatar_file() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("http://{host}/api/import?name=Fox"))
        .header("content-type", IMPORT_CONTENT_TYPE)
        .body(REMIX)
        .send()
        .await
        .expect("import");
    assert_eq!(r.status(), 201);
    let put = |id: &str, body: Value| {
        http.put(format!("http://{host}/api/avatars/{id}/anchors"))
            .json(&body)
            .send()
    };
    let face = serde_json::json!({ "face": { "x": 10, "y": 12 } });
    assert_eq!(put("fox", face).await.expect("put").status(), 204);
    let manifest: Value = http
        .get(format!("http://{host}/api/avatars/fox/manifest"))
        .send()
        .await
        .expect("manifest")
        .json()
        .await
        .expect("json");
    assert_eq!(manifest["anchors"]["face"]["y"], 12.0);
    let off = serde_json::json!({ "head": { "x": -5, "y": 0 } });
    assert_eq!(put("fox", off).await.expect("put").status(), 422);
    assert_eq!(
        put("example-rig", Value::Null).await.expect("put").status(),
        400
    );
    assert_eq!(
        put("fox", serde_json::json!({}))
            .await
            .expect("put")
            .status(),
        204
    );
    let manifest: Value = http
        .get(format!("http://{host}/api/avatars/fox/manifest"))
        .send()
        .await
        .expect("manifest")
        .json()
        .await
        .expect("json");
    assert!(
        manifest.get("anchors").is_none(),
        "empty points are dropped"
    );
}

#[tokio::test]
async fn a_changed_avatar_file_keeps_its_id() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("http://{host}/api/import?name=Fox"))
        .header("content-type", IMPORT_CONTENT_TYPE)
        .body(REMIX)
        .send()
        .await
        .expect("import");
    assert_eq!(r.status(), 201);
    let file = http
        .get(format!("http://{host}/api/avatars/fox/file"))
        .send()
        .await
        .expect("export");
    assert_eq!(file.status(), 200);
    let mut archive =
        fluxtuber_format::AvatarArchive::read(&file.bytes().await.expect("bytes")).expect("read");
    archive.manifest.name = "Лис".into();
    let put = |id: &str, body: Vec<u8>| {
        http.put(format!("http://{host}/api/avatars/{id}/file"))
            .header("content-type", "application/x-fluxtuber")
            .body(body)
            .send()
    };
    let changed = archive.write().expect("write");
    assert_eq!(
        put("fox", changed.clone()).await.expect("put").status(),
        204
    );
    let manifest: Value = http
        .get(format!("http://{host}/api/avatars/fox/manifest"))
        .send()
        .await
        .expect("manifest")
        .json()
        .await
        .expect("json");
    assert_eq!(manifest["name"], "Лис");
    assert_eq!(
        put("example-rig", changed.clone())
            .await
            .expect("put")
            .status(),
        400
    );
    assert_eq!(put("nobody", changed).await.expect("put").status(), 400);
    assert_eq!(
        put("fox", b"junk".to_vec()).await.expect("put").status(),
        422
    );
}

#[tokio::test]
async fn a_big_avatar_can_be_shrunk_and_gets_a_new_version() {
    let (host, _dir) = start().await;
    let http = reqwest::Client::new();
    let r = http
        .post(format!("http://{host}/api/import?name=Fox"))
        .header("content-type", IMPORT_CONTENT_TYPE)
        .body(REMIX)
        .send()
        .await
        .expect("import");
    assert_eq!(r.status(), 201);
    let manifest = |http: reqwest::Client| {
        let url = format!("http://{host}/api/avatars/fox/manifest");
        async move {
            let r = http.get(url).send().await.expect("manifest");
            let version = r.headers()["x-avatar-version"]
                .to_str()
                .expect("text")
                .to_owned();
            (version, r.json::<Value>().await.expect("json"))
        }
    };
    let (old_version, old) = manifest(http.clone()).await;
    let width = old["canvas"]["width"].as_u64().expect("width");
    let height = old["canvas"]["height"].as_u64().expect("height");
    let side = width.max(height) / 2;
    let shrink = |id: &str, side: u64| {
        http.post(format!("http://{host}/api/avatars/{id}/shrink"))
            .json(&serde_json::json!({ "side": side }))
            .send()
    };
    let done: Value = shrink("fox", side)
        .await
        .expect("shrink")
        .json()
        .await
        .expect("json");
    assert_eq!(
        done["after"]["width"]
            .as_u64()
            .expect("w")
            .max(done["after"]["height"].as_u64().expect("h")),
        side
    );
    let (new_version, new) = manifest(http.clone()).await;
    assert_ne!(
        new_version, old_version,
        "pages see that the pictures changed"
    );
    assert_eq!(new["canvas"], done["after"]);
    assert_eq!(shrink("fox", 10).await.expect("too small").status(), 422);
    assert_eq!(
        shrink("example-rig", 64).await.expect("built-in").status(),
        400
    );
    assert_eq!(shrink("nobody", 64).await.expect("unknown").status(), 404);
}

#[tokio::test]
async fn refuses_unknown_host_names() {
    let (host, _dir) = start().await;
    let r = reqwest::Client::new()
        .get(format!("http://{host}/api/state"))
        .header("host", "evil.example")
        .send()
        .await
        .expect("get");
    assert_eq!(r.status(), 421);
}

/// A page on another site can make the streamer's browser send a form or a `fetch` here; it
/// changes nothing, while FluxTuber's own pages and programs still do.
#[tokio::test]
async fn refuses_changes_sent_from_other_sites() {
    let (host, _dir) = start().await;
    let client = reqwest::Client::new();
    let approve = |origin: Option<String>| {
        let mut r = client
            .post(format!(
                "http://{host}/api/room/people/1@fluxer.example/approve"
            ))
            .header("content-type", "text/plain");
        if let Some(o) = origin {
            r = r.header("origin", o);
        }
        r.send()
    };
    let refused = approve(Some("https://evil.example".into()))
        .await
        .expect("post");
    assert_eq!(refused.status(), 403);
    let body: Value = refused.json().await.expect("json");
    assert_eq!(body["error"], "other_site");
    // The same from the control page's own address, or from a program, reaches the room.
    for origin in [Some(format!("http://{host}")), None] {
        let r = approve(origin).await.expect("post");
        assert_ne!(r.status(), 403);
    }
    // Reading stays open: a page on another site can not read the answer anyway.
    let r = client
        .get(format!("http://{host}/api/state"))
        .header("origin", "https://evil.example")
        .send()
        .await
        .expect("get");
    assert_eq!(r.status(), 200);
    // Sockets are refused too, since a browser lets any page open one.
    let mut request =
        tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(format!(
            "ws://{host}/ws"
        ))
        .expect("request");
    request
        .headers_mut()
        .insert("origin", "https://evil.example".parse().expect("header"));
    assert!(tokio_tungstenite::connect_async(request).await.is_err());
}

/// Every page loads, and so does every script and style sheet it links to.
#[tokio::test]
async fn pages_and_their_files_are_served() {
    let (host, _dir) = start().await;
    let client = reqwest::Client::new();
    for page in ["/", "/overlay", "/editor"] {
        let r = client
            .get(format!("http://{host}{page}"))
            .send()
            .await
            .expect("page");
        assert_eq!(r.status(), 200, "{page}");
        let html = r.text().await.expect("html");
        let links: Vec<&str> = html
            .split(['"', '\''])
            .filter(|part| part.starts_with("/assets/"))
            .collect();
        assert!(!links.is_empty(), "{page} links no files");
        for link in links {
            let r = client
                .get(format!("http://{host}{link}"))
                .send()
                .await
                .expect("asset");
            assert_eq!(r.status(), 200, "{page} links {link}");
        }
    }
    let control = client
        .get(format!("http://{host}/"))
        .send()
        .await
        .expect("control");
    assert!(
        control
            .text()
            .await
            .expect("html")
            .contains("href=\"/editor\"")
    );
}

#[tokio::test]
async fn an_avatar_nobody_wears_can_be_deleted_and_uploaded_again() {
    let (host, dir) = start().await;
    let http = reqwest::Client::new();
    let base = format!("http://{host}");
    let upload = || {
        http.post(format!("{base}/api/avatars"))
            .header("content-type", UPLOAD_CONTENT_TYPE)
            .body(RIG)
            .send()
    };
    let id = upload()
        .await
        .expect("upload")
        .json::<Value>()
        .await
        .expect("json")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let delete = |id: String| http.delete(format!("{base}/api/avatars/{id}")).send();
    let error = |r: reqwest::Response| async move {
        (
            r.status().as_u16(),
            r.json::<Value>().await.expect("json")["error"].clone(),
        )
    };

    // Worn by someone on the list: refused, with nothing lost.
    http.put(format!("{base}/api/participants/42"))
        .json(&json!({ "display_name": "Друг", "avatar": id }))
        .send()
        .await
        .expect("participant");
    let r = delete(id.clone()).await.expect("delete");
    assert_eq!(error(r).await, (409, json!("avatar_in_use")));
    http.delete(format!("{base}/api/participants/42"))
        .send()
        .await
        .expect("off the list");

    let r = delete(id.clone()).await.expect("delete");
    assert_eq!(r.status(), 204);
    let file = dir.path().join("avatars").join(format!("{id}.fluxtuber"));
    assert!(!file.exists(), "the file is gone");
    let list: Vec<Value> = http
        .get(format!("{base}/api/avatars"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("json");
    assert!(list.iter().all(|a| a["id"] != id.as_str()));
    let r = delete(id.clone()).await.expect("again");
    assert_eq!(error(r).await, (404, json!("unknown_avatar")));
    let r = delete("example-rig".into()).await.expect("built-in");
    assert_eq!(error(r).await, (409, json!("builtin_avatar")));

    // The same file uploaded again comes back under the same id.
    let again = upload()
        .await
        .expect("upload")
        .json::<Value>()
        .await
        .expect("json");
    assert_eq!(again["id"], id.as_str());
}
