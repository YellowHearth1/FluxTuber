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

/// The test rig with a sleepy face and a crown.
fn crowned_rig() -> Vec<u8> {
    const RIG: &[u8] = include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");
    let mut archive = fluxtuber_format::AvatarArchive::read(RIG).expect("fixture");
    archive.manifest.expressions = vec![fluxtuber_format::Expression {
        name: "sleepy".into(),
        hide: vec!["eyes_open".into()],
        ..Default::default()
    }];
    archive.manifest.toggles = vec![fluxtuber_format::Toggle {
        name: "crown".into(),
        label: None,
        parts: vec!["mouth_closed".into()],
        on: false,
        group: None,
    }];
    archive.write().expect("write")
}

/// The next effect an event socket sees within `wait`.
async fn effect_within<S>(socket: &mut S, wait: Duration) -> Option<Value>
where
    S: futures_util::Stream<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    use futures_util::StreamExt as _;
    let until = tokio::time::Instant::now() + wait;
    loop {
        let message = tokio::time::timeout_at(until, socket.next())
            .await
            .ok()??
            .ok()?;
        if let tokio_tungstenite::tungstenite::Message::Text(text) = message {
            let event: Value = serde_json::from_str(&text).ok()?;
            if event["t"] == "effect" {
                return Some(event);
            }
        }
    }
}

#[tokio::test]
async fn two_rooms_link_with_both_hosts_saying_yes() {
    let http = client();
    let (api, _fake) = fake_fluxer().await;
    let a_dir = tempfile::tempdir().expect("tempdir");
    let (a, a_door, a_state) = start_named(a_dir.path(), &api, "127.0.0.1").await;
    let b_dir = tempfile::tempdir().expect("tempdir");
    let (b, _b_door, b_state) = start(b_dir.path(), &api).await;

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

    // A's host shows their own avatar in linked rooms: B gets the person and the file.
    let uploaded = http
        .post(format!("{a}/api/avatars"))
        .header("content-type", fluxtuber_server::http::UPLOAD_CONTENT_TYPE)
        .body(crowned_rig())
        .send()
        .await
        .expect("upload");
    assert_eq!(uploaded.status(), 201);
    let rig = uploaded.json::<Value>().await.expect("json")["id"].clone();
    let put = http
        .put(format!("{a}/api/participants/100"))
        .json(&json!({"display_name": "Хостка А", "avatar": rig}))
        .send()
        .await
        .expect("put");
    assert_eq!(put.status(), 204);
    let shared = http
        .put(format!("{a}/api/collab/share"))
        .json(&json!({"id": "100", "on": true}))
        .send()
        .await
        .expect("share");
    assert_eq!(shared.status(), StatusCode::OK);
    until("B shows A's person", async || {
        get(&http, format!("{b}/api/state")).await["participants"]
            .as_array()
            .is_some_and(|p| p.iter().any(|p| p["display_name"] == "Хостка А"))
    })
    .await;
    let state = get(&http, format!("{b}/api/state")).await;
    let remote = &state["participants"][0];
    assert_eq!(
        remote["via"], "127.0.0.1",
        "named after the room it came from"
    );
    let avatar = remote["avatar"].as_str().expect("avatar").to_owned();
    assert!(avatar.starts_with("linked-"), "{avatar}");
    let id = remote["fluxer_user_id"].as_str().expect("id").to_owned();
    let manifest = http
        .get(format!("{b}/api/avatars/{avatar}/manifest"))
        .send()
        .await
        .expect("manifest");
    assert_eq!(
        manifest.status(),
        StatusCode::OK,
        "the file arrived and was checked"
    );
    assert_eq!(
        get(&http, format!("{b}/api/collab")).await["links"][0]["people"],
        json!(["Хостка А"])
    );

    // A's person talks on A: B's stream shows it.
    http.post(format!("{a}/api/speaking"))
        .json(&json!({"fluxer_user_id": "100", "speaking": true}))
        .send()
        .await
        .expect("speak");
    until("B hears A's person talk", async || {
        get(&http, format!("{b}/api/state")).await["speaking"]
            .as_array()
            .is_some_and(|s| s.contains(&json!(id)))
    })
    .await;
    http.post(format!("{a}/api/speaking"))
        .json(&json!({"fluxer_user_id": "100", "speaking": false}))
        .send()
        .await
        .expect("quiet");
    until("B hears A's person stop", async || {
        get(&http, format!("{b}/api/state")).await["speaking"] == json!([])
    })
    .await;
    // A's person changes expression on A: B's stream shows the same.
    let sleepy = http
        .put(format!("{a}/api/people/100/expression"))
        .json(&json!({"expression": "sleepy"}))
        .send()
        .await
        .expect("expression");
    assert!(sleepy.status().is_success(), "{}", sleepy.status());
    until("B shows A's person sleepy", async || {
        b_state.hub.mood(&id).expression.as_deref() == Some("sleepy")
    })
    .await;
    // B's viewers ask for A's person's crown: A says no until its host lets B's viewers in.
    let crown: fluxtuber_redeems::MoodAction =
        serde_json::from_value(json!({"toggle": "crown"})).expect("action");
    b_state.hub.ask_mood(&id, crown.clone());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        a_state.hub.mood("100").toggles.is_none(),
        "A did not let it in"
    );
    let allowed = http
        .put(format!("{a}/api/collab/links/{key_path}/effects"))
        .json(&json!({"on": true}))
        .send()
        .await
        .expect("effects on");
    assert_eq!(allowed.status(), StatusCode::OK);
    b_state.hub.ask_mood(&id, crown);
    until("A's person wears the crown on both streams", async || {
        let has = |m: fluxtuber_server::moods::Mood| m.toggles.is_some_and(|t| t.contains("crown"));
        has(a_state.hub.mood("100")) && has(b_state.hub.mood(&id))
    })
    .await;

    // B's host keeps A's person off B's stream, then shows them again.
    let b_link_path = get(&http, format!("{b}/api/collab")).await["links"][0]["key"]
        .as_str()
        .expect("key")
        .replace(':', "%3A");
    let full = remote["person"].as_str().expect("person").to_owned();
    for hidden in [true, false] {
        let r = http
            .put(format!("{b}/api/collab/links/{b_link_path}/hidden"))
            .json(&json!({"person": full, "hidden": hidden}))
            .send()
            .await
            .expect("hide");
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            get(&http, format!("{b}/api/state")).await["participants"][0]["visible"],
            json!(!hidden)
        );
    }

    // B's host shows A's person with one of B's own avatars, then with theirs again; an avatar
    // B does not have, or one that came over a link, is refused.
    let theirs = get(&http, format!("{b}/api/state")).await["participants"][0]["avatar"].clone();
    for (avatar, status) in [
        (json!("nobody-has-this"), StatusCode::NOT_FOUND),
        (theirs.clone(), StatusCode::NOT_FOUND),
        (json!("example-rig"), StatusCode::OK),
    ] {
        let r = http
            .put(format!("{b}/api/collab/links/{b_link_path}/avatar"))
            .json(&json!({"person": full, "avatar": avatar}))
            .send()
            .await
            .expect("own avatar");
        assert_eq!(r.status(), status, "{avatar}");
    }
    let shown = get(&http, format!("{b}/api/state")).await["participants"][0].clone();
    assert_eq!(shown["avatar"], json!("example-rig"), "{shown}");
    assert_eq!(shown["own_avatar"], json!("example-rig"));
    let back = http
        .put(format!("{b}/api/collab/links/{b_link_path}/avatar"))
        .json(&json!({"person": full, "avatar": null}))
        .send()
        .await
        .expect("theirs again");
    assert_eq!(back.status(), StatusCode::OK);
    let shown = get(&http, format!("{b}/api/state")).await["participants"][0].clone();
    assert_eq!(shown["avatar"], theirs);
    assert_eq!(shown["own_avatar"], Value::Null);

    // B's own list stays B's: nothing of A's went into it.
    assert!(
        b_state.library.read().await.roster().is_empty(),
        "linked people are not kept in B's list"
    );

    // An effect A's viewers set off on A's person plays on B only once B's host lets it.
    let (mut b_events, _) =
        tokio_tungstenite::connect_async(format!("{}/ws", b.replace("http://", "ws://")))
            .await
            .expect("ws");
    let play = async || {
        http.post(format!("{a}/api/effects"))
            .json(&json!({"effect": "hearts", "fluxer_user_id": "100"}))
            .send()
            .await
            .expect("play")
    };
    assert!(play().await.status().is_success());
    assert!(
        effect_within(&mut b_events, Duration::from_millis(1500))
            .await
            .is_none(),
        "B did not let effects in"
    );
    let b_link = get(&http, format!("{b}/api/collab")).await["links"][0]["key"]
        .as_str()
        .expect("key")
        .replace(':', "%3A");
    let on = http
        .put(format!("{b}/api/collab/links/{b_link}/effects"))
        .json(&json!({"on": true}))
        .send()
        .await
        .expect("effects on");
    assert_eq!(on.status(), StatusCode::OK);
    assert!(play().await.status().is_success());
    let effect = effect_within(&mut b_events, Duration::from_secs(5))
        .await
        .expect("B plays it");
    assert_eq!(effect["effect"], "hearts");
    assert_eq!(effect["fluxer_user_id"], json!(id));

    // A's host stops sharing: the person leaves B's stream, the link stays.
    http.put(format!("{a}/api/collab/share"))
        .json(&json!({"id": "100", "on": false}))
        .send()
        .await
        .expect("unshare");
    until("A's person leaves B's stream", async || {
        get(&http, format!("{b}/api/state")).await["participants"] == json!([])
    })
    .await;
    http.put(format!("{a}/api/collab/share"))
        .json(&json!({"id": "100", "on": true}))
        .send()
        .await
        .expect("share again");
    until("A's person is back, the avatar kept", async || {
        get(&http, format!("{b}/api/state")).await["participants"]
            .as_array()
            .is_some_and(|p| p.len() == 1)
    })
    .await;

    // B's bot is in a voice channel: A's person counts as there while the link is up.
    b_state
        .hub
        .set_presence(fluxtuber_server::presence::Presence {
            active: true,
            in_voice: ["200".to_owned()].into(),
            ..Default::default()
        });
    assert!(
        get(&http, format!("{b}/api/state")).await["presence"]["in_voice"]
            .as_array()
            .is_some_and(|v| v.contains(&json!(id))),
        "a linked person is shown with the bot in voice"
    );
    // A's bot is in a voice channel without A's person: B's stream drops them too.
    a_state
        .hub
        .set_presence(fluxtuber_server::presence::Presence {
            active: true,
            in_voice: ["300".to_owned()].into(),
            ..Default::default()
        });
    until(
        "A's person, out of A's voice channel, leaves B's stream",
        async || get(&http, format!("{b}/api/state")).await["participants"] == json!([]),
    )
    .await;
    a_state
        .hub
        .set_presence(fluxtuber_server::presence::Presence::default());
    until("back once A's bot leaves voice", async || {
        get(&http, format!("{b}/api/state")).await["participants"]
            .as_array()
            .is_some_and(|p| p.len() == 1)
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
    until("A's person leaves B's stream", async || {
        get(&http, format!("{b}/api/state")).await["participants"] == json!([])
    })
    .await;
}
