//! Face tracking: OpenSeeFace packets on the chosen UDP port move the chosen person's avatar,
//! and «Сиджу прямо» keeps the head as it is now.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::Unavailable;
use fluxtuber_server::config::AccessMode;
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::{Event, Hub};
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::RwLock;

async fn start(dir: &std::path::Path) -> (String, Arc<AppState>) {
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
        face: fluxtuber_server::face::Face::open(dir).expect("face"),
        member_link: Default::default(),
        collab: Default::default(),
        p2p: Default::default(),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = state.clone();
    tokio::spawn(async move { axum::serve(listener, router(serving)).await.expect("serve") });
    (format!("127.0.0.1:{}", addr.port()), state)
}

/// One face as OpenSeeFace sends it: 1785 bytes, with the eyes at 20, the 3D fit at 28, the
/// angles at 49 and `mouth_open` among the last 14 floats.
fn face_packet(eyes: [f32; 2], euler: [f32; 3], mouth: f32) -> Vec<u8> {
    let mut b = vec![0u8; 1785];
    let mut put = |at: usize, v: f32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(20, eyes[0]);
    put(24, eyes[1]);
    for (i, v) in euler.iter().enumerate() {
        put(49 + 4 * i, *v);
    }
    put(1785 - 56 + 4 * 12, mouth);
    b[28] = 1;
    b
}

fn free_udp_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .expect("udp")
        .local_addr()
        .expect("addr")
        .port()
}

async fn next_face(events: &mut tokio::sync::broadcast::Receiver<Event>) -> Event {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("a face in time")
            .expect("events open");
        if matches!(event, Event::Face { .. }) {
            return event;
        }
    }
}

#[tokio::test]
async fn the_tracker_moves_the_chosen_avatar() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start(dir.path()).await;
    let http = reqwest::Client::new();
    let port = free_udp_port();
    let put: Value = http
        .put(format!("http://{host}/api/face"))
        .json(&json!({ "enabled": true, "person": "42", "port": port, "mouth": true }))
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(put["status"]["listening"], true, "{put}");

    // Nothing came yet, so there is no straight pose to take.
    let early = http
        .post(format!("http://{host}/api/face/straight"))
        .send()
        .await
        .expect("post");
    assert_eq!(early.status(), 409);

    let mut events = state.hub.subscribe();
    let tracker = std::net::UdpSocket::bind("127.0.0.1:0").expect("tracker");
    tracker
        .send_to(
            &face_packet([0.1, 0.1], [-178.0, 10.0, 90.0], 0.7),
            ("127.0.0.1", port),
        )
        .expect("send");
    match next_face(&mut events).await {
        Event::Face {
            fluxer_user_id,
            eyes_shut,
            mouth_open,
            tilt,
            ..
        } => {
            assert_eq!(fluxer_user_id, "42");
            assert_eq!(eyes_shut, Some(true));
            assert_eq!(mouth_open, Some(true));
            assert_eq!(tilt, 0.0);
        }
        other => panic!("{other:?}"),
    }
    // The settings window sees that a face came.
    let view: Value = http
        .get(format!("http://{host}/api/face"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert!(view["status"]["seen_ms_ago"].as_u64().is_some(), "{view}");

    let straight: Value = http
        .post(format!("http://{host}/api/face/straight"))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    assert_eq!(straight["settings"]["straight"]["yaw"], 10.0, "{straight}");
    // Saved: a new start reads it back.
    let again = fluxtuber_server::face::Face::open(dir.path()).expect("reopen");
    assert_eq!(again.settings().straight.yaw, 10.0);

    // From straight on, the same head no longer leans.
    tracker
        .send_to(
            &face_packet([1.0, 1.0], [-178.0, 10.0, 90.0], 0.0),
            ("127.0.0.1", port),
        )
        .expect("send");
    match next_face(&mut events).await {
        Event::Face { x, eyes_shut, .. } => {
            assert_eq!(x, 0.0);
            assert_eq!(eyes_shut, Some(false));
        }
        other => panic!("{other:?}"),
    }
}

/// The same with the eyes' corners and pupils among the landmarks: x and y from byte 345, the
/// face's right eye at points 36 and 39, its left at 42 and 45, the pupils at 66 and 67, and
/// each point's confidence from byte 73.
fn face_with_pupils(shift: (f32, f32)) -> Vec<u8> {
    let mut b = face_packet([1.0, 1.0], [-178.0, 0.0, 90.0], 0.0);
    let mut point = |i: usize, (x, y): (f32, f32)| {
        b[345 + 8 * i..][..4].copy_from_slice(&x.to_le_bytes());
        b[345 + 8 * i + 4..][..4].copy_from_slice(&y.to_le_bytes());
        b[73 + 4 * i..][..4].copy_from_slice(&0.9f32.to_le_bytes());
    };
    for (left, right, pupil, x) in [(36, 39, 66, 100.0), (42, 45, 67, 180.0)] {
        point(left, (x, 200.0));
        point(right, (x + 40.0, 200.0));
        point(pupil, (x + 20.0 + shift.0, 200.0 + shift.1));
    }
    b
}

#[tokio::test]
async fn parts_follow_the_pupils_openseeface_sends() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, state) = start(dir.path()).await;
    let port = free_udp_port();
    let put = reqwest::Client::new()
        .put(format!("http://{host}/api/face"))
        .json(&json!({ "enabled": true, "person": "42", "port": port, "look": "eyes" }))
        .send()
        .await
        .expect("put");
    assert!(put.status().is_success());
    let mut events = state.hub.subscribe();
    let tracker = std::net::UdpSocket::bind("127.0.0.1:0").expect("tracker");
    // Half way from the middle of each eye to its corner on the picture's right.
    tracker
        .send_to(&face_with_pupils((10.0, 0.0)), ("127.0.0.1", port))
        .expect("send");
    match next_face(&mut events).await {
        Event::Face { look_x, look_y, .. } => {
            // A full look; the avatar is a mirror unless that is switched off, so the other way.
            assert_eq!(look_x, Some(-1.0));
            assert!(look_y.is_some_and(|y| y.abs() < 0.01), "{look_y:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_bad_port_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start(dir.path()).await;
    let r = reqwest::Client::new()
        .put(format!("http://{host}/api/face"))
        .json(&json!({ "enabled": true, "person": "42", "port": 80 }))
        .send()
        .await
        .expect("put");
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn the_own_camera_waits_for_its_models_and_takes_only_cameras() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, _state) = start(dir.path()).await;
    let http = reqwest::Client::new();
    let view: Value = http
        .get(format!("http://{host}/api/face"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(view["models"]["ready"], false, "{view}");
    // A fresh start looks through the camera itself, on Linux where it can read one.
    let fresh = if cfg!(target_os = "linux") {
        "camera"
    } else {
        "open_see_face"
    };
    assert_eq!(view["settings"]["source"], fresh);

    // Only a video device can be chosen as the camera.
    let bad = http
        .put(format!("http://{host}/api/face"))
        .json(&json!({ "enabled": true, "person": "42", "source": "camera", "camera": "/etc/passwd" }))
        .send()
        .await
        .expect("put");
    assert_eq!(bad.status(), 400);

    let put: Value = http
        .put(format!("http://{host}/api/face"))
        .json(&json!({ "enabled": true, "person": "42", "source": "camera", "camera": "/dev/video0" }))
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(put["status"]["listening"], false, "{put}");
    let why = put["status"]["error"].as_str().unwrap_or_default();
    if view["camera_built_in"] == true {
        assert!(why.contains("models"), "{put}");
    } else {
        assert!(why.contains("without the camera"), "{put}");
    }

    // Listing cameras works even where there are none.
    let cams: Value = http
        .get(format!("http://{host}/api/face/cameras"))
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert!(cams["cameras"].is_array(), "{cams}");
}
