//! Importer tests against fixtures from the independent Python writer in `tools/import/`.
//!
//! `import_expected.json` holds where each picture's centre lands, worked out in Python with
//! Remix's and RahiTuber's own placement rules. The tests work out the same centres from the
//! imported `.fluxtuber` rig with FluxTuber's rules and compare, so both sides must agree.

use std::collections::HashMap;

use fluxtuber_format::{AvatarArchive, Visibility};
use fluxtuber_import::{ImportError, WarningCode, rahituber, remix};

mod common;
use common::{assert_same_layout, centres, expected, fixtures, parts};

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
    // The body's second state puts it back at the origin, unturned: state-2 moves it there.
    // Its other size and draw order in that state do not come along, which is reported.
    let state = archive
        .manifest
        .expressions
        .iter()
        .find(|e| e.name == "state-2")
        .expect("the second state");
    let nudge = state.moves.get(&named("Body").id).expect("the body moves");
    assert_eq!((nudge.dx, nudge.dy), (-8.0, -30.0), "position plus offset");
    assert!((f64::from(nudge.turn_deg) + 0.3_f64.to_degrees()).abs() < 0.01);
    assert_eq!(state.moves.len(), 1, "only the body moves");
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
    let bend = tail.bend.clone().expect("bends");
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
    assert_eq!(
        bend.end_at.as_deref(),
        Some(body.id.as_str()),
        "tied to the body"
    );
}

#[test]
fn a_remix_lip_sync_mouth_becomes_a_mouth_for_each_vowel() {
    let bytes = std::fs::read(fixtures().join("remix_lips.pngRemix")).expect("fixture");
    let imported = remix::import(&bytes, "Lips").expect("fixture should load");
    let parts = parts(&imported.archive);
    let mouths: Vec<&fluxtuber_format::Part> = parts
        .iter()
        .filter(|p| p.name.starts_with("Mouth"))
        .collect();
    assert_eq!(mouths.len(), 6, "closed and five vowels");
    let frame = |p: &fluxtuber_format::Part| p.sheet.map(|s| (s.columns, s.rows, s.frame));
    let closed = mouths.iter().find(|p| p.vowel.is_none()).expect("closed");
    assert_eq!(closed.mouth, Visibility::Closed);
    assert_eq!(
        frame(closed),
        Some((14, 1, 13)),
        "the silent frame, cut in 14"
    );
    use fluxtuber_format::Vowel;
    for (vowel, at) in [
        (Vowel::A, 10),
        (Vowel::I, 5),
        (Vowel::U, 9),
        (Vowel::E, 3),
        (Vowel::O, 6),
    ] {
        let open = mouths
            .iter()
            .find(|p| p.vowel == Some(vowel))
            .expect("vowel mouth");
        assert_eq!(open.mouth, Visibility::Open);
        assert_eq!(frame(open), Some((14, 1, at)), "{vowel:?}");
        assert_eq!(
            (open.x, open.y, open.parent.as_deref()),
            (closed.x, closed.y, closed.parent.as_deref())
        );
        // One frame is 10 × 10, so the pivot sits in its middle.
        assert_eq!((open.pivot_x, open.pivot_y), (5.0, 5.0));
    }
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    assert!(
        codes.contains(&WarningCode::ExtraMouthShapesIgnored),
        "the consonants are left"
    );
    assert!(!codes.contains(&WarningCode::AnimationIgnored), "{codes:?}");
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
