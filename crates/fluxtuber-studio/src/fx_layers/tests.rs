use super::*;
use fluxtuber_format::effect;

/// The built-in tomato without its sounds, so the shape these tests walk stays put.
fn tomato() -> Value {
    let mut m = effect::builtin("tomato").expect("tomato").json.clone();
    let quiet = |list: &mut Value| {
        if let Some(list) = list.as_array_mut() {
            list.retain(|l| l["kind"] != "sound");
        }
    };
    quiet(&mut m["layers"]);
    quiet(&mut m["layers"][0]["on_hit"]);
    m
}

fn valid(manifest: &Value) -> bool {
    effect::check(manifest).problems.is_empty()
}

#[test]
fn rows_show_branches_under_throws() {
    let rows = rows(&tomato());
    let shape: Vec<(u8, Option<Branch>, &str)> = rows
        .iter()
        .map(|r| (r.depth, r.heading, r.kind.as_str()))
        .collect();
    assert_eq!(
        shape,
        [
            (0, None, "throw"),
            (1, Some(Branch::OnHit), ""),
            (2, None, "sprite"),
            (2, None, "motion"),
            (1, Some(Branch::OnMiss), ""),
            (2, None, "motion"),
        ]
    );
    let child = rows[3].path;
    assert_eq!(
        get(&tomato(), child).map(kind_of).as_deref(),
        Some("motion")
    );
}

#[test]
fn every_new_layer_passes_the_checker() {
    for kind in KINDS {
        let mut m = effect::builtin("shake").expect("shake").json.clone();
        add(&mut m, kind, None).expect("added");
        // A sound needs its file in the effect; the manifest alone is still well formed.
        assert!(valid(&m), "{kind}: {:?}", effect::check(&m).problems);
    }
}

#[test]
fn edits_keep_the_effect_valid_and_return_the_new_place() {
    let mut m = tomato();
    let hit = LayerPath {
        top: 0,
        child: Some((Branch::OnHit, 0)),
    };
    let down = shift(&mut m, hit, false).expect("moved");
    assert_eq!(down.child, Some((Branch::OnHit, 1)));
    assert!(shift(&mut m, down, false).is_none(), "already last");
    let copy = duplicate(&mut m, down).expect("copied");
    assert_eq!(copy.child, Some((Branch::OnHit, 2)));
    toggle(&mut m, copy);
    assert_eq!(
        get(&m, copy).and_then(|l| l.get("enabled")),
        Some(&json!(false))
    );
    toggle(&mut m, copy);
    assert!(get(&m, copy).and_then(|l| l.get("enabled")).is_none());
    let after = remove(&mut m, copy).expect("removed");
    assert_eq!(after.child, Some((Branch::OnHit, 1)));
    let added = add(&mut m, "text", Some((0, Branch::OnMiss))).expect("added");
    assert_eq!(added.child, Some((Branch::OnMiss, 1)));
    assert!(valid(&m), "{:?}", effect::check(&m).problems);
}

#[test]
fn removing_the_last_child_selects_its_throw() {
    let mut m = tomato();
    let miss = LayerPath {
        top: 0,
        child: Some((Branch::OnMiss, 0)),
    };
    assert_eq!(remove(&mut m, miss), Some(LayerPath::top(0)));
}

#[test]
fn spans_follow_plain_and_random_numbers() {
    let layer = json!({ "kind": "sprite", "at_ms": 100, "duration_ms": { "rand": [200, 400] },
        "count": 3, "every_ms": 50 });
    assert_eq!(span(&layer), (100.0, 400.0));
    assert_eq!(
        span(&json!({ "kind": "throw", "flight_ms": 480 })),
        (0.0, 480.0)
    );
}
