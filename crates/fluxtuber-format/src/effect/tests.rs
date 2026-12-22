use serde_json::{Value, json};

use super::*;

fn tomato() -> Value {
    serde_json::from_str(BUILTIN_FILES[5]).expect("tomato json")
}

fn problems(v: &Value) -> Vec<String> {
    check(v)
        .problems
        .into_iter()
        .map(|p| format!("{}: {}", p.at, p.what))
        .collect()
}

#[test]
fn builtins_read_in_order_and_fit_the_budget() {
    let ids: Vec<_> = builtins().iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, BUILTIN_IDS);
    for text in BUILTIN_FILES {
        let report = check(&serde_json::from_str(text).expect("json"));
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(report.one_shot_ms > 0.0 && report.one_shot_ms <= check::MAX_ONE_SHOT_MS);
        assert!(report.media.is_empty(), "built-ins draw shapes only");
    }
    let t = builtin("tomato").expect("tomato");
    assert_eq!((t.name.get("uk"), t.name.get("de")), ("Помідор", "Tomato"));
    assert_eq!(t.params[0].key, "hit_chance");
    assert_eq!(t.params[0].range(), (0.0, 100.0));
}

#[test]
fn examples_pass_and_list_their_media() {
    for text in [
        include_str!("../../../../docs/effects/examples/frog-costume.json"),
        include_str!("../../../../docs/effects/examples/gif-tomato-rain.json"),
    ] {
        let report = check(&serde_json::from_str(text).expect("json"));
        assert!(report.problems.is_empty(), "{:?}", report.problems);
        assert!(!report.media.is_empty());
    }
}

#[test]
fn newer_files_and_broken_json_get_clear_errors() {
    let mut v = tomato();
    v["format_version"] = 2.into();
    v["layers"] = json!("whatever a newer version has");
    let err = read_manifest(v.to_string().as_bytes()).expect_err("newer");
    assert_eq!(err, EffectError::NewerVersion { found: 2 });
    assert!(err.to_string().contains("newer FluxTuber"));
    assert!(matches!(
        read_manifest(b"{not json"),
        Err(EffectError::NotJson(_))
    ));
    let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert_eq!(read_manifest(&big), Err(EffectError::TooBig));
}

#[test]
fn a_motion_can_move_one_part() {
    let v: Value = serde_json::from_str(include_str!(
        "../../../../docs/effects/examples/hat-wiggle.json"
    ))
    .expect("json");
    assert_eq!(problems(&v), Vec::<String>::new());
    for wrong in [json!(""), json!("   "), json!(7), json!("x".repeat(101))] {
        let mut v = v.clone();
        v["layers"][0]["part"] = wrong.clone();
        assert_eq!(
            problems(&v),
            ["layers[0]: part is a part id or name, 1 to 100 characters"],
            "{wrong}"
        );
    }
}

#[test]
fn every_problem_is_reported_with_its_place() {
    let mut v = tomato();
    v["id"] = "Tomato!".into();
    let throw = &mut v["layers"][0];
    throw["flight_ms"] = 99_999.into();
    throw["hit_chance"] = "$missing".into();
    throw["image"] = "https://example.com/x.png".into();
    throw["on_hit"] = json!([{ "kind": "throw" }]);
    let found = problems(&v);
    for expected in [
        "id: 1..64 of a-z 0-9 - _",
        "layers[0].flight_ms: 99999 outside 100..5000",
        "layers[0].hit_chance: undeclared parameter $missing",
        "layers[0].image: bad picture path \"https://example.com/x.png\"",
        "layers[0].on_hit[0]: a throw can not sit inside on_hit/on_miss",
    ] {
        assert!(
            found.iter().any(|f| f == expected),
            "{expected} not in {found:#?}"
        );
    }
    let err = read_manifest(v.to_string().as_bytes()).expect_err("invalid");
    assert!(err.to_string().starts_with("id: "), "{err}");
}

#[test]
fn numbers_take_random_and_parameter_forms() {
    let sprite = |at_ms: Value| {
        json!({
            "format": "fluxtuber-effect", "format_version": 1, "id": "x", "name": "X",
            "params": [{ "key": "wait", "kind": "seconds", "min": 0, "max": 2, "default": 1 }],
            "layers": [{
                "kind": "sprite", "image": "builtin:star", "at_ms": at_ms,
                "size": { "of": "height", "value": { "rand": [0.1, 0.2], "as": "s" } },
                "at": { "anchor": "head", "dx": { "use": "s", "mul": 0.5 } },
                "duration_ms": 500
            }]
        })
    };
    assert_eq!(problems(&sprite(json!("$wait"))), Vec::<String>::new());
    let report = check(&sprite(json!("$wait")));
    assert_eq!(report.one_shot_ms, 2500.0, "2 s at most, then 500 ms");
    assert_eq!(
        problems(&sprite(json!({ "rand": [5, 1] }))),
        ["layers[0].at_ms: rand needs [min, max] with min <= max"]
    );
    let mut v = sprite(json!(0));
    v["layers"][0]["at"]["dx"] = json!({ "use": "nothing" });
    assert_eq!(
        problems(&v),
        ["layers[0].at.dx: 'use' of \"nothing\" before its 'as'"]
    );
    v["layers"][0]["at"]["dx"] = json!(true);
    assert_eq!(problems(&v), ["layers[0].at.dx: not a number form: true"]);
}

#[test]
fn too_many_sprites_break_the_overlay_budget() {
    let mut v = tomato();
    v["layers"] = json!([{
        "kind": "sprite", "image": "builtin:heart", "count": 50,
        "size": { "of": "height", "value": 0.1 }, "at": { "anchor": "body" }, "duration_ms": 100
    }]);
    assert_eq!(
        problems(&v),
        ["layers: peak of 50 nodes > overlay budget 48"]
    );
}

/// The Python checker is written separately from this one; both must agree on every built-in
/// and example: no problems, the same longest one-shot part and the same node peak.
#[test]
fn agrees_with_the_independent_python_checker() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = match std::process::Command::new("python3")
        .arg("-I")
        .arg(root.join("tools/effects/check_effects.py"))
        .arg(root.join("docs/effects/builtin"))
        .arg(root.join("docs/effects/examples"))
        .output()
    {
        Ok(out) => out,
        Err(e) => {
            eprintln!("python3 is not available, skipping the cross-check: {e}");
            return;
        }
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut seen = 0;
    for line in text.lines() {
        // "ok    tomato.json: 940 ms, peak 2 nodes, media: none"
        let Some(rest) = line.strip_prefix("ok    ") else {
            panic!("python checker said: {line}");
        };
        let (file, rest) = rest.split_once(": ").expect("file name");
        let ms: f64 = rest
            .split(" ms")
            .next()
            .expect("ms")
            .parse()
            .expect("number");
        let nodes: f64 = rest
            .split("peak ")
            .nth(1)
            .and_then(|r| r.split(' ').next())
            .expect("nodes")
            .parse()
            .expect("number");
        let folder = if BUILTIN_IDS.contains(&file.trim_end_matches(".json")) {
            "builtin"
        } else {
            "examples"
        };
        let path = root.join("docs/effects").join(folder).join(file);
        let json: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
        let report = check(&json);
        assert!(report.problems.is_empty(), "{file}: {:?}", report.problems);
        assert_eq!(
            (report.one_shot_ms.round(), report.nodes),
            (ms, nodes),
            "{file}"
        );
        seen += 1;
    }
    assert_eq!(seen, 11);
}
