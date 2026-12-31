use fluxtuber_format::{AvatarBody, Manifest};

use super::*;

fn parts(json: serde_json::Value) -> Vec<Part> {
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 400, "height": 400 },
        "avatar": { "kind": "rig", "parts": json }
    });
    let manifest = Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("valid");
    match manifest.avatar {
        AvatarBody::Rig(rig) => rig.parts,
        AvatarBody::Frames(_) => Vec::new(),
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn turned_group() -> Vec<Part> {
    parts(serde_json::json!([
        { "id": "head", "x": 200, "y": 100, "rotation_deg": 90, "scale": 2, "z": 0 },
        { "id": "ear", "image": "images/ear.png", "parent": "head", "x": 10, "y": 0,
          "pivot_x": 5, "pivot_y": 5, "z": 1 },
        { "id": "tail", "image": "images/tail.png", "parent": "ear", "x": 3, "y": 0, "z": 2 }
    ]))
}

#[test]
fn a_part_in_a_turned_group_lands_where_it_is_put() {
    let mut p = turned_group();
    move_to(&mut p, "ear", 150.0, 140.0);
    let (world, _) = frames(&p, "ear").expect("ear");
    assert!(near(world.x, 150.0) && near(world.y, 140.0), "{world:?}");
}

#[test]
fn turning_counts_the_parents_turn() {
    let mut p = turned_group();
    turn_to(&mut p, "ear", 100.0);
    let ear = p.iter().find(|x| x.id == "ear").expect("ear");
    assert!(near(ear.rotation_deg, 10.0));
    turn_to(&mut p, "ear", -260.0);
    let ear = p.iter().find(|x| x.id == "ear").expect("ear");
    assert!(near(ear.rotation_deg, 10.0), "kept between -180 and 180");
}

#[test]
fn moving_the_pivot_leaves_everything_in_place() {
    let mut p = turned_group();
    turn_to(&mut p, "ear", 130.0);
    let before_ear = frames(&p, "ear").expect("ear").0;
    let before_tail = frames(&p, "tail").expect("tail").0;
    // The ear's picture corner that is to become the pivot, on the canvas.
    let corner = before_ear.apply(20.0 - 5.0, 30.0 - 5.0);
    set_pivot(&mut p, "ear", 20.0, 30.0);
    let after_ear = frames(&p, "ear").expect("ear").0;
    assert!(near(after_ear.x, corner.0) && near(after_ear.y, corner.1));
    // The picture's top left corner did not move.
    let tl_before = before_ear.apply(-5.0, -5.0);
    let tl_after = after_ear.apply(-20.0, -30.0);
    assert!(near(tl_before.0, tl_after.0) && near(tl_before.1, tl_after.1));
    let after_tail = frames(&p, "tail").expect("tail").0;
    assert!(near(before_tail.x, after_tail.x) && near(before_tail.y, after_tail.y));
}

#[test]
fn restacking_swaps_with_the_next_part_and_renumbers() {
    let mut p = parts(serde_json::json!([
        { "id": "a", "image": "images/a.png", "z": 5 },
        { "id": "b", "image": "images/b.png", "z": 5 },
        { "id": "c", "image": "images/c.png", "z": 9 }
    ]));
    restack(&mut p, "a", true);
    let names: Vec<&str> = top_down(&p).into_iter().map(|x| x.id.as_str()).collect();
    assert_eq!(names, ["c", "a", "b"]);
    restack(&mut p, "c", true);
    let names: Vec<&str> = top_down(&p).into_iter().map(|x| x.id.as_str()).collect();
    assert_eq!(names, ["c", "a", "b"], "the top part stays on top");
}

#[test]
fn sizes_stay_in_bounds() {
    let mut p = turned_group();
    size_to(&mut p, "ear", 0.0);
    assert!(near(p[1].scale, MIN_SCALE));
    assert_eq!(depth(&p, &p[2]), 2);
}

#[test]
fn the_preview_talks_in_bursts_blinks_and_jumps_once_per_burst() {
    assert!(
        Speech::MadeUp.talking(0) && Speech::MadeUp.talking(150) && !Speech::MadeUp.talking(300)
    );
    assert!((0..6000).step_by(50).any(|ms| !Speech::MadeUp.talking(ms)));
    let blink = Some(Blink {
        interval_ms: 4000,
        duration_ms: 150,
    });
    assert!(!blinking_at(100, blink) && blinking_at(3900, blink) && !blinking_at(4000, blink));
    assert!(!blinking_at(3900, None));
    let bounce = Some(Bounce {
        height_px: 12.0,
        duration_ms: 250,
        kind: BounceKind::Start,
        shift_px: 0.0,
        turn_deg: 0.0,
        grow: 0.0,
    });
    // The burst from 450 ms rises and falls within 250 ms, then stays down while talking.
    assert!(Speech::MadeUp.talking(450) && !Speech::MadeUp.talking(400));
    assert!((lift_at(575, bounce) - 12.0).abs() < 0.1);
    assert_eq!(lift_at(720, bounce), 0.0);
    assert_eq!(lift_at(300, bounce), 0.0, "silent");
}

#[test]
fn checks_name_what_an_artist_should_fix() {
    use std::collections::HashMap;

    use checks::{Problem, problems};
    let p = parts(serde_json::json!([
        { "id": "body", "name": "тіло", "image": "images/body.png", "x": 200, "y": 200 },
        { "id": "far", "image": "images/far.png", "x": 900, "y": 200 },
        { "id": "hair", "image": "images/hair.png", "x": 600, "y": 100, "pivot_x": 500,
          "spin": { "deg_per_s": 30 } },
        { "id": "tail", "image": "images/hair.png", "x": 700, "y": 100, "pivot_x": 500,
          "wobble": { "x_amp": 4, "x_freq": 0.6, "y_amp": 2, "y_freq": 0.9 } },
        { "id": "lost", "image": "images/lost.png" },
        { "id": "big", "image": "images/big.png", "x": 100, "y": 100, "pivot_x": 1000, "pivot_y": 1000 }
    ]));
    let sizes: HashMap<String, (f32, f32)> = [
        ("images/body.png", (100.0, 100.0)),
        ("images/far.png", (50.0, 50.0)),
        ("images/hair.png", (60.0, 40.0)),
        ("images/big.png", (3000.0, 2000.0)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let found = problems(&p, &sizes, (400.0, 400.0));
    assert_eq!(
        found,
        [
            Problem::NoMouth,
            Problem::NoBlink,
            Problem::OffCanvas("far".into()),
            Problem::PivotOutside("hair".into()),
            Problem::Unreadable("lost".into()),
            Problem::Huge("big".into(), 3000, 2000),
        ]
    );
    // On a 4K canvas a picture of 3000 pixels is the artist's choice, not a mistake.
    let on_4k = problems(&p, &sizes, (4320.0, 4320.0));
    assert!(!on_4k.iter().any(|f| matches!(f, Problem::Huge(..))));
}

#[test]
fn a_layer_dropped_on_another_takes_its_place() {
    let mut p = parts(serde_json::json!([
        { "id": "a", "image": "images/a.png", "z": 0 },
        { "id": "b", "image": "images/b.png", "z": 1 },
        { "id": "c", "image": "images/c.png", "z": 2 },
        { "id": "d", "image": "images/d.png", "z": 3 }
    ]));
    let order = |p: &[Part]| -> Vec<String> {
        top_down(p)
            .into_iter()
            .rev()
            .map(|x| x.id.clone())
            .collect()
    };
    move_to_place(&mut p, "a", "c");
    assert_eq!(order(&p), ["b", "c", "a", "d"]);
    move_to_place(&mut p, "d", "b");
    assert_eq!(order(&p), ["d", "b", "c", "a"]);
    move_to_place(&mut p, "d", "nobody");
    assert_eq!(order(&p), ["d", "b", "c", "a"]);
}

#[test]
fn rhythm_jumps_again_and_loudness_stays_up_while_talking() {
    let rhythm = Some(Bounce {
        height_px: 10.0,
        duration_ms: 100,
        kind: BounceKind::Rhythm,
        shift_px: 0.0,
        turn_deg: 0.0,
        grow: 0.0,
    });
    // The burst from 450 ms lasts 300 ms: a jump peaks at 500, 600 and 700 ms.
    for peak in [500, 600, 700] {
        assert!((lift_at(peak, rhythm) - 10.0).abs() < 0.1, "peak at {peak}");
    }
    assert_eq!(lift_at(300, rhythm), 0.0, "silent");
    let loud = Some(Bounce {
        height_px: 10.0,
        duration_ms: 100,
        kind: BounceKind::Loudness,
        shift_px: 0.0,
        turn_deg: 0.0,
        grow: 0.0,
    });
    for ms in (450..750).step_by(10) {
        let lift = lift_at(ms, loud);
        assert!((3.0..=10.0).contains(&lift), "{lift} at {ms}");
    }
    assert_eq!(lift_at(300, loud), 0.0, "silent");
}

#[test]
fn the_squash_on_a_blink_follows_the_overlay() {
    let blink = Some(Blink {
        interval_ms: 1000,
        duration_ms: 100,
    });
    let at = |ms| (squish_at(ms, blink, 0.2) * 1000.0).round() / 1000.0;
    assert_eq!(at(500), 1.0, "before the first blink");
    assert_eq!(at(900), 0.833, "squeezed as the blink starts");
    assert_eq!(at(1150), 1.2, "tallest a quarter second later");
    assert_eq!(at(1250), 1.0, "back to its height");
    assert_eq!(at(1900), 0.833, "again at the next blink");
    assert_eq!(squish_at(900, None, 0.2), 1.0, "no blinking, no squash");
}
