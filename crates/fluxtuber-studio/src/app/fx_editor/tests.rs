use super::*;

fn editor() -> FxEditor {
    let e = effect::builtin("tomato").expect("tomato");
    let file = EffectFile {
        manifest: e.clone(),
        manifest_bytes: serde_json::to_vec(&e.json).expect("json"),
        media: BTreeMap::new(),
    };
    FxEditor::new("tomato-2".into(), file)
}

#[test]
fn edits_undo_and_redo() {
    let mut fx = editor();
    assert!(!fx.changed());
    fx.set_field("flight_ms", serde_json::json!(700));
    assert!(fx.changed());
    assert_eq!(fx.manifest["layers"][0]["flight_ms"], 700);
    fx.undo();
    assert_eq!(fx.manifest["layers"][0]["flight_ms"], 480);
    assert!(!fx.changed());
    fx.redo();
    assert_eq!(fx.manifest["layers"][0]["flight_ms"], 700);
    assert!(fx.file().is_ok(), "still a valid file");
}

#[test]
fn typing_into_one_field_is_one_undo_step() {
    let mut fx = editor();
    for typed in ["7", "70", "700"] {
        fx.set_field("flight_ms", number_value(typed).expect("number"));
    }
    fx.undo();
    assert_eq!(fx.manifest["layers"][0]["flight_ms"], 480);
    assert!(!fx.can_undo());
}

#[test]
fn names_change_in_the_window_language() {
    let mut fx = editor();
    let before = fx.manifest["name"].clone();
    fx.set_name("Новий помідор".into());
    assert_eq!(fx.name(), "Новий помідор");
    let other = if crate::i18n::current() == "uk" {
        "en"
    } else {
        "uk"
    };
    assert_eq!(
        fx.manifest["name"][other], before[other],
        "other languages stay"
    );
}

#[test]
fn number_fields_take_numbers_and_ranges() {
    assert_eq!(number_value(" 2,5 "), Some(serde_json::json!(2.5)));
    assert_eq!(
        number_value("800").map(|v| v.to_string()),
        Some("800".into())
    );
    assert_eq!(
        number_value(r#"{"rand":[1,3]}"#),
        Some(serde_json::json!({"rand": [1, 3]}))
    );
    assert_eq!(number_value("$count"), Some(serde_json::json!("$count")));
    assert_eq!(number_value("12a"), None);
    assert_eq!(number_value(""), None);
}

#[test]
fn broken_effects_are_not_saved() {
    let mut fx = editor();
    fx.set_field("flight_ms", serde_json::json!(5));
    assert!(!fx.problems().is_empty());
    assert!(fx.file().is_err());
}

#[test]
fn the_weight_follows_unsaved_edits() {
    let mut fx = editor();
    assert_eq!(fx.weight().weight, effect::Weight::Light);
    // Twenty tomatoes, each with its splat, are more than OBS should draw at once.
    fx.set_field("count", serde_json::json!(20));
    let report = fx.weight();
    assert_eq!(report.weight, effect::Weight::Heavy, "{report:?}");
    assert!(matches!(
        report.heaviest,
        Some(effect::Heaviest::Layer { index: 0, .. })
    ));
    fx.undo();
    assert_eq!(fx.weight().weight, effect::Weight::Light);
}
