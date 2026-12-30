//! PNGTuber Plus saves: where their parts land, what comes along, and damaged files.

use fluxtuber_format::Visibility;
use fluxtuber_import::WarningCode;

mod common;
use common::{assert_same_layout, centres, expected, fixtures, parts};

fn plus_bytes() -> Vec<u8> {
    std::fs::read(fixtures().join("plus_basic.save")).expect("fixture should load")
}

#[test]
fn pngtuber_plus_parts_land_where_plus_draws_them() {
    use fluxtuber_import::pngtuber_plus;
    let imported = pngtuber_plus::import(&plus_bytes(), "Plus").expect("imports");
    let archive = &imported.archive;
    assert_same_layout(&centres(archive), &expected("pngtuber_plus"), "body");
    let by_name = |n: &str| {
        parts(archive)
            .iter()
            .find(|p| p.name == n)
            .unwrap_or_else(|| panic!("{n} is missing"))
    };
    assert_eq!(by_name("mouth_open").mouth, Visibility::Open);
    assert_eq!(by_name("mouth_closed").mouth, Visibility::Closed);
    assert_eq!(by_name("eyes_closed").eyes, Visibility::Closed);
    assert_eq!(by_name("body").eyes, Visibility::Any);
    let hat = by_name("hat");
    assert_eq!(by_name("flower").parent.as_deref(), Some(hat.id.as_str()));
    assert_eq!(by_name("flower").z, 6, "draw order adds up down the tree");
    let sway = hat.wobble.expect("the hat sways");
    assert_eq!(sway.x_amp, 2.0);
    assert!((sway.x_freq - 0.477).abs() < 0.001, "{}", sway.x_freq);
    assert!(parts(archive).iter().all(|p| p.name != "ghost"));
    let sheet = by_name("sheet").sheet.expect("a sprite sheet");
    assert_eq!((sheet.columns, sheet.rows, sheet.fps), (2, 1, 10.0));
    assert!(by_name("scarf").ignore_bounce);
    assert!(!by_name("body").ignore_bounce);

    // Costume 2 adds the glasses; costumes 3 to 10 all take the scarf off, which is one mood.
    let moods = &archive.manifest.expressions;
    let names: Vec<&str> = moods.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["costume-2", "costume-3"]);
    assert_eq!(moods[0].show, [by_name("glasses").id.clone()]);
    assert!(moods[0].hide.is_empty());
    assert_eq!(moods[1].hide, [by_name("scarf").id.clone()]);

    let fx = &archive.manifest.effects;
    assert!(fx.blink.is_some(), "it has a blink picture");
    assert_eq!(fx.dim_when_silent, None);
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(
        !codes.contains(&WarningCode::MotionLinksIgnored),
        "turning by speed comes along"
    );
    assert!(
        !codes.contains(&WarningCode::AnimationIgnored),
        "sprite sheets come along"
    );

    let (source, again) =
        fluxtuber_import::import_any(&plus_bytes(), "Plus").expect("found by content");
    assert_eq!(source, fluxtuber_import::Source::PngtuberPlus);
    assert_eq!(&again.archive, archive);
}

#[test]
fn pngtuber_plus_trailing_and_clipped_sprites_come_along() {
    use fluxtuber_import::pngtuber_plus;
    // The scarf trails a tenth of the gap a frame, stretches and turns; the hat turns by its
    // speed without trailing, so it stays where it belongs and only turns.
    let mut save: serde_json::Value = serde_json::from_slice(&plus_bytes()).expect("json");
    save["7"]["drag"] = 10.into();
    save["7"]["stretchAmount"] = 5.into();
    save["7"]["rotDrag"] = 2.into();
    save["2"]["clipped"] = true.into();
    let bytes = serde_json::to_vec(&save).expect("json");
    let imported = pngtuber_plus::import(&bytes, "Plus").expect("imports");
    let named = |n: &str| {
        parts(&imported.archive)
            .iter()
            .find(|p| p.name == n)
            .cloned()
            .unwrap_or_else(|| panic!("{n} is missing"))
    };
    let drag = named("scarf").drag.expect("the scarf trails");
    assert_eq!((drag.follow_ms, drag.stretch, drag.turn), (158, 0.5, 20.0));
    let hat = named("hat").drag.expect("the hat turns by its speed");
    assert!(hat.stay && hat.turn != 0.0 && hat.stretch == 0.0, "{hat:?}");
    // The flower is clipped to the hat it hangs from; a top-level sprite would have nothing.
    assert!(named("flower").clip && !named("hat").clip);
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(
        !codes.contains(&WarningCode::MotionLinksIgnored),
        "the hat's turning comes along"
    );
}

#[test]
fn damaged_pngtuber_plus_saves_are_refused() {
    use fluxtuber_import::pngtuber_plus::import;
    let text = String::from_utf8(plus_bytes()).expect("text");
    let broken = text.replacen("Vector2(-5, -30)", "Vector2(-5)", 1);
    assert_eq!(
        import(broken.as_bytes(), "x").expect_err("pos").code(),
        "bad_pngtuber_plus"
    );
    let looped = text.replacen("\"parentId\": null", "\"parentId\": 102", 2);
    assert_eq!(
        import(looped.as_bytes(), "x").expect_err("loop").code(),
        "bad_pngtuber_plus"
    );
    assert_eq!(
        import(b"{}", "x").expect_err("empty").code(),
        "nothing_to_show"
    );
}

#[test]
fn pngtuber_plus_keys_that_hide_sprites_become_toggles() {
    use fluxtuber_import::pngtuber_plus;
    // The hat and the flower on it hide on G; the glasses and the scarf share F; "null" is no
    // key at all.
    let mut save: serde_json::Value = serde_json::from_slice(&plus_bytes()).expect("json");
    save["1"]["toggle"] = "G".into();
    save["6"]["toggle"] = "F".into();
    save["7"]["toggle"] = "F".into();
    save["0"]["toggle"] = "null".into();
    let bytes = serde_json::to_vec(&save).expect("json");
    let imported = pngtuber_plus::import(&bytes, "Plus").expect("imports");
    let id = |n: &str| {
        parts(&imported.archive)
            .iter()
            .find(|p| p.name == n)
            .map(|p| p.id.clone())
            .unwrap_or_else(|| panic!("{n} is missing"))
    };
    let toggles = &imported.archive.manifest.toggles;
    let names: Vec<&str> = toggles.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["key-g", "key-f"]);
    assert!(
        toggles.iter().all(|t| t.on),
        "Plus shows every sprite at first"
    );
    assert_eq!(toggles[0].label.as_deref(), Some("G"));
    assert_eq!(toggles[0].parts, [id("hat"), id("flower")]);
    assert_eq!(toggles[1].parts, [id("glasses"), id("scarf")]);
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(codes.contains(&WarningCode::ToggleKeysNotKept), "{codes:?}");
    // A save with no keys gets no toggles and no note.
    let plain = pngtuber_plus::import(&plus_bytes(), "Plus").expect("imports");
    assert!(plain.archive.manifest.toggles.is_empty());
    assert!(
        !plain
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::ToggleKeysNotKept)
    );
}

#[test]
fn pngtuber_plus_turn_limits_come_along() {
    use fluxtuber_import::pngtuber_plus;
    // The scarf may turn far one way and little the other; the hat's limits are Plus's own
    // defaults, wider than FluxTuber's 90 degrees, so nothing is written.
    let mut save: serde_json::Value = serde_json::from_slice(&plus_bytes()).expect("json");
    save["7"]["drag"] = 10.into();
    save["7"]["rotDrag"] = 2.into();
    save["7"]["rLimitMin"] = (-76).into();
    save["7"]["rLimitMax"] = 66.into();
    save["1"]["rotDrag"] = 2.into();
    save["1"]["rLimitMin"] = (-180).into();
    save["1"]["rLimitMax"] = 180.into();
    let bytes = serde_json::to_vec(&save).expect("json");
    let imported = pngtuber_plus::import(&bytes, "Plus").expect("imports");
    let drag = |n: &str| {
        parts(&imported.archive)
            .iter()
            .find(|p| p.name == n)
            .and_then(|p| p.drag)
            .unwrap_or_else(|| panic!("{n} should turn"))
    };
    let scarf = drag("scarf");
    assert_eq!((scarf.turn_min, scarf.turn_max), (Some(-76.0), Some(66.0)));
    let hat = drag("hat");
    assert_eq!((hat.turn_min, hat.turn_max), (None, None));
}

#[test]
fn pngtuber_plus_settings_beside_the_save_set_blink_and_jump() {
    use std::io::Write;
    let zip_of = |files: &[(&str, &[u8])]| {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            zip.start_file(*name, opts).expect("start entry");
            zip.write_all(data).expect("write entry");
        }
        zip.finish().expect("finish zip").into_inner()
    };
    let save = plus_bytes();
    // Plus's defaults, but a quicker blink and a higher jump that also comes on costume changes.
    let settings = br#"{"bounce": 400, "gravity": 1000, "blinkSpeed": 0.5,
        "blinkChance": 120, "bounceOnCostumeChange": true, "filtering": false,
        "costumeKeys": ["1", "2"]}"#;
    let bytes = zip_of(&[("avatar.save", &save), ("settings.pngtp", settings)]);
    let (source, imported) = fluxtuber_import::import_any(&bytes, "").expect("imports");
    assert_eq!(source, fluxtuber_import::Source::PngtuberPlus);
    let effects = &imported.archive.manifest.effects;
    let blink = effects.blink.expect("the avatar blinks");
    // 0.75 · 420 · 0.5 frames of waiting, then 120 frames on average, at 60 a second.
    assert_eq!((blink.interval_ms, blink.duration_ms), (4625, 200));
    let bounce = effects.bounce_on_talk.expect("the avatar jumps");
    assert_eq!((bounce.height_px, bounce.duration_ms), (80.0, 800));
    assert!(effects.bounce_on_mood);
    // Anti-aliasing off in Plus: sharp square pixels.
    assert!(effects.pixel_art);
    // The save alone in a zip still opens, with FluxTuber's own blink and jump.
    let alone = zip_of(&[("avatar.save", &save)]);
    let (_, plain) = fluxtuber_import::import_any(&alone, "").expect("imports");
    let direct = fluxtuber_import::pngtuber_plus::import(&save, "avatar").expect("imports");
    assert_eq!(
        plain.archive.manifest.effects,
        direct.archive.manifest.effects
    );
}
