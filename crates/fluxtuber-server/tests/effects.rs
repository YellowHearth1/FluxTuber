//! Real-path test of the effects library: a real server with an empty data folder, effect
//! files sent over HTTP like the window and the control page send them.

use std::collections::BTreeMap;
use std::sync::Arc;

use fluxtuber_format::effect::{EffectFile, read_manifest};
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::effects_http::EFFECT_CONTENT_TYPE;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

const RAIN: &str = include_str!("../../../docs/effects/examples/gif-tomato-rain.json");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest of a picture";
const GIF: &[u8] = b"GIF89a rest of a picture";
const OGG: &[u8] = b"OggS rest of a sound";

async fn start_in(dir: &std::path::Path) -> String {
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
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("serve") });
    format!("http://127.0.0.1:{}", addr.port())
}

fn rain_file(manifest: &str) -> Vec<u8> {
    let media = BTreeMap::from([
        ("images/tomato.gif".to_owned(), GIF.to_vec()),
        ("images/splat.png".to_owned(), PNG.to_vec()),
        ("sounds/splat.ogg".to_owned(), OGG.to_vec()),
    ]);
    EffectFile {
        manifest: read_manifest(manifest.as_bytes()).expect("manifest"),
        manifest_bytes: manifest.as_bytes().to_vec(),
        media,
    }
    .write()
    .expect("write")
}

async fn upload(http: &reqwest::Client, base: &str, bytes: Vec<u8>) -> reqwest::Response {
    http.post(format!("{base}/api/effects/import"))
        .header("content-type", EFFECT_CONTENT_TYPE)
        .body(bytes)
        .send()
        .await
        .expect("import")
}

async fn ids(http: &reqwest::Client, base: &str) -> Vec<String> {
    let list: Vec<Value> = http
        .get(format!("{base}/api/effects"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("json");
    list.iter()
        .map(|e| e["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn import_play_protect_and_delete_effects() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = start_in(dir.path()).await;
    let http = reqwest::Client::new();

    // Eight built-ins and nothing else at first.
    assert_eq!(ids(&http, &base).await.len(), 8);

    // A plain form can not add effects.
    let r = http
        .post(format!("{base}/api/effects/import"))
        .header("content-type", "text/plain")
        .body(rain_file(RAIN))
        .send()
        .await
        .expect("import");
    assert_eq!(r.status(), 415);

    // Broken files are refused with a code the pages translate.
    let r = upload(&http, &base, b"not a zip".to_vec()).await;
    assert_eq!(r.status(), 422);
    assert_eq!(
        r.json::<Value>().await.expect("json")["error"],
        "not_an_archive"
    );

    // Import, then the same file again under a new id.
    let r = upload(&http, &base, rain_file(RAIN)).await;
    assert_eq!(r.status(), 201);
    assert_eq!(
        r.json::<Value>().await.expect("json")["id"],
        "gif-tomato-rain"
    );
    let r = upload(&http, &base, rain_file(RAIN)).await;
    assert_eq!(
        r.json::<Value>().await.expect("json")["id"],
        "gif-tomato-rain-2"
    );
    // A file that calls itself "tomato" does not replace the built-in.
    let r = upload(
        &http,
        &base,
        rain_file(&RAIN.replace("gif-tomato-rain", "tomato")),
    )
    .await;
    assert_eq!(r.json::<Value>().await.expect("json")["id"], "tomato-2");
    assert_eq!(ids(&http, &base).await.len(), 11);

    // Every effect says how heavy it is for OBS; built-ins are light.
    let list: Vec<Value> = http
        .get(format!("{base}/api/effects"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("json");
    let weight = |id: &str| {
        list.iter()
            .find(|e| e["id"] == id)
            .map(|e| e["weight"].clone())
            .expect("listed")
    };
    assert_eq!(weight("tomato")["weight"], "light");
    let rain = weight("gif-tomato-rain");
    assert!(rain["nodes"].as_u64().expect("nodes") > 1, "{rain}");
    assert!(["light", "medium", "heavy"].contains(&rain["weight"].as_str().expect("weight")));

    // The overlay reads the manifest and the media.
    let r = http
        .get(format!("{base}/api/effects/gif-tomato-rain"))
        .send()
        .await
        .expect("manifest");
    assert_eq!(r.status(), 200);
    assert!(r.headers().contains_key("etag"), "a revision comes along");
    assert_eq!(
        r.json::<Value>().await.expect("json")["layers"][1]["kind"],
        "throw"
    );
    let r = http
        .get(format!(
            "{base}/api/effects/gif-tomato-rain/media?path=images/tomato.gif"
        ))
        .send()
        .await
        .expect("media");
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "image/gif");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    assert_eq!(r.bytes().await.expect("bytes").as_ref(), GIF);
    let r = http
        .get(format!(
            "{base}/api/effects/gif-tomato-rain/media?path=../../roster.json"
        ))
        .send()
        .await
        .expect("media");
    assert_eq!(r.status(), 404, "only the file's own media");

    // A rule may use it, and then it can not be deleted.
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(&json!([{"reward": "Rain", "effect": "gif-tomato-rain", "target": {"kind": "everyone"}}]))
        .send()
        .await
        .expect("rules");
    assert_eq!(r.status(), 200);
    let r = http
        .delete(format!("{base}/api/effects/gif-tomato-rain"))
        .send()
        .await
        .expect("delete");
    assert_eq!(r.status(), 409);
    let body: Value = r.json().await.expect("json");
    assert_eq!(body["error"], "effect_in_use");
    assert_eq!(body["rules"].as_array().map(Vec::len), Some(1));

    // Built-ins stay.
    let r = http
        .delete(format!("{base}/api/effects/bonk"))
        .send()
        .await
        .expect("delete");
    assert_eq!(r.status(), 403);

    // Export gives a file that imports again; a built-in exports too.
    for id in ["gif-tomato-rain-2", "bonk"] {
        let r = http
            .get(format!("{base}/api/effects/{id}/file"))
            .send()
            .await
            .expect("export");
        assert_eq!(r.status(), 200);
        let bytes = r.bytes().await.expect("bytes");
        assert!(
            EffectFile::read(&bytes).is_ok(),
            "{id} exports a valid file"
        );
    }

    // Replace keeps the id even when the file says otherwise.
    let renamed = RAIN.replace("Злива помідорів", "Град помідорів");
    let r = http
        .put(format!("{base}/api/effects/gif-tomato-rain-2"))
        .header("content-type", EFFECT_CONTENT_TYPE)
        .body(rain_file(&renamed))
        .send()
        .await
        .expect("replace");
    assert_eq!(r.status(), 204);
    let file: Value = http
        .get(format!("{base}/api/effects/gif-tomato-rain-2"))
        .send()
        .await
        .expect("manifest")
        .json()
        .await
        .expect("json");
    assert_eq!(file["id"], "gif-tomato-rain-2");
    assert_eq!(file["name"]["uk"], "Град помідорів");

    // Delete moves the file to the trash, where it can be found by hand.
    let r = http
        .delete(format!("{base}/api/effects/gif-tomato-rain-2"))
        .send()
        .await
        .expect("delete");
    assert_eq!(r.status(), 204);
    let trash: Vec<_> = std::fs::read_dir(dir.path().join("effects/.trash"))
        .expect("trash")
        .collect();
    assert_eq!(trash.len(), 1);

    // A restart reads the folder again.
    let base2 = start_in(dir.path()).await;
    let after = ids(&http, &base2).await;
    assert!(after.contains(&"gif-tomato-rain".to_owned()));
    assert!(after.contains(&"tomato-2".to_owned()));
    assert!(!after.contains(&"gif-tomato-rain-2".to_owned()));
}

/// The next effect event on the overlay socket, skipping snapshots and roster reloads.
async fn next_effect(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    use futures_util::StreamExt as _;
    loop {
        let msg = tokio::time::timeout(std::time::Duration::from_secs(10), ws.next())
            .await
            .expect("event in time")
            .expect("open")
            .expect("frame");
        let v: Value = serde_json::from_str(msg.to_text().expect("text")).expect("json");
        if v["t"] == "effect" {
            return v;
        }
    }
}

#[tokio::test]
async fn the_server_rolls_hits_with_the_rules_settings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    upload(&http, &base, rain_file(RAIN)).await;
    let r = http
        .put(format!("{base}/api/participants/42"))
        .json(&json!({"display_name": "Olya", "avatar": "example-rig"}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    let host = base.trim_start_matches("http://");
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{host}/ws"))
        .await
        .expect("ws");

    // A cheap reward: two tomatoes that never hit. The rule's numbers are clamped.
    let r = http
        .put(format!("{base}/api/redeems/rules"))
        .json(&json!([{"reward": "Rain", "effect": "gif-tomato-rain",
            "target": {"kind": "everyone"}, "params": {"hit_chance": -5, "count": 2}}]))
        .send()
        .await
        .expect("rules");
    let rules: Value = r.json().await.expect("rules json");
    assert_eq!(
        rules[0]["params"]["count"], 2,
        "the rule keeps its settings"
    );
    let id = rules[0]["id"].as_str().expect("rule id").to_owned();
    let r = http
        .post(format!("{base}/api/redeems/rules/{id}/test"))
        .json(&json!({}))
        .send()
        .await
        .expect("test");
    assert_eq!(r.status(), 200);
    let ev = next_effect(&mut ws).await;
    assert_eq!(ev["effect"], "gif-tomato-rain");
    assert_eq!(ev["params"]["count"], 2.0);
    assert_eq!(ev["params"]["hit_chance"], 0.0, "clamped to 0");
    assert_eq!(ev["hits"]["1"], json!([false, false]));

    // Trying it out with every throw forced to hit, at the effect's own count.
    let r = http
        .post(format!("{base}/api/effects"))
        .json(&json!({"effect": "gif-tomato-rain", "fluxer_user_id": "42", "force": "hit"}))
        .send()
        .await
        .expect("play");
    assert_eq!(r.status(), 204);
    let ev = next_effect(&mut ws).await;
    assert_eq!(ev["hits"]["1"], json!([true, true, true]));
    assert!(ev["seed"].as_u64().is_some());

    // Built-ins without throws send no hits and no knobs.
    http.post(format!("{base}/api/effects"))
        .json(&json!({"effect": "bonk", "fluxer_user_id": "42"}))
        .send()
        .await
        .expect("play");
    let ev = next_effect(&mut ws).await;
    assert!(
        ev.get("hits").is_none() && ev.get("params").is_none(),
        "{ev}"
    );
}

#[tokio::test]
async fn worn_costumes_are_remembered_until_stop_all() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = start_in(dir.path()).await;
    let http = reqwest::Client::new();
    let frog = json!({
        "format": "fluxtuber-effect", "format_version": 1, "id": "frog", "name": "Frog",
        "layers": [{ "kind": "costume", "duration_ms": 60000,
            "source": { "from": "avatar", "costume": "frog" } }]
    })
    .to_string();
    assert_eq!(upload(&http, &base, rain_file(&frog)).await.status(), 201);
    let r = http
        .put(format!("{base}/api/participants/42"))
        .json(&json!({"display_name": "Olya", "avatar": "example-rig"}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 204);
    let costumes = || async {
        http.get(format!("{base}/api/costumes"))
            .send()
            .await
            .expect("costumes")
            .json::<Vec<Value>>()
            .await
            .expect("json")
    };
    assert!(costumes().await.is_empty());
    let r = http
        .post(format!("{base}/api/effects"))
        .json(&json!({"effect": "frog", "fluxer_user_id": "42"}))
        .send()
        .await
        .expect("play");
    assert_eq!(r.status(), 204);
    let worn = costumes().await;
    assert_eq!(worn.len(), 1);
    assert_eq!(worn[0]["fluxer_user_id"], "42");
    assert_eq!(worn[0]["effect"], "frog");
    let left = worn[0]["remaining_ms"].as_u64().expect("remaining");
    assert!(left > 50_000 && left <= 60_000, "{left}");
    // A plain effect does not take the costume off; «Зупинити все» does.
    http.post(format!("{base}/api/effects"))
        .json(&json!({"effect": "bonk", "fluxer_user_id": "42"}))
        .send()
        .await
        .expect("play");
    assert_eq!(costumes().await.len(), 1);
    let r = http
        .post(format!("{base}/api/effects/stop"))
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .expect("stop");
    assert_eq!(r.status(), 204);
    assert!(costumes().await.is_empty());
}
