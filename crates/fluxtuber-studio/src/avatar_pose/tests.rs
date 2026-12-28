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

#[test]
fn swaying_parts_move_with_the_clock_like_the_overlay() {
    let m = rig(serde_json::json!([
        { "id": "hair", "image": "images/hair.png", "x": 100, "y": 100,
          "wobble": { "x_amp": 4, "x_freq": 0.25, "y_amp": 2, "y_freq": 0.5 } }
    ]));
    let AvatarBody::Rig(r) = &m.avatar else {
        panic!("rig");
    };
    let still = pose_at(&r.parts, Look::REST, None);
    assert_eq!((still[0].x, still[0].y), (100.0, 100.0));
    // A quarter of the x cycle and half of the y cycle: x at its widest, y back in the middle.
    let moved = pose_at(
        &r.parts,
        Look::REST,
        Some(Clock {
            seconds: 1.0,
            since_talk_ms: None,
        }),
    );
    assert!((moved[0].x - 104.0).abs() < 1e-3 && (moved[0].y - 100.0).abs() < 1e-3);
}

#[test]
fn expressions_hide_parts_with_children_and_swap_pictures() {
    let m = rig(serde_json::json!([
        { "id": "head", "image": "images/head.png" },
        { "id": "hat", "image": "images/hat.png", "parent": "head" },
        { "id": "eyes", "image": "images/eyes.png", "parent": "head" }
    ]));
    let AvatarBody::Rig(r) = &m.avatar else {
        panic!("rig");
    };
    let mut shown = Shown::default();
    shown.hidden.insert("hat".to_owned());
    shown
        .swaps
        .insert("eyes".to_owned(), "images/sleepy.png".to_owned());
    let images: Vec<String> = pose_shown(&r.parts, Look::REST, None, &shown)
        .into_iter()
        .map(|p| p.image)
        .collect();
    assert_eq!(images, ["images/head.png", "images/sleepy.png"]);
    shown.hidden.insert("head".to_owned());
    assert!(pose_shown(&r.parts, Look::REST, None, &shown).is_empty());
}

#[test]
fn an_expression_moves_a_part_and_its_children() {
    let m = rig(serde_json::json!([
        { "id": "arm", "image": "images/arm.png", "x": 100, "y": 50 },
        { "id": "hand", "image": "images/hand.png", "parent": "arm", "x": 20 }
    ]));
    let AvatarBody::Rig(r) = &m.avatar else {
        panic!("rig");
    };
    let mut shown = Shown::default();
    shown.moves.insert(
        "arm".to_owned(),
        fluxtuber_format::expression::Nudge {
            dx: 10.0,
            dy: -30.0,
            turn_deg: 90.0,
        },
    );
    let placed = pose_shown(&r.parts, Look::REST, None, &shown);
    let at = |id: &str| {
        let p = placed.iter().find(|p| p.id == id).expect(id);
        (p.x.round(), p.y.round(), p.angle_deg.round())
    };
    assert_eq!(at("arm"), (110.0, 20.0, 90.0));
    // The hand, 20 along the arm, is now 20 below it, as the arm turned a quarter round.
    assert_eq!(at("hand"), (110.0, 40.0, 90.0));
}

#[test]
fn a_scream_mouth_takes_the_place_of_the_talking_mouth() {
    let m = rig(serde_json::json!([
        { "id": "talk", "image": "images/talk.png", "mouth": "open" },
        { "id": "shut", "image": "images/shut.png", "mouth": "closed" },
        { "id": "scream", "image": "images/scream.png", "mouth": "open", "scream": "open" },
        { "id": "calm", "image": "images/calm.png", "scream": "closed" }
    ]));
    let AvatarBody::Rig(r) = &m.avatar else {
        panic!("a rig");
    };
    let shown =
        |look: Look| -> Vec<String> { pose(&r.parts, look).into_iter().map(|p| p.id).collect() };
    let talking = Look {
        talking: true,
        ..Look::REST
    };
    assert_eq!(shown(talking), ["talk", "calm"]);
    let screaming = Look {
        screaming: true,
        ..talking
    };
    assert_eq!(shown(screaming), ["scream"]);
    assert_eq!(
        shown(Look {
            screaming: true,
            ..Look::REST
        }),
        ["shut", "calm"],
        "no screaming without talking"
    );
    // Without a scream part the talking mouth stays while screaming.
    let plain: Vec<_> = r
        .parts
        .iter()
        .filter(|p| p.id != "scream")
        .cloned()
        .collect();
    let ids: Vec<String> = pose(&plain, screaming).into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["talk", "calm"]);
}

#[test]
fn vowel_mouths_take_the_place_of_the_plain_one_as_in_the_overlay() {
    let m = rig(serde_json::json!([
        { "id": "shut", "image": "images/s.png", "mouth": "closed" },
        { "id": "talk", "image": "images/t.png", "mouth": "open" },
        { "id": "a", "image": "images/a.png", "mouth": "open", "vowel": "a" },
        { "id": "o", "image": "images/o.png", "mouth": "open", "vowel": "o" },
        { "id": "scream", "image": "images/x.png", "mouth": "open", "scream": "open" }
    ]));
    let AvatarBody::Rig(r) = &m.avatar else {
        panic!("a rig");
    };
    let shown = |look: Look| -> Vec<String> {
        pose(&r.parts, look.for_parts(&r.parts))
            .into_iter()
            .map(|p| p.id)
            .collect()
    };
    let talk = |vowel| Look {
        talking: true,
        vowel,
        ..Look::REST
    };
    assert_eq!(shown(Look::REST), ["shut"]);
    assert_eq!(shown(talk(None)), ["talk"]);
    assert_eq!(shown(talk(Some(Vowel::O))), ["o"]);
    assert_eq!(shown(talk(Some(Vowel::E))), ["talk"], "no mouth for e");
    let scream = Look {
        screaming: true,
        ..talk(Some(Vowel::A))
    };
    assert_eq!(shown(scream), ["scream"]);
    // Drawn only with vowel mouths: talk without a vowel shows the a mouth.
    let only: Vec<Part> = r
        .parts
        .iter()
        .filter(|p| p.id == "shut" || p.vowel.is_some())
        .cloned()
        .collect();
    let look = talk(None).for_parts(&only);
    assert_eq!(look.vowel, Some(Vowel::A));
}
