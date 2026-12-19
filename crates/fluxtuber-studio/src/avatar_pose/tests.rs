use super::*;

fn rig(parts: serde_json::Value) -> Manifest {
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 400, "height": 400 },
        "avatar": { "kind": "rig", "parts": parts }
    });
    Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("valid")
}

#[test]
fn children_turn_and_grow_with_their_parents() {
    let m = rig(serde_json::json!([
        { "id": "arm", "image": "images/arm.png", "parent": "body", "x": 10, "y": 0, "z": 2 },
        { "id": "body", "image": "images/body.png", "x": 100, "y": 200, "rotation_deg": 90, "scale": 2, "z": 1 }
    ]));
    let pose = rest(&m);
    assert_eq!(pose.len(), 2);
    assert_eq!(pose[0].image, "images/body.png", "lower z first");
    let arm = &pose[1];
    assert!(
        (arm.x - 100.0).abs() < 1e-3 && (arm.y - 220.0).abs() < 1e-3,
        "{arm:?}"
    );
    assert!((arm.angle_deg - 90.0).abs() < 1e-3 && (arm.scale - 2.0).abs() < 1e-3);
}

#[test]
fn only_the_resting_pictures_show() {
    let m = rig(serde_json::json!([
        { "id": "open", "image": "images/open.png", "mouth": "open" },
        { "id": "shut", "image": "images/shut.png", "mouth": "closed" },
        { "id": "blink", "image": "images/blink.png", "eyes": "closed" },
        { "id": "eyes", "image": "images/eyes.png", "eyes": "open" },
        { "id": "muted", "image": "images/muted.png", "mic": "closed" },
        { "id": "group", "mouth": "open" },
        { "id": "in_group", "image": "images/tooth.png", "parent": "group" }
    ]));
    let shown: Vec<String> = rest(&m).into_iter().map(|p| p.image).collect();
    assert_eq!(shown, ["images/shut.png", "images/eyes.png"]);
}
