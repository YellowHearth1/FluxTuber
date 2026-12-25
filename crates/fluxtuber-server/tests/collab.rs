//! Two FluxTubers link for a collab (DESIGN.md §7.2): a host makes a collab link, the other host
//! looks the room up, checks its fingerprint and says yes, the first host approves, and either
//! can break the link.

mod door;

use std::time::Duration;

use axum::http::StatusCode;
use door::*;
use serde_json::{Value, json};

async fn get(http: &reqwest::Client, url: String) -> Value {
    http.get(url)
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json")
}

async fn until(what: &str, mut ok: impl AsyncFnMut() -> bool) {
    for _ in 0..300 {
        if ok().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{what} did not happen");
}

#[tokio::test]
async fn two_rooms_link_with_both_hosts_saying_yes() {
    let http = client();
    let (api, _fake) = fake_fluxer().await;
    let a_dir = tempfile::tempdir().expect("tempdir");
    let (a, a_door, _a_state) = start_named(a_dir.path(), &api, "127.0.0.1").await;
    let b_dir = tempfile::tempdir().expect("tempdir");
    let (b, _b_door, _b_state) = start(b_dir.path(), &api).await;

    let made: Value = http
        .post(format!("{a}/api/collab/invites"))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    let link = made["link"]
        .as_str()
        .expect("link")
        .replace("https://127.0.0.1", &a_door);
    assert!(link.contains("/fed/invite/"), "{link}");
    let a_view = get(&http, format!("{a}/api/collab")).await;
    let a_key = a_view["key"].as_str().expect("key").to_owned();
    assert_eq!(a_view["invites"].as_array().map(Vec::len), Some(1));

    // B's host looks the room up and sees the same fingerprint A's host sees.
    let look: Value = http
        .post(format!("{b}/api/collab/look"))
        .json(&json!({"link": link}))
        .send()
        .await
        .expect("look")
        .json()
        .await
        .expect("json");
    assert_eq!(look["key"], a_key);
    assert_eq!(look["fingerprint"], a_view["fingerprint"]);
    assert_eq!(look["address"], a_door);
    let wrong = http
        .post(format!("{b}/api/collab/join"))
        .json(&json!({"link": link, "key": "ed25519:other"}))
        .send()
        .await
        .expect("join");
    assert_eq!(
        wrong.status(),
        StatusCode::CONFLICT,
        "only the room that was shown"
    );
    let joined = http
        .post(format!("{b}/api/collab/join"))
        .json(&json!({"link": link, "key": a_key}))
        .send()
        .await
        .expect("join");
    assert_eq!(joined.status(), StatusCode::OK);

    // A's host sees B asking, nothing flows yet.
    until("B asks A", async || {
        get(&http, format!("{a}/api/collab")).await["links"][0]["approved"] == false
    })
    .await;
    let asking = get(&http, format!("{a}/api/collab")).await;
    let b_key = asking["links"][0]["key"].as_str().expect("key").to_owned();
    assert_eq!(asking["invites"], json!([]), "the collab link is used up");
    until("B waits", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["error"] == "waiting"
    })
    .await;

    // The same link does not work a second time.
    let c_dir = tempfile::tempdir().expect("tempdir");
    let (c, _c_door, _c_state) = start(c_dir.path(), &api).await;
    http.post(format!("{c}/api/collab/join"))
        .json(&json!({"link": link, "key": a_key}))
        .send()
        .await
        .expect("join");
    until("C is refused", async || {
        get(&http, format!("{c}/api/collab")).await["links"][0]["error"] == "unknown"
    })
    .await;

    let key_path = b_key.replace(':', "%3A");
    let yes = http
        .post(format!("{a}/api/collab/links/{key_path}/approve"))
        .send()
        .await
        .expect("approve");
    assert_eq!(yes.status(), StatusCode::OK);
    until("both sides are linked", async || {
        get(&http, format!("{a}/api/collab")).await["links"][0]["connected"] == true
            && get(&http, format!("{b}/api/collab")).await["links"][0]["connected"] == true
    })
    .await;

    // A's host breaks the link: B hears bye and stops.
    let gone = http
        .delete(format!("{a}/api/collab/links/{key_path}"))
        .send()
        .await
        .expect("delete");
    assert_eq!(gone.status(), StatusCode::OK);
    until("B hears the link broke", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["error"] == "broken"
    })
    .await;
    assert_eq!(
        get(&http, format!("{a}/api/collab")).await["links"],
        json!([])
    );
}
