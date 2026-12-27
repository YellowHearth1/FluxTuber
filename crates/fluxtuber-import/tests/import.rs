//! Importer tests against fixtures from the independent Python writer in `tools/import/`.
//!
//! `import_expected.json` holds where each picture's centre lands, worked out in Python with
//! Remix's and RahiTuber's own placement rules. The tests work out the same centres from the
//! imported `.fluxtuber` rig with FluxTuber's rules and compare, so both sides must agree.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fluxtuber_format::{AvatarArchive, AvatarBody, Part, Visibility};
use fluxtuber_import::{ImportError, WarningCode, png, rahituber, remix};

const TOLERANCE_PX: f64 = 0.05;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn expected(program: &str) -> HashMap<String, (f64, f64)> {
    let text = std::fs::read_to_string(fixtures().join("import_expected.json"))
        .expect("fixture should load");
    let all: serde_json::Value = serde_json::from_str(&text).expect("fixture should load");
    all[program]
        .as_object()
        .expect("fixture should load")
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                (
                    v[0].as_f64().expect("fixture should load"),
                    v[1].as_f64().expect("fixture should load"),
                ),
            )
        })
        .collect()
}

fn parts(archive: &AvatarArchive) -> &[Part] {
    match &archive.manifest.avatar {
        AvatarBody::Rig(rig) => &rig.parts,
        AvatarBody::Frames(_) => panic!("expected a rig"),
    }
}

/// Resting centre of each part's picture, by FluxTuber's rules (as the overlay draws it).
/// Parts with the same name get " 2", " 3" in file order, like the Python writer.
fn centres(archive: &AvatarArchive) -> HashMap<String, (f64, f64)> {
    let parts = parts(archive);
    let by_id: HashMap<&str, &Part> = parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut out = HashMap::new();
    for part in parts {
        let Some(image) = &part.image else { continue };
        let mut chain = vec![part];
        while let Some(parent) = chain.last().and_then(|p| p.parent.as_deref()) {
            chain.push(by_id[parent]);
        }
        let (mut x, mut y, mut angle, mut scale) = (0.0f64, 0.0f64, 0.0f64, 1.0f64);
        for p in chain.iter().rev() {
            let (s, c) = angle.sin_cos();
            let (lx, ly) = (f64::from(p.x), f64::from(p.y));
            x += scale * (lx * c - ly * s);
            y += scale * (lx * s + ly * c);
            angle += f64::from(p.rotation_deg).to_radians();
            scale *= f64::from(p.scale);
        }
        let (w, h) = png::size(&archive.images[image]).expect("fixture should load");
        // A sprite sheet is placed by one frame.
        let (w, h) = part.sheet.map_or((w, h), |s| (w / s.columns, h / s.rows));
        let dx = (f64::from(w) / 2.0 - f64::from(part.pivot_x)) * scale;
        let dy = (f64::from(h) / 2.0 - f64::from(part.pivot_y)) * scale;
        let (s, c) = angle.sin_cos();
        let mut name = part.name.clone();
        let mut n = 1;
        while out.contains_key(&name) {
            n += 1;
            name = format!("{} {n}", part.name);
        }
        out.insert(name, (x + dx * c - dy * s, y + dx * s + dy * c));
    }
    out
}

/// Compares centres relative to one reference part, since the canvas move shifts everything.
fn assert_same_layout(
    got: &HashMap<String, (f64, f64)>,
    want: &HashMap<String, (f64, f64)>,
    reference: &str,
) {
    let mut names: Vec<_> = got.keys().collect();
    names.sort();
    let mut want_names: Vec<_> = want.keys().collect();
    want_names.sort();
    assert_eq!(names, want_names, "different set of shown pictures");
    let (gx, gy) = got[reference];
    let (wx, wy) = want[reference];
    for (name, (x, y)) in got {
        let (ex, ey) = want[name];
        let (dx, dy) = ((x - gx) - (ex - wx), (y - gy) - (ey - wy));
        assert!(
            dx.abs() < TOLERANCE_PX && dy.abs() < TOLERANCE_PX,
            "{name}: off by {dx:.3}, {dy:.3}"
        );
    }
}

fn remix_bytes() -> Vec<u8> {
    std::fs::read(fixtures().join("remix_basic.pngRemix")).expect("fixture should load")
}

fn rahi_pictures() -> HashMap<String, Vec<u8>> {
    let dir = fixtures().join("rahi_basic");
    std::fs::read_dir(&dir)
        .expect("fixture should load")
        .map(|e| e.expect("fixture should load").path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
        .map(|p| {
            (
                rahituber::picture_key(
                    p.file_name()
                        .expect("fixture should load")
                        .to_str()
                        .expect("fixture should load"),
                ),
                std::fs::read(&p).expect("fixture should load"),
            )
        })
        .collect()
}

fn rahi_xml() -> Vec<u8> {
    std::fs::read(fixtures().join("rahi_basic/layers.xml")).expect("fixture should load")
}

#[test]
fn remix_layout_matches_independent_maths() {
    let imported = remix::import(&remix_bytes(), "Test fox").expect("fixture should load");
    assert_same_layout(&centres(&imported.archive), &expected("remix"), "Body");
}

#[test]
fn remix_details() {
    let imported = remix::import(&remix_bytes(), "Test fox").expect("fixture should load");
    let archive = &imported.archive;
    assert_eq!(archive.manifest.name, "Test fox");
    let parts = parts(archive);
    let named = |n: &str| {
        parts
            .iter()
            .find(|p| p.name == n)
            .expect("fixture should load")
    };
    // The hidden part and its child are gone; the unused picture is not stored.
    assert!(
        parts
            .iter()
            .all(|p| p.name != "Hidden" && p.name != "UnderHidden")
    );
    assert_eq!(archive.images.len(), 5);
    assert_eq!(named("MouthOpen").mouth, Visibility::Open);
    assert_eq!(named("MouthClosed").mouth, Visibility::Closed);
    assert_eq!(named("EyeClosed").eyes, Visibility::Closed);
    assert!(named("EyeClosed").flip_x);
    assert_eq!(named("Head").z, 2, "z adds up down the tree");
    // The head clips its children: the mouths and the eye show only on the head.
    assert!(named("MouthOpen").clip && named("EyeClosed").clip);
    assert!(!named("Head").clip && !named("Body").clip);
    // Wobble: 2 radians per second is 2 / 2π cycles per second.
    let wobble = named("Whole").wobble.expect("fixture should load");
    assert_eq!(wobble.x_amp, 10.0);
    assert!((f64::from(wobble.x_freq) - 2.0 / std::f64::consts::TAU).abs() < 0.001);
    // Bouncy: 200² / (2 · 1000) = 20 px over 2 · 200 / 1000 = 0.4 s. Darken uses dim_color.
    let fx = &archive.manifest.effects;
    let bounce = fx.bounce_on_talk.expect("fixture should load");
    assert_eq!((bounce.height_px, bounce.duration_ms), (20.0, 400));
    assert_eq!(fx.dim_when_silent, Some(0.4));
    assert!(
        imported
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::ExtraStatesIgnored)
    );
}

#[test]
fn a_remix_appendage_becomes_a_part_that_bends() {
    let bytes = std::fs::read(fixtures().join("remix_tail.pngRemix")).expect("fixture");
    let imported = remix::import(&bytes, "Tail").expect("fixture should load");
    let parts = parts(&imported.archive);
    let tail = parts.iter().find(|p| p.name == "Tail").expect("tail");
    // The line starts at the sprite and runs along the picture's width, so the picture turns
    // round the middle of its left edge (moved by the sprite's offset).
    assert_eq!((tail.pivot_x, tail.pivot_y), (-2.0, 10.0));
    assert_eq!((tail.x, tail.y), (10.0, 5.0));
    assert_eq!(tail.rotation_deg, 30.0, "appendage_angle turns the line");
    // 4 joints of 30 lay the 100 wide picture over 120, and 24 wide over its 20.
    assert_eq!(tail.scale, 1.2);
    let bend = tail.bend.expect("bends");
    assert_eq!(
        (bend.segments, bend.stiffness, bend.damping),
        (4, 15.0, 0.5)
    );
    assert!((bend.curl_deg - 5.73).abs() < 0.01, "{bend:?}");
    assert_eq!(bend.wag.map(|w| w.period_ms), Some(3142));
    assert!(
        imported
            .warnings
            .iter()
            .all(|w| w.code != WarningCode::SpecialPartSimplified),
        "{:?}",
        imported.warnings
    );
    let body = parts.iter().find(|p| p.name == "Body").expect("body");
    assert!(body.bend.is_none());
}

#[test]
fn older_remix_files_keep_pictures_in_their_sprites() {
    let modern = remix::import(&remix_bytes(), "Test fox").expect("modern");
    for name in ["remix_old.pngRemix", "remix_older.pngRemix"] {
        let bytes = std::fs::read(fixtures().join(name)).expect("fixture should load");
        let imported = remix::import(&bytes, "Test fox").expect(name);
        assert_same_layout(&centres(&imported.archive), &expected("remix"), "Body");
        let names = |a: &fluxtuber_format::AvatarArchive| -> Vec<String> {
            parts(a).iter().map(|p| p.name.clone()).collect()
        };
        assert_eq!(names(&imported.archive), names(&modern.archive), "{name}");
        // The copied mouth repeats its picture in the file; it is stored once.
        assert_eq!(imported.archive.images.len(), 5, "{name}");
    }
}

#[test]
fn remix_corruption_never_panics() {
    let bytes = remix_bytes();
    // Every cut point must give an error, never a crash or a half avatar.
    for cut in (0..bytes.len()).step_by(3) {
        assert!(
            remix::import(&bytes[..cut], "x").is_err(),
            "cut at {cut} was accepted"
        );
    }
    // Flipping bytes inside the data either still imports or fails cleanly.
    for at in (8..bytes.len()).step_by(17) {
        let mut broken = bytes.clone();
        broken[at] ^= 0xA5;
        let _ = remix::import(&broken, "x");
    }
}

#[test]
fn remix_detection() {
    assert!(remix::looks_like_remix(&remix_bytes()));
    assert!(!remix::looks_like_remix(b"PK\x03\x04 a zip file"));
    assert!(!remix::looks_like_remix(&rahi_xml()));
}

#[test]
fn rahituber_layout_matches_independent_maths() {
    let imported =
        rahituber::import(&rahi_xml(), &rahi_pictures(), "Rahi").expect("fixture should load");
    assert_same_layout(&centres(&imported.archive), &expected("rahituber"), "Head");
}

#[test]
fn rahituber_details() {
    let imported =
        rahituber::import(&rahi_xml(), &rahi_pictures(), "Rahi").expect("fixture should load");
    let parts = parts(&imported.archive);
    let named = |n: &str| {
        parts
            .iter()
            .find(|p| p.name == n)
            .expect("fixture should load")
    };
    assert_eq!(named("Head").mouth, Visibility::Closed);
    assert_eq!(named("Head").eyes, Visibility::Open);
    assert_eq!(named("Head (talk)").mouth, Visibility::Open);
    assert_eq!(
        named("Head (talk)").eyes,
        Visibility::Any,
        "no talk-blink picture"
    );
    assert_eq!(named("Head (blink)").eyes, Visibility::Closed);
    let scream = named("Head (scream)");
    assert_eq!(
        (scream.mouth, scream.scream),
        (Visibility::Open, Visibility::Open)
    );
    assert_eq!(
        named("Head (talk)").scream,
        Visibility::Any,
        "hidden by the scream part"
    );
    assert!(
        imported.archive.manifest.effects.scream.is_some(),
        "a scream picture turns screaming on"
    );
    assert!(named("Hat").z > named("Head").z, "first layer is on top");
    let fx = &imported.archive.manifest.effects;
    let bounce = fx.bounce_on_talk.expect("fixture should load");
    assert_eq!((bounce.height_px, bounce.duration_ms), (30.0, 250));
    assert_eq!(
        bounce.kind,
        fluxtuber_format::BounceKind::Loudness,
        "bounce type 1 follows loudness"
    );
    let blink = fx.blink.expect("fixture should load");
    assert_eq!((blink.interval_ms, blink.duration_ms), (3000, 100));
    let codes: Vec<_> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(codes.contains(&WarningCode::MotionLinksIgnored));
    assert!(codes.contains(&WarningCode::ExtraMouthShapesIgnored));
}

#[test]
fn rahituber_states_become_toggles_and_expressions() {
    let xml = br#"<Config>
  <layers>
    <layer id="hat" name="Hat" visible="0"><IdleSprite path="Hat.PNG"/></layer>
    <layer id="head" name="Head"><IdleSprite path="head_idle.png"/></layer>
    <layer id="arm" name="Arm"><TagList><Tag visible="1">limbs</Tag></TagList><IdleSprite path="arm.png"/></layer>
    <layer id="ghost" name="Ghost" visible="0"><IdleSprite path="missing.png"/></layer>
  </layers>
  <hotkeys>
    <hotkey name="Hat"><state id="hat" state="1"/></hotkey>
    <hotkey name="No arms"><tagState tagId="limbs" state="0"/><state id="hat" state="2"/></hotkey>
  </hotkeys>
</Config>"#;
    let imported = rahituber::import(xml, &rahi_pictures(), "Rahi").expect("states should load");
    let manifest = &imported.archive.manifest;
    let id = |n: &str| {
        parts(&imported.archive)
            .iter()
            .find(|p| p.name == n)
            .map(|p| p.id.clone())
            .expect("part should be there")
    };
    assert_eq!(
        manifest.toggles.len(),
        1,
        "showing a hidden layer is a toggle"
    );
    assert_eq!(manifest.toggles[0].name, "hat");
    assert_eq!(manifest.toggles[0].parts, [id("Hat")]);
    assert_eq!(manifest.expressions.len(), 1);
    assert_eq!(manifest.expressions[0].name, "no-arms");
    assert_eq!(manifest.expressions[0].label.as_deref(), Some("No arms"));
    assert_eq!(manifest.expressions[0].hide, [id("Arm")]);
    assert!(parts(&imported.archive).iter().all(|p| p.name != "Ghost"));
    let bytes = imported
        .archive
        .write()
        .expect("the result should be a valid avatar");
    fluxtuber_format::AvatarArchive::read(&bytes).expect("and read back");
}

#[test]
fn rahituber_sprite_sheets_play_and_count_one_frame() {
    let xml = br#"<Config><layers>
    <layer id="arm" name="Arm" pivotX="0.5" pivotY="0.5">
      <IdleSprite path="arm.png"><anim gridX="2" gridY="1" fps="5" fCount="2" loop="1"/></IdleSprite>
    </layer>
  </layers></Config>"#;
    let imported = rahituber::import(xml, &rahi_pictures(), "Rahi").expect("sheet should load");
    let arm = &parts(&imported.archive)[0];
    let sheet = arm.sheet.expect("a sheet");
    assert_eq!((sheet.columns, sheet.rows, sheet.fps), (2, 1, 5.0));
    assert_eq!(
        (arm.pivot_x, arm.pivot_y),
        (3.0, 15.0),
        "the middle of one 6 × 30 frame"
    );
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn rahituber_mouths_for_sounds_become_vowel_mouths() {
    let xml = br#"<Config><layers>
    <layer id="head" name="Head" talking="1" usePhonemes="1">
      <IdleSprite path="head_idle.png"/>
      <TalkSprite path="head_talk.png"/>
      <OpenSprite path="head_scream.png"/>
      <NarrowSprite path="head_blink.png"/>
      <PlosiveSprite path="head_talk.png"/>
    </layer>
    <layer id="arm" name="Arm" talking="1">
      <IdleSprite path="arm.png"/>
      <WideSprite path="arm.png"/>
    </layer>
  </layers></Config>"#;
    let imported = rahituber::import(xml, &rahi_pictures(), "Rahi").expect("mouths should load");
    let parts = parts(&imported.archive);
    let named = |n: &str| parts.iter().find(|p| p.name == n);
    let open = named("Head (a)").expect("the open mouth is the a mouth");
    assert_eq!(
        (open.mouth, open.vowel),
        (Visibility::Open, Some(fluxtuber_format::Vowel::A))
    );
    let narrow = named("Head (u)").expect("the narrow mouth is the u mouth");
    assert_eq!(narrow.vowel, Some(fluxtuber_format::Vowel::U));
    assert_eq!(
        named("Head (talk)").map(|p| p.vowel),
        Some(None),
        "the plain talking mouth stays"
    );
    assert!(
        named("Arm (e)").is_none(),
        "without usePhonemes RahiTuber does not use them either"
    );
    let codes: Vec<_> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(
        codes.contains(&WarningCode::ExtraMouthShapesIgnored),
        "the plosive mouth and the arm's wide mouth are reported"
    );
    let bytes = imported.archive.write().expect("a valid avatar");
    fluxtuber_format::AvatarArchive::read(&bytes).expect("and read back");
}

#[test]
fn rahituber_errors() {
    let mut pictures = rahi_pictures();
    pictures.remove("arm.png");
    let err = rahituber::import(&rahi_xml(), &pictures, "Rahi").expect_err("should fail");
    assert!(matches!(err, ImportError::MissingPicture(ref name) if name == "arm.png"));
    let err =
        rahituber::import(b"<Config><layers>", &rahi_pictures(), "x").expect_err("should fail");
    assert_eq!(err.code(), "bad_rahituber");
    let err = rahituber::import(b"<Other/>", &rahi_pictures(), "x").expect_err("should fail");
    assert_eq!(err.code(), "bad_rahituber");
    let empty = br#"<Config><layers></layers></Config>"#;
    let err = rahituber::import(empty, &rahi_pictures(), "x").expect_err("should fail");
    assert_eq!(err.code(), "nothing_to_show");
}

#[test]
fn imported_avatars_round_trip() {
    for archive in [
        remix::import(&remix_bytes(), "a")
            .expect("fixture should load")
            .archive,
        rahituber::import(&rahi_xml(), &rahi_pictures(), "b")
            .expect("fixture should load")
            .archive,
    ] {
        let bytes = archive.write().expect("fixture should load");
        assert_eq!(
            AvatarArchive::read(&bytes).expect("fixture should load"),
            archive
        );
    }
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in files {
        zip.start_file(*name, opts).expect("start entry");
        zip.write_all(data).expect("write entry");
    }
    zip.finish().expect("finish zip").into_inner()
}

#[test]
fn import_any_finds_the_format() {
    use fluxtuber_import::{Source, import_any};
    let (source, _) = import_any(&remix_bytes(), "x").expect("remix");
    assert_eq!(source, Source::Remix);

    let xml = rahi_xml();
    let pictures = rahi_pictures();
    let mut files: Vec<(String, Vec<u8>)> = pictures
        .into_iter()
        .map(|(k, v)| (format!("some/dir/{k}"), v))
        .collect();
    files.push(("My Layers.xml".into(), xml.clone()));
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let (source, imported) = import_any(&zip_of(&refs), "").expect("rahituber bundle");
    assert_eq!(source, Source::Rahituber);
    assert_eq!(
        imported.archive.manifest.name, "My Layers",
        "named after the file when no name is given"
    );

    let own = imported.archive.write().expect("write");
    let (source, again) = import_any(&own, "ignored").expect("own format");
    assert_eq!(source, Source::Fluxtuber);
    assert_eq!(again.archive, imported.archive);

    let two = zip_of(&[("a.xml", &xml), ("b.xml", &xml)]);
    assert_eq!(
        import_any(&two, "x").expect_err("two avatars").code(),
        "several_avatars"
    );
    let alone = import_any(&xml, "x").expect_err("pictures missing");
    assert_eq!(alone.code(), "missing_picture");
    assert_eq!(
        import_any(b"hello", "x").expect_err("junk").code(),
        "not_recognised"
    );
    let junk_zip = zip_of(&[("notes.txt", b"hi")]);
    assert_eq!(
        import_any(&junk_zip, "x").expect_err("junk zip").code(),
        "not_recognised"
    );
}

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
    assert!(codes.contains(&WarningCode::MotionLinksIgnored));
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
    // speed without trailing, which is reported.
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
    assert_eq!(named("hat").drag, None);
    // The flower is clipped to the hat it hangs from; a top-level sprite would have nothing.
    assert!(named("flower").clip && !named("hat").clip);
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(
        codes.contains(&WarningCode::MotionLinksIgnored),
        "the hat's turning"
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
