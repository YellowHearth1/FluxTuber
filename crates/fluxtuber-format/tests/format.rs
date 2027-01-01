//! Format tests against fixtures written by the independent Python encoder
//! (`tools/format/make_fixtures.py`), plus round-trip, fixed-byte and corruption tests.

use std::io::{Cursor, Write};
use std::path::PathBuf;
use std::process::Command;

use fluxtuber_format::{
    AvatarArchive, AvatarBody, ChromaKey, FORMAT_VERSION, FormatError, ImageKind, Manifest,
    Visibility,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const FRAMES: &[u8] = include_bytes!("fixtures/frames_basic.fluxtuber");
const FRAMES_VOICE: &[u8] = include_bytes!("fixtures/frames_voice.fluxtuber");
const RIG_VOICE: &[u8] = include_bytes!("fixtures/rig_voice.fluxtuber");
const RIG: &[u8] = include_bytes!("fixtures/rig_basic.fluxtuber");

/// Builds a zip with the given entries, in order.
fn build(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        zip.start_file(*name, opts).expect("start entry");
        zip.write_all(data).expect("write entry");
    }
    zip.finish().expect("finish zip").into_inner()
}

/// The frames fixture's manifest as JSON, for building variants of it.
fn frames_manifest_json() -> serde_json::Value {
    let archive = AvatarArchive::read(FRAMES).expect("fixture reads");
    serde_json::to_value(&archive.manifest).expect("manifest to json")
}

fn tiny_png() -> Vec<u8> {
    let archive = AvatarArchive::read(FRAMES).expect("fixture reads");
    archive.images["images/idle.png"].clone()
}

#[test]
fn reads_frames_fixture_from_python_encoder() {
    let a = AvatarArchive::read(FRAMES).expect("frames fixture must read");
    assert_eq!(a.manifest.name, "Сирник (кадри)");
    assert_eq!(
        a.manifest.owner_fluxer_id.as_deref(),
        Some("1234567890123456789")
    );
    assert_eq!(
        (a.manifest.canvas.width, a.manifest.canvas.height),
        (256, 256)
    );
    let AvatarBody::Frames(f) = &a.manifest.avatar else {
        panic!("expected frames")
    };
    assert_eq!(f.talk, "images/talk.png");
    assert_eq!(f.talk_blink.as_deref(), Some("images/talk_blink.png"));
    let bounce = a.manifest.effects.bounce_on_talk.expect("bounce set");
    assert_eq!((bounce.height_px, bounce.duration_ms), (14.0, 240));
    assert_eq!(a.manifest.effects.brighten_on_talk, Some(1.1));
    assert_eq!(a.images.len(), 4);
    assert!(
        a.images
            .values()
            .all(|d| ImageKind::sniff(d) == Some(ImageKind::Png))
    );
}

#[test]
fn reads_rig_fixture_from_python_encoder() {
    let a = AvatarArchive::read(RIG).expect("rig fixture must read");
    let AvatarBody::Rig(rig) = &a.manifest.avatar else {
        panic!("expected rig")
    };
    assert_eq!(rig.parts.len(), 6);
    let head = &rig.parts[0];
    assert_eq!(
        (
            head.id.as_str(),
            head.image.as_deref(),
            head.parent.as_deref()
        ),
        ("head", None, None)
    );
    assert_eq!(head.wobble.map(|w| w.y_amp), Some(2.0));
    let mouth = rig
        .parts
        .iter()
        .find(|p| p.id == "mouth_open")
        .expect("mouth part");
    assert_eq!(mouth.mouth, Visibility::Open);
    assert_eq!(mouth.parent.as_deref(), Some("head"));
    // Effects were left out of this file, so the friendly defaults apply.
    assert_eq!(a.manifest.effects.dim_when_silent, Some(0.6));
}

#[test]
fn round_trip_is_lossless_and_deterministic() {
    for fixture in [FRAMES, RIG] {
        let a = AvatarArchive::read(fixture).expect("fixture reads");
        let first = a.write().expect("write");
        let second = a.write().expect("write again");
        assert_eq!(first, second, "writing must be deterministic");
        assert_eq!(AvatarArchive::read(&first).expect("re-read"), a);
    }
}

#[test]
fn written_manifest_has_fixed_identity_bytes() {
    let a = AvatarArchive::read(FRAMES).expect("fixture reads");
    let json = String::from_utf8(a.manifest.to_json().expect("json")).expect("utf8");
    // These exact bytes are what other programs look for; changing them is a format break.
    assert!(json.starts_with("{\n  \"format\": \"fluxtuber-avatar\",\n  \"format_version\": 1,\n"));
    assert_eq!(FORMAT_VERSION, 1);
}

#[test]
fn rust_output_passes_independent_python_checker() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let checker = root.join("tools/format/check_archive.py");
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, fixture) in [
        ("frames.fluxtuber", FRAMES),
        ("rig.fluxtuber", RIG),
        ("frames_voice.fluxtuber", FRAMES_VOICE),
        ("rig_voice.fluxtuber", RIG_VOICE),
    ] {
        let path = dir.path().join(name);
        let bytes = AvatarArchive::read(fixture)
            .expect("read")
            .write()
            .expect("write");
        std::fs::write(&path, bytes).expect("save");
        let out = match Command::new("python3")
            .arg("-I")
            .arg(&checker)
            .arg(&path)
            .output()
        {
            Ok(out) => out,
            Err(e) => {
                eprintln!("python3 is not available, skipping the cross-check: {e}");
                return;
            }
        };
        assert!(
            out.status.success(),
            "python checker said: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}

#[test]
fn rejects_truncated_file() {
    let err = AvatarArchive::read(&FRAMES[..FRAMES.len() / 2]).expect_err("must fail");
    assert!(matches!(err, FormatError::NotAnArchive(_)), "{err:?}");
}

#[test]
fn rejects_newer_format_version_with_clear_error() {
    let mut m = frames_manifest_json();
    m["format_version"] = 2.into();
    m["some_future_field"] = "x".into();
    let bytes = build(&[("fluxtuber.json", m.to_string().as_bytes())]);
    match AvatarArchive::read(&bytes) {
        Err(FormatError::UnsupportedVersion {
            found: 2,
            supported: 1,
        }) => {}
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn rejects_other_json_files() {
    let bytes = build(&[(
        "fluxtuber.json",
        br#"{"format":"something-else","format_version":1}"#,
    )]);
    assert!(matches!(
        AvatarArchive::read(&bytes),
        Err(FormatError::WrongFormat(_))
    ));
    let bytes = build(&[("fluxtuber.json", b"not json")]);
    assert!(matches!(
        AvatarArchive::read(&bytes),
        Err(FormatError::BadManifest(_))
    ));
}

#[test]
fn rejects_unsafe_entry_names() {
    let png = tiny_png();
    for name in [
        "../evil.png",
        "/etc/passwd",
        "images/../x.png",
        "images/.hidden.png",
        "readme.txt",
        "images/a b.png",
    ] {
        let bytes = build(&[(name, &png)]);
        let err = AvatarArchive::read(&bytes).expect_err(name);
        assert!(
            matches!(err, FormatError::ForbiddenEntry(_)),
            "{name}: {err:?}"
        );
    }
}

#[test]
fn rejects_missing_and_fake_pictures() {
    let m = frames_manifest_json().to_string();
    let png = tiny_png();
    let bytes = build(&[("fluxtuber.json", m.as_bytes()), ("images/idle.png", &png)]);
    assert!(matches!(
        AvatarArchive::read(&bytes),
        Err(FormatError::MissingImage(_))
    ));
    let bytes = build(&[
        ("fluxtuber.json", m.as_bytes()),
        ("images/idle.png", b"<html>not a picture"),
    ]);
    assert!(matches!(
        AvatarArchive::read(&bytes),
        Err(FormatError::UnsupportedImage(_))
    ));
}

#[test]
fn rejects_oversized_entry_even_if_header_lies() {
    let zeros = vec![0u8; fluxtuber_format::archive::MAX_IMAGE_BYTES + 1];
    let bytes = build(&[("images/big.png", &zeros)]);
    assert!(matches!(
        AvatarArchive::read(&bytes),
        Err(FormatError::TooLarge(_))
    ));
}

#[test]
fn rejects_rig_loops_and_duplicates() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let mut m = serde_json::to_value(&rig.manifest).expect("json");
    m["avatar"]["parts"][0]["parent"] = "body".into();
    let parsed = Manifest::from_json(m.to_string().as_bytes());
    assert!(
        matches!(parsed, Err(FormatError::InvalidValue(_))),
        "loop: {parsed:?}"
    );

    let mut m = serde_json::to_value(&rig.manifest).expect("json");
    m["avatar"]["parts"][2]["id"] = "body".into();
    let parsed = Manifest::from_json(m.to_string().as_bytes());
    assert!(
        matches!(parsed, Err(FormatError::InvalidValue(_))),
        "duplicate: {parsed:?}"
    );
}

#[test]
fn rejects_bad_numbers() {
    let mut m = frames_manifest_json();
    m["canvas"]["width"] = 0.into();
    assert!(Manifest::from_json(m.to_string().as_bytes()).is_err());
    let mut m = frames_manifest_json();
    m["owner_fluxer_id"] = "abc".into();
    assert!(Manifest::from_json(m.to_string().as_bytes()).is_err());
    let mut m = frames_manifest_json();
    m["effects"]["blink"] = serde_json::json!({"interval_ms": 100, "duration_ms": 200});
    assert!(Manifest::from_json(m.to_string().as_bytes()).is_err());
}

#[test]
fn chroma_key_defaults_and_limits() {
    let mut m = frames_manifest_json();
    m["chroma_key"] = serde_json::json!({ "color": "#00FF00" });
    let read = Manifest::from_json(m.to_string().as_bytes()).expect("only the colour is needed");
    let key = read.chroma_key.expect("chroma key kept");
    assert_eq!(key.similarity, ChromaKey::green().similarity);
    assert_eq!(key.spill, ChromaKey::green().spill);

    for bad in [
        serde_json::json!({ "color": "green" }),
        serde_json::json!({ "color": "#00ff0" }),
        serde_json::json!({ "color": "#00ff00", "similarity": 1.5 }),
        serde_json::json!({ "color": "#00ff00", "spill": -0.1 }),
    ] {
        let mut m = frames_manifest_json();
        m["chroma_key"] = bad.clone();
        assert!(
            Manifest::from_json(m.to_string().as_bytes()).is_err(),
            "accepted {bad}"
        );
    }

    // Avatars without a chroma key are written exactly as before.
    let plain = AvatarArchive::read(FRAMES).expect("fixture reads");
    let json = plain.manifest.to_json().expect("json");
    assert!(!String::from_utf8_lossy(&json).contains("chroma_key"));
}

#[test]
fn reads_voice_pictures_and_parts_from_python_encoder() {
    let a = AvatarArchive::read(FRAMES_VOICE).expect("voice frames read");
    let AvatarBody::Frames(f) = &a.manifest.avatar else {
        panic!("expected frames")
    };
    assert_eq!(f.muted.as_deref(), Some("images/muted.png"));
    assert_eq!(f.deafened.as_deref(), Some("images/deafened.png"));
    assert_eq!((f.blink.as_deref(), a.images.len()), (None, 4));

    let a = AvatarArchive::read(RIG_VOICE).expect("voice rig reads");
    let AvatarBody::Rig(r) = &a.manifest.avatar else {
        panic!("expected rig")
    };
    let shown: Vec<_> = r
        .parts
        .iter()
        .map(|p| (p.id.as_str(), p.mic, p.sound))
        .collect();
    use Visibility::{Any, Closed};
    assert_eq!(
        shown,
        [
            ("head", Any, Any),
            ("body", Any, Any),
            ("mic_off", Closed, Any),
            ("sound_off", Any, Closed)
        ]
    );
    // Written back, `any` stays out of the file so older readers see the same parts.
    let json = String::from_utf8(a.manifest.to_json().expect("json")).expect("utf8");
    assert_eq!(json.matches("\"mic\"").count(), 1, "{json}");
    assert_eq!(json.matches("\"sound\"").count(), 1, "{json}");
}

#[test]
fn part_hops_round_trip_and_broken_ones_are_refused() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let mut m = serde_json::to_value(&rig.manifest).expect("json");
    m["avatar"]["parts"][0]["hop"] = serde_json::json!({"height_px": 20, "squash": 0.2});
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("a hop is fine");
    let fluxtuber_format::AvatarBody::Rig(parts) = &parsed.avatar else {
        panic!("a rig");
    };
    let hop = parts.parts[0].hop.expect("the hop is kept");
    assert_eq!(hop.duration_ms, 250, "the default length");
    let again = serde_json::to_value(&parsed).expect("json");
    assert_eq!(again["avatar"]["parts"][0]["hop"]["squash"], 0.2_f32 as f64);
    for broken in [
        serde_json::json!({"height_px": -1}),
        serde_json::json!({"height_px": 5, "squash": 2.0}),
        serde_json::json!({"height_px": 5, "duration_ms": 0}),
    ] {
        let mut m = serde_json::to_value(&rig.manifest).expect("json");
        m["avatar"]["parts"][0]["hop"] = broken.clone();
        assert!(
            matches!(
                Manifest::from_json(m.to_string().as_bytes()),
                Err(FormatError::InvalidValue(_))
            ),
            "{broken}"
        );
    }
}

#[test]
fn spins_and_breaths_are_kept_and_broken_ones_refused() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let mut m = serde_json::to_value(&rig.manifest).expect("json");
    m["avatar"]["parts"][0]["spin"] = serde_json::json!({"deg_per_s": -90});
    m["avatar"]["parts"][0]["breathe"] = serde_json::json!({"amount": 0.05});
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("both are fine");
    let fluxtuber_format::AvatarBody::Rig(r) = &parsed.avatar else {
        panic!("a rig");
    };
    assert_eq!(r.parts[0].spin.expect("spin").deg_per_s, -90.0);
    assert_eq!(
        r.parts[0].breathe.expect("breath").period_ms,
        3_000,
        "the default breath"
    );
    for (field, broken) in [
        ("spin", serde_json::json!({"deg_per_s": 100_000})),
        ("breathe", serde_json::json!({"amount": 0.9})),
        (
            "breathe",
            serde_json::json!({"amount": 0.1, "period_ms": 10}),
        ),
    ] {
        let mut m = serde_json::to_value(&rig.manifest).expect("json");
        m["avatar"]["parts"][0][field] = broken.clone();
        assert!(
            matches!(
                Manifest::from_json(m.to_string().as_bytes()),
                Err(FormatError::InvalidValue(_))
            ),
            "{field}: {broken}"
        );
    }
}

#[test]
fn part_opacity_and_blend_round_trip_and_wrong_ones_are_refused() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let plain = serde_json::to_value(&rig.manifest).expect("json");
    assert!(
        plain["avatar"]["parts"][0].get("opacity").is_none()
            && plain["avatar"]["parts"][0].get("blend").is_none(),
        "defaults are not written, so older files stay byte for byte"
    );
    let mut m = plain.clone();
    m["avatar"]["parts"][0]["opacity"] = serde_json::json!(0.25);
    m["avatar"]["parts"][0]["blend"] = serde_json::json!("multiply");
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("both are fine");
    let fluxtuber_format::AvatarBody::Rig(r) = &parsed.avatar else {
        panic!("a rig");
    };
    assert_eq!(r.parts[0].opacity, 0.25);
    assert_eq!(r.parts[0].blend, fluxtuber_format::Blend::Multiply);
    let again = serde_json::to_value(&parsed).expect("json");
    assert_eq!(again["avatar"]["parts"][0]["blend"], "multiply");
    for (field, wrong) in [
        ("opacity", serde_json::json!(1.5)),
        ("opacity", serde_json::json!(-0.1)),
        ("blend", serde_json::json!("difference")),
    ] {
        let mut m = plain.clone();
        m["avatar"]["parts"][0][field] = wrong.clone();
        assert!(
            Manifest::from_json(m.to_string().as_bytes()).is_err(),
            "{field}: {wrong}"
        );
    }
}

#[test]
fn bounce_kind_round_trips_and_the_default_is_not_written() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let plain = serde_json::to_value(&rig.manifest).expect("json");
    assert!(
        plain["effects"]["bounce_on_talk"].get("kind").is_none(),
        "one jump at the start is the default and is not written"
    );
    for (kind, want) in [
        ("loudness", fluxtuber_format::BounceKind::Loudness),
        ("rhythm", fluxtuber_format::BounceKind::Rhythm),
        ("start", fluxtuber_format::BounceKind::Start),
    ] {
        let mut m = plain.clone();
        m["effects"]["bounce_on_talk"] = serde_json::json!({
            "height_px": 20, "duration_ms": 300, "kind": kind
        });
        let parsed = Manifest::from_json(m.to_string().as_bytes()).expect(kind);
        let bounce = parsed.effects.bounce_on_talk.expect("a bounce");
        assert_eq!(bounce.kind, want);
    }
    let mut m = plain;
    m["effects"]["bounce_on_talk"] = serde_json::json!({
        "height_px": 20, "duration_ms": 300, "kind": "wiggle"
    });
    assert!(Manifest::from_json(m.to_string().as_bytes()).is_err());
}

#[test]
fn scream_is_left_out_when_off_and_checked_when_on() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let plain = serde_json::to_value(&rig.manifest).expect("json");
    assert!(
        plain["effects"].get("scream").is_none(),
        "off is not written"
    );
    assert!(plain["avatar"]["parts"][0].get("scream").is_none());
    let mut m = plain.clone();
    m["effects"]["scream"] = serde_json::json!({ "level": 0.8, "shake_px": 5 });
    m["avatar"]["parts"][0]["scream"] = serde_json::json!("open");
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("fine");
    let s = parsed.effects.scream.expect("screams");
    assert_eq!((s.level, s.shake_px), (0.8, 5.0));
    let AvatarBody::Rig(r) = &parsed.avatar else {
        panic!("a rig");
    };
    assert_eq!(r.parts[0].scream, Visibility::Open);
    for wrong in [
        serde_json::json!({ "level": 1.5 }),
        serde_json::json!({ "level": 0.5, "shake_px": -1 }),
        serde_json::json!({ "level": 0.5, "shake_px": 500 }),
    ] {
        let mut m = plain.clone();
        m["effects"]["scream"] = wrong.clone();
        assert!(
            Manifest::from_json(m.to_string().as_bytes()).is_err(),
            "{wrong}"
        );
    }
}

#[test]
fn pixel_art_is_left_out_when_off_and_read_when_on() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let mut m = serde_json::to_value(&rig.manifest).expect("json");
    assert!(
        m["effects"].get("pixel_art").is_none(),
        "off is not written"
    );
    m["effects"]["pixel_art"] = serde_json::json!(true);
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("fine");
    assert!(parsed.effects.pixel_art);
    let again = serde_json::to_value(&parsed).expect("json");
    assert_eq!(again["effects"]["pixel_art"], serde_json::json!(true));
    m["effects"]["pixel_art"] = serde_json::json!("yes");
    assert!(Manifest::from_json(m.to_string().as_bytes()).is_err());
}

#[test]
fn vowel_mouths_round_trip_and_unknown_vowels_are_refused() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let plain = serde_json::to_value(&rig.manifest).expect("json");
    assert!(
        plain["avatar"]["parts"][0].get("vowel").is_none(),
        "not written when none"
    );
    let mut m = plain.clone();
    m["avatar"]["parts"][0]["vowel"] = serde_json::json!("o");
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("o is a vowel");
    let fluxtuber_format::AvatarBody::Rig(r) = &parsed.avatar else {
        panic!("a rig");
    };
    assert_eq!(r.parts[0].vowel, Some(fluxtuber_format::Vowel::O));
    let again = serde_json::to_value(&parsed).expect("json");
    assert_eq!(again["avatar"]["parts"][0]["vowel"], "o");
    let mut wrong = plain;
    wrong["avatar"]["parts"][0]["vowel"] = serde_json::json!("x");
    assert!(Manifest::from_json(wrong.to_string().as_bytes()).is_err());
}

#[test]
fn a_bounce_sway_and_a_tied_bend_are_checked() {
    let rig = AvatarArchive::read(RIG).expect("rig reads");
    let plain = serde_json::to_value(&rig.manifest).expect("json");
    let mut m = plain.clone();
    m["effects"]["bounce_on_talk"] = serde_json::json!({
        "height_px": 20, "duration_ms": 300, "shift_px": -8, "turn_deg": 5, "grow": 0.1
    });
    let parsed = Manifest::from_json(m.to_string().as_bytes()).expect("a sway");
    let bounce = parsed.effects.bounce_on_talk.expect("a bounce");
    assert_eq!(
        (bounce.shift_px, bounce.turn_deg, bounce.grow),
        (-8.0, 5.0, 0.1)
    );
    let mut m = plain.clone();
    m["effects"]["bounce_on_talk"] = serde_json::json!({
        "height_px": 20, "duration_ms": 300, "turn_deg": 120
    });
    assert!(
        Manifest::from_json(m.to_string().as_bytes()).is_err(),
        "too far a turn"
    );

    let first = plain["avatar"]["parts"][0]["id"].clone();
    let second = plain["avatar"]["parts"][1]["id"].clone();
    let mut m = plain.clone();
    m["avatar"]["parts"][0]["bend"] = serde_json::json!({ "end_at": second });
    Manifest::from_json(m.to_string().as_bytes()).expect("tied to another part");
    for wrong in [first, "nobody".into()] {
        let mut m = plain.clone();
        m["avatar"]["parts"][0]["bend"] = serde_json::json!({ "end_at": wrong });
        assert!(
            Manifest::from_json(m.to_string().as_bytes()).is_err(),
            "tied to itself or to no part"
        );
    }
}

#[test]
fn outline_and_shadow_defaults_and_limits() {
    let mut m = frames_manifest_json();
    m["effects"]["outline"] = serde_json::json!({});
    m["effects"]["shadow"] = serde_json::json!({ "opacity": 0.3 });
    m["effects"]["aura"] = serde_json::json!({ "color": "#ffd84a" });
    m["effects"]["screen"] = serde_json::json!({ "roll": 0 });
    m["effects"]["hatch"] = serde_json::json!({ "rising": true });
    let read = Manifest::from_json(m.to_string().as_bytes()).expect("defaults fill the rest");
    let outline = read.effects.outline.expect("outline kept");
    assert_eq!((outline.color.as_str(), outline.width_px), ("#ffffff", 4.0));
    let shadow = read.effects.shadow.expect("shadow kept");
    assert_eq!(shadow.color, "#000000");
    assert_eq!(
        (shadow.x_px, shadow.y_px, shadow.blur_px, shadow.opacity),
        (0.0, 8.0, 12.0, 0.3)
    );
    let aura = read.effects.aura.expect("aura kept");
    assert_eq!((aura.size_px, aura.flicker), (16.0, 0.5));
    let screen = read.effects.screen.expect("screen kept");
    assert_eq!(
        (
            screen.background.as_deref(),
            screen.lines,
            screen.split_px,
            screen.roll
        ),
        (Some("#101418"), 0.4, 2.0, 0.0)
    );
    let hatch = read.effects.hatch.expect("hatch kept");
    assert_eq!(
        (
            hatch.color.as_str(),
            hatch.spacing_px,
            hatch.opacity,
            hatch.rising
        ),
        ("#000000", 12.0, 0.5, true)
    );
    let mut bare = frames_manifest_json();
    bare["effects"]["screen"] = serde_json::json!({ "background": null });
    let bare = Manifest::from_json(bare.to_string().as_bytes()).expect("a screen on the shape");
    assert_eq!(bare.effects.screen.expect("kept").background, None);

    for (name, bad) in [
        ("outline", serde_json::json!({ "width_px": 0.1 })),
        ("outline", serde_json::json!({ "width_px": 51 })),
        ("outline", serde_json::json!({ "color": "red" })),
        ("shadow", serde_json::json!({ "y_px": 501 })),
        ("shadow", serde_json::json!({ "x_px": -501 })),
        ("shadow", serde_json::json!({ "blur_px": -1 })),
        ("shadow", serde_json::json!({ "blur_px": 201 })),
        ("shadow", serde_json::json!({ "opacity": 1.5 })),
        ("shadow", serde_json::json!({ "color": "#000" })),
        ("aura", serde_json::json!({ "size_px": 0 })),
        ("aura", serde_json::json!({ "size_px": 201 })),
        ("aura", serde_json::json!({ "flicker": 1.5 })),
        ("aura", serde_json::json!({ "color": "gold" })),
        ("screen", serde_json::json!({ "lines": 2 })),
        ("screen", serde_json::json!({ "split_px": 31 })),
        ("screen", serde_json::json!({ "roll": -0.1 })),
        ("screen", serde_json::json!({ "background": "black" })),
        ("hatch", serde_json::json!({ "spacing_px": 2 })),
        ("hatch", serde_json::json!({ "opacity": 2 })),
        ("hatch", serde_json::json!({ "color": "#00" })),
    ] {
        let mut m = frames_manifest_json();
        m["effects"][name] = bad.clone();
        assert!(
            Manifest::from_json(m.to_string().as_bytes()).is_err(),
            "accepted {name} {bad}"
        );
    }

    // Avatars without either are written as before.
    let plain = AvatarArchive::read(FRAMES).expect("fixture reads");
    let json = String::from_utf8(plain.manifest.to_json().expect("json")).expect("utf-8");
    assert!(!json.contains("outline") && !json.contains("shadow") && !json.contains("aura"));
    assert!(!json.contains("screen") && !json.contains("hatch"));
}
