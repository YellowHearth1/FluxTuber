use super::*;
use crate::manifest::Manifest;

fn manifest(extra: serde_json::Value, rig: bool) -> serde_json::Value {
    let avatar = if rig {
        serde_json::json!({ "kind": "rig", "parts": [
            { "id": "body", "image": "images/body.png" },
            { "id": "hat", "image": "images/hat.png", "parent": "body" }
        ] })
    } else {
        serde_json::json!({ "kind": "frames", "idle": "images/idle.png", "talk": "images/talk.png" })
    };
    let mut m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 400, "height": 500 }, "avatar": avatar
    });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    m
}

fn read(value: &serde_json::Value) -> Result<Manifest> {
    Manifest::from_json(&serde_json::to_vec(value).expect("json"))
}

#[test]
fn frames_costumes_and_anchors_read_and_list_their_pictures() {
    let m = read(&manifest(
        serde_json::json!({
            "costumes": [{ "name": "frog", "label": "Жабка",
                "frames": { "idle": "images/frog.png", "talk": "images/frog-talk.png" } }],
            "anchors": { "face": { "x": 200, "y": 150 },
                "hit_box": { "x": 50, "y": 20, "w": 300, "h": 470 } }
        }),
        false,
    ))
    .expect("valid");
    assert_eq!(m.costumes[0].name, "frog");
    assert!(m.image_paths().contains("images/frog-talk.png"));
    let anchors = m.anchors.expect("anchors");
    assert_eq!(anchors.face, Some(Point { x: 200.0, y: 150.0 }));
    assert!(anchors.head.is_none());
}

#[test]
fn rig_costumes_replace_known_parts() {
    let ok = serde_json::json!({ "costumes": [{ "name": "crown", "parts": { "hat": "images/crown.png" } }] });
    let m = read(&manifest(ok, true)).expect("valid");
    assert!(m.image_paths().contains("images/crown.png"));
    let unknown = serde_json::json!({ "costumes": [{ "name": "crown", "parts": { "cape": "images/c.png" } }] });
    assert!(read(&manifest(unknown, true)).is_err());
}

#[test]
fn bad_costumes_are_refused() {
    let frames = serde_json::json!({ "idle": "images/a.png" });
    for costumes in [
        serde_json::json!([{ "name": "Frog", "frames": frames }]),
        serde_json::json!([{ "name": "frog", "frames": frames }, { "name": "frog", "frames": frames }]),
        serde_json::json!([{ "name": "frog" }]),
        serde_json::json!([{ "name": "frog", "label": " ", "frames": frames }]),
        serde_json::json!([{ "name": "frog", "frames": frames, "parts": { "hat": "images/b.png" } }]),
    ] {
        let m = manifest(serde_json::json!({ "costumes": costumes }), false);
        assert!(read(&m).is_err(), "{costumes}");
    }
    let many: Vec<_> = (0..=MAX_COSTUMES)
        .map(|i| serde_json::json!({ "name": format!("c{i}"), "frames": frames }))
        .collect();
    assert!(read(&manifest(serde_json::json!({ "costumes": many }), false)).is_err());
}

#[test]
fn anchors_stay_on_the_canvas() {
    for anchors in [
        serde_json::json!({ "head": { "x": 401, "y": 10 } }),
        serde_json::json!({ "feet": { "x": 10, "y": -1 } }),
        serde_json::json!({ "hit_box": { "x": 10, "y": 10, "w": 0, "h": 10 } }),
        serde_json::json!({ "hit_box": { "x": 300, "y": 10, "w": 200, "h": 10 } }),
    ] {
        let m = manifest(serde_json::json!({ "anchors": anchors }), false);
        assert!(read(&m).is_err(), "{anchors}");
    }
}

#[test]
fn files_without_the_new_fields_write_the_same_bytes() {
    let m = read(&manifest(serde_json::json!({}), false)).expect("valid");
    let text = String::from_utf8(m.to_json().expect("json")).expect("utf-8");
    assert!(!text.contains("costumes") && !text.contains("anchors"));
}
