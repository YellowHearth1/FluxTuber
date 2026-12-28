use serde_json::{Value, json};

use super::*;
use crate::manifest::Manifest;

fn manifest(extra: Value, rig: bool) -> Value {
    let avatar = if rig {
        json!({ "kind": "rig", "parts": [
            { "id": "body", "image": "images/body.png" },
            { "id": "smile", "image": "images/smile.png", "parent": "body" },
            { "id": "tears", "image": "images/tears.png", "parent": "body" },
            { "id": "glasses", "image": "images/glasses.png", "parent": "body" },
            { "id": "cap", "image": "images/cap.png", "parent": "body" },
            { "id": "crown", "image": "images/crown.png", "parent": "body" }
        ] })
    } else {
        json!({ "kind": "frames", "idle": "images/idle.png", "talk": "images/talk.png" })
    };
    let mut m = json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 400, "height": 500 }, "avatar": avatar
    });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    m
}

fn read(value: &Value) -> crate::Result<Manifest> {
    Manifest::from_json(&serde_json::to_vec(value).expect("json"))
}

fn rig_moods() -> Value {
    json!({
        "expressions": [
            { "name": "sad", "label": "Сум", "parts": { "smile": "images/frown.png" },
              "show": ["tears"] },
            { "name": "sleepy", "hide": ["smile"] }
        ],
        "toggles": [
            { "name": "glasses", "label": "Окуляри", "parts": ["glasses"], "on": true },
            { "name": "cap", "parts": ["cap"], "group": "hats" },
            { "name": "crown", "parts": ["crown"], "group": "hats" }
        ]
    })
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn rig_moods_read_and_list_their_pictures() {
    let m = read(&manifest(rig_moods(), true)).expect("valid");
    assert_eq!(m.expressions.len(), 2);
    assert_eq!(m.toggles[1].group.as_deref(), Some("hats"));
    assert!(m.image_paths().contains("images/frown.png"));
    // Written back, the empty lists and the default "off" stay out of the file.
    let text = serde_json::to_string(&m).expect("json");
    assert!(!text.contains("\"on\":false") && !text.contains("\"show\":[]"));

    let frames = read(&manifest(
        json!({ "expressions": [ { "name": "angry",
            "frames": { "idle": "images/angry.png", "talk": "images/angry-talk.png" } } ] }),
        false,
    ))
    .expect("frames");
    assert!(frames.image_paths().contains("images/angry-talk.png"));
}

#[test]
fn broken_moods_and_toggles_are_refused() {
    let cases = [
        (
            json!({ "expressions": [ { "name": "Sad", "hide": ["smile"] } ] }),
            true,
            "name",
        ),
        (
            json!({ "expressions": [ { "name": "a", "hide": ["smile"] }, { "name": "a", "hide": ["smile"] } ] }),
            true,
            "twice",
        ),
        (json!({ "expressions": [ { "name": "a" } ] }), true, "needs"),
        (
            json!({ "expressions": [ { "name": "a", "hide": ["nose"] } ] }),
            true,
            "unknown part",
        ),
        (
            json!({ "expressions": [ { "name": "a", "show": ["tears"], "hide": ["tears"] } ] }),
            true,
            "both",
        ),
        (
            json!({ "expressions": [ { "name": "a", "hide": ["smile"] } ] }),
            false,
            "only for rigs",
        ),
        (
            json!({ "expressions": [ { "name": "a", "label": " ", "hide": ["smile"] } ] }),
            true,
            "label",
        ),
        (
            json!({ "toggles": [ { "name": "g", "parts": [] } ] }),
            true,
            "at least one",
        ),
        (
            json!({ "toggles": [ { "name": "g", "parts": ["cap", "cap"] } ] }),
            true,
            "twice",
        ),
        (
            json!({ "toggles": [ { "name": "g", "parts": ["cap"] } ] }),
            false,
            "only for rigs",
        ),
        (
            json!({ "toggles": [ { "name": "g", "parts": ["cap"], "group": "Hats" } ] }),
            true,
            "group",
        ),
        (
            json!({ "toggles": [
            { "name": "a", "parts": ["cap"], "group": "hats", "on": true },
            { "name": "b", "parts": ["crown"], "group": "hats", "on": true } ] }),
            true,
            "starts on",
        ),
    ];
    for (extra, rig, wanted) in cases {
        let err = read(&manifest(extra.clone(), rig)).expect_err(&extra.to_string());
        assert!(err.to_string().contains(wanted), "{extra}: {err}");
    }
}

#[test]
fn moods_and_toggles_decide_what_shows() {
    let m = read(&manifest(rig_moods(), true)).expect("valid");
    let (e, t) = (&m.expressions, &m.toggles);
    let start = toggles_at_start(t);
    assert_eq!(start, set(&["glasses"]));

    // As drawn: tears only come with the sad mood, the hats are off.
    let plain = shown(e, t, None, &start);
    assert_eq!(plain.hidden, set(&["cap", "crown", "tears"]));
    assert!(plain.swaps.is_empty());

    let sad = shown(e, t, Some("sad"), &start);
    assert_eq!(sad.hidden, set(&["cap", "crown"]));
    assert_eq!(sad.swaps["smile"], "images/frown.png");

    let sleepy = shown(e, t, Some("sleepy"), &BTreeSet::new());
    assert_eq!(
        sleepy.hidden,
        set(&["cap", "crown", "glasses", "smile", "tears"])
    );
    // A name the file does not have shows the avatar as drawn.
    assert_eq!(shown(e, t, Some("nope"), &start), plain);
}

#[test]
fn flipping_a_toggle_respects_its_group() {
    let m = read(&manifest(rig_moods(), true)).expect("valid");
    let t = &m.toggles;
    let on = flip(t, &toggles_at_start(t), "cap");
    assert_eq!(on, set(&["cap", "glasses"]));
    let on = flip(t, &on, "crown");
    assert_eq!(
        on,
        set(&["crown", "glasses"]),
        "the cap goes when the crown comes"
    );
    let on = flip(t, &on, "crown");
    assert_eq!(on, set(&["glasses"]));
    assert_eq!(flip(t, &on, "nothing"), on);
}

#[test]
fn a_mood_can_move_parts_of_a_rig() {
    let wave = json!({ "expressions": [
        { "name": "wave", "moves": { "body": { "dx": 10, "dy": -5, "turn_deg": 30 } } }
    ] });
    let m = read(&manifest(wave, true)).expect("a mood that only moves a part is enough");
    let shown = shown(&m.expressions, &[], Some("wave"), &BTreeSet::new());
    assert_eq!(
        shown.moves.get("body"),
        Some(&Nudge {
            dx: 10.0,
            dy: -5.0,
            turn_deg: 30.0
        })
    );
    assert!(
        super::shown(&m.expressions, &[], None, &BTreeSet::new())
            .moves
            .is_empty()
    );
    let broken = |moves: Value, rig: bool| {
        read(&manifest(
            json!({ "expressions": [{ "name": "wave", "moves": moves }] }),
            rig,
        ))
        .is_err()
    };
    assert!(
        broken(json!({ "nobody": { "dx": 1 } }), true),
        "unknown part"
    );
    assert!(
        broken(json!({ "body": { "turn_deg": 400 } }), true),
        "too far round"
    );
    assert!(
        broken(json!({ "body": { "dx": 1e9 } }), true),
        "too far away"
    );
    assert!(
        broken(json!({ "body": { "dx": 1 } }), false),
        "frames avatars have no parts"
    );
}
