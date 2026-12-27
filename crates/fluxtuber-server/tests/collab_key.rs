//! Two FluxTubers link for a collab by key (docs/instance-voice/CONNECTIVITY.md §3.2), with no
//! domain: the link carries the room's direct-connection key and addresses, the other server
//! dials it straight, and everything a collab over the web does works the same.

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

/// Only straight connections: a test reaches no relay.
async fn direct_only(http: &reqwest::Client, base: &str) {
    let r = http
        .put(format!("{base}/api/p2p"))
        .json(&json!({"mode": "direct", "port": 0}))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn two_rooms_link_by_key_with_no_domain() {
    let http = client();
    let (api, _fake) = fake_fluxer().await;
    let a_dir = tempfile::tempdir().expect("tempdir");
    let (a, _a_door, _a_state) = start(a_dir.path(), &api).await;
    let b_dir = tempfile::tempdir().expect("tempdir");
    let (b, _b_door, b_state) = start(b_dir.path(), &api).await;

    // Nothing listens before a link by key is made.
    assert_eq!(
        get(&http, format!("{a}/api/p2p")).await["status"]["running"],
        false
    );
    let off = http
        .put(format!("{a}/api/p2p"))
        .json(&json!({"mode": "own", "relay": "http://relay.example"}))
        .send()
        .await
        .expect("put");
    assert_eq!(
        off.status(),
        StatusCode::UNPROCESSABLE_ENTITY,
        "an own relay is https"
    );
    direct_only(&http, &a).await;
    direct_only(&http, &b).await;
    assert_eq!(
        get(&http, format!("{a}/api/p2p")).await["status"]["running"],
        false
    );

    let made = http
        .post(format!("{a}/api/collab/invites"))
        .json(&json!({"by_key": true}))
        .send()
        .await
        .expect("post");
    assert_eq!(made.status(), StatusCode::OK);
    let made: Value = made.json().await.expect("json");
    let link = made["link"].as_str().expect("link").to_owned();
    assert!(link.starts_with("ftj1."), "{link}");
    let status = get(&http, format!("{a}/api/p2p")).await["status"].clone();
    assert_eq!(status["running"], true, "{status}");
    let a_view = get(&http, format!("{a}/api/collab")).await;
    let a_key = a_view["key"].as_str().expect("key").to_owned();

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
    assert_eq!(
        look["address"],
        format!("iroh:{}", status["id"].as_str().expect("id"))
    );
    let joined = http
        .post(format!("{b}/api/collab/join"))
        .json(&json!({"link": link, "key": a_key}))
        .send()
        .await
        .expect("join");
    assert_eq!(joined.status(), StatusCode::OK);

    until("B asks A", async || {
        get(&http, format!("{a}/api/collab")).await["links"][0]["approved"] == false
    })
    .await;
    let b_key = get(&http, format!("{a}/api/collab")).await["links"][0]["key"]
        .as_str()
        .expect("key")
        .replace(':', "%3A");
    until("B waits", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["error"] == "waiting"
    })
    .await;
    let yes = http
        .post(format!("{a}/api/collab/links/{b_key}/approve"))
        .send()
        .await
        .expect("approve");
    assert_eq!(yes.status(), StatusCode::OK);
    until("both sides are linked", async || {
        get(&http, format!("{a}/api/collab")).await["links"][0]["connected"] == true
            && get(&http, format!("{b}/api/collab")).await["links"][0]["connected"] == true
    })
    .await;

    // A shares a person with an avatar: the file goes over in pieces, as over the web.
    const RIG: &[u8] = include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");
    let uploaded = http
        .post(format!("{a}/api/avatars"))
        .header("content-type", fluxtuber_server::http::UPLOAD_CONTENT_TYPE)
        .body(RIG)
        .send()
        .await
        .expect("upload");
    assert_eq!(uploaded.status(), 201);
    let rig = uploaded.json::<Value>().await.expect("json")["id"].clone();
    http.put(format!("{a}/api/participants/100"))
        .json(&json!({"display_name": "Хостка А", "avatar": rig}))
        .send()
        .await
        .expect("put");
    http.put(format!("{a}/api/collab/share"))
        .json(&json!({"id": "100", "on": true}))
        .send()
        .await
        .expect("share");
    until("B shows A's person with the avatar", async || {
        get(&http, format!("{b}/api/state")).await["participants"]
            .as_array()
            .is_some_and(|p| {
                p.iter().any(|p| {
                    p["display_name"] == "Хостка А"
                        && p["avatar"]
                            .as_str()
                            .is_some_and(|a| a.starts_with("linked-"))
                })
            })
    })
    .await;
    let remote = get(&http, format!("{b}/api/state")).await["participants"][0].clone();
    let avatar = remote["avatar"].as_str().expect("avatar");
    let manifest = http
        .get(format!("{b}/api/avatars/{avatar}/manifest"))
        .send()
        .await
        .expect("manifest");
    assert_eq!(manifest.status(), StatusCode::OK, "the file arrived whole");
    let id = remote["fluxer_user_id"].as_str().expect("id").to_owned();
    http.post(format!("{a}/api/speaking"))
        .json(&json!({"fluxer_user_id": "100", "speaking": true}))
        .send()
        .await
        .expect("speak");
    until("B hears A's person talk", async || {
        b_state.hub.is_speaking(&id)
    })
    .await;

    // When B's endpoint starts again (new settings, say), B dials again on its own. (A keeps
    // its address: here a test port, at home the port in the settings.)
    let before = b_state.p2p.endpoint().expect("running").id();
    fluxtuber_server::p2p::restart(&b_state).await;
    until("B sees the link drop", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["connected"] == false
    })
    .await;
    until("the link is back", async || {
        get(&http, format!("{a}/api/collab")).await["links"][0]["connected"] == true
            && get(&http, format!("{b}/api/collab")).await["links"][0]["connected"] == true
    })
    .await;
    assert_eq!(
        b_state.p2p.endpoint().expect("running").id(),
        before,
        "same key"
    );

    // B switches the connection by key off: the link says so, and comes back once it is on.
    let off = http
        .put(format!("{b}/api/p2p"))
        .json(&json!({"mode": "off"}))
        .send()
        .await
        .expect("put");
    assert_eq!(off.status(), StatusCode::OK);
    until("B's link says it is off", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["error"] == "p2p_off"
    })
    .await;
    direct_only(&http, &b).await;
    until("the link is back once it is on", async || {
        get(&http, format!("{b}/api/collab")).await["links"][0]["connected"] == true
    })
    .await;

    // A link by key that names another room's key at A's address: A does not answer for it.
    let mut forged: fluxtuber_room::key_link::CollabKey =
        fluxtuber_room::key_link::CollabKey::parse(&link).expect("link");
    forged.inst = b_state.collab.identity.public_text();
    let c_dir = tempfile::tempdir().expect("tempdir");
    let (c, _c_door, _c_state) = start(c_dir.path(), &api).await;
    direct_only(&http, &c).await;
    http.post(format!("{c}/api/collab/join"))
        .json(&json!({"link": forged.to_text(), "key": forged.inst}))
        .send()
        .await
        .expect("join");
    until("C is turned away", async || {
        get(&http, format!("{c}/api/collab")).await["links"][0]["error"] == "bad_hello"
    })
    .await;
}

/// Someone in between who passes a real room's connection on from an endpoint of their own.
async fn in_between(to: fluxtuber_room::key_link::P2pAddr) -> iroh::Endpoint {
    use iroh::endpoint::presets;
    let alpn = fluxtuber_server::p2p::ALPN;
    let middle = iroh::Endpoint::builder(presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .alpns(vec![alpn.to_vec()])
        .bind_addr("127.0.0.1:0")
        .expect("addr")
        .bind()
        .await
        .expect("bind");
    let id = to.id_bytes().expect("id");
    let target = iroh::EndpointAddr {
        id: iroh::EndpointId::from_bytes(&id).expect("key"),
        addrs: to
            .addrs
            .iter()
            .filter_map(|a| a.parse().ok())
            .map(iroh::TransportAddr::Ip)
            .collect(),
    };
    let ep = middle.clone();
    tokio::spawn(async move {
        while let Some(incoming) = ep.accept().await {
            let (ep, target) = (ep.clone(), target.clone());
            tokio::spawn(async move {
                let Ok(near) = incoming.await else { return };
                let Ok((mut near_send, mut near_recv)) = near.accept_bi().await else {
                    return;
                };
                let Ok(far) = ep.connect(target, alpn).await else {
                    return;
                };
                let Ok((mut far_send, mut far_recv)) = far.open_bi().await else {
                    return;
                };
                let up = tokio::io::copy(&mut near_recv, &mut far_send);
                let down = tokio::io::copy(&mut far_recv, &mut near_send);
                let _ = tokio::join!(up, down);
            });
        }
    });
    middle
}

#[tokio::test]
async fn a_room_passed_on_from_another_endpoint_is_refused() {
    let http = client();
    let (api, _fake) = fake_fluxer().await;
    let a_dir = tempfile::tempdir().expect("tempdir");
    let (a, _a_door, _a_state) = start(a_dir.path(), &api).await;
    let c_dir = tempfile::tempdir().expect("tempdir");
    let (c, _c_door, _c_state) = start(c_dir.path(), &api).await;
    direct_only(&http, &a).await;
    direct_only(&http, &c).await;
    let made: Value = http
        .post(format!("{a}/api/collab/invites"))
        .json(&json!({"by_key": true}))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    let mut link = fluxtuber_room::key_link::CollabKey::parse(made["link"].as_str().expect("link"))
        .expect("parse");
    let real = link.p2p.clone().expect("p2p");
    let middle = in_between(real).await;
    // The link now leads to the endpoint in between, with A's own room key.
    link.p2p = Some(fluxtuber_room::key_link::P2pAddr {
        id: fluxtuber_room::key_link::hex(middle.id().as_bytes()),
        relay: None,
        addrs: middle
            .bound_sockets()
            .iter()
            .map(ToString::to_string)
            .collect(),
    });
    let joined = http
        .post(format!("{c}/api/collab/join"))
        .json(&json!({"link": link.to_text(), "key": link.inst}))
        .send()
        .await
        .expect("join");
    assert_eq!(joined.status(), StatusCode::OK);
    until("C refuses the room passed on", async || {
        get(&http, format!("{c}/api/collab")).await["links"][0]["error"] == "wrong_key"
    })
    .await;
    assert_eq!(
        get(&http, format!("{c}/api/collab")).await["links"][0]["connected"],
        false
    );
    middle.close().await;
}
