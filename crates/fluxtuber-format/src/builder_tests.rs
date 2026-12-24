use super::*;
use crate::manifest::Visibility;

/// A PNG header claiming `size`×`size`; enough for sniffing and size reading.
fn png(size: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&size.to_be_bytes());
    b.extend_from_slice(&size.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0]);
    b
}

fn picture(name: &str, size: u32) -> Picture {
    Picture {
        file_name: name.into(),
        bytes: png(size),
    }
}

fn frames(frames: [Option<Picture>; FRAME_SLOTS]) -> Draft {
    Draft {
        name: "  Котик  ".into(),
        frames,
        ..Draft::default()
    }
}

fn layered(layers: Vec<Layer>) -> Draft {
    Draft {
        name: "Котик".into(),
        layered: true,
        layers,
        ..Draft::default()
    }
}

fn two_frames() -> [Option<Picture>; FRAME_SLOTS] {
    let mut slots: [Option<Picture>; FRAME_SLOTS] = Default::default();
    slots[FrameSlot::Idle.index()] = Some(picture("idle.png", 1080));
    slots[FrameSlot::Talk.index()] = Some(picture("talk.png", 1080));
    slots
}

#[test]
fn two_frames_make_a_file_the_reader_accepts() {
    let built = build(&frames(two_frames())).expect("built");
    assert!(built.warnings.is_empty());
    let m = &built.archive.manifest;
    assert_eq!(m.name, "Котик");
    assert_eq!(m.author, None);
    assert!(m.effects.blink.is_none(), "no closed-eye picture, no blink");
    let bytes = built.archive.write().expect("written");
    let back = AvatarArchive::read(&bytes).expect("read back");
    assert_eq!(back.manifest, built.archive.manifest);
    assert_eq!(
        back.images.keys().collect::<Vec<_>>(),
        ["images/idle.png", "images/talk.png"]
    );
}

#[test]
fn missing_talk_frame_is_named() {
    let mut slots = two_frames();
    slots[FrameSlot::Talk.index()] = None;
    assert_eq!(
        build(&frames(slots)),
        Err(Problem::MissingFrame(FrameSlot::Talk))
    );
}

#[test]
fn name_and_canvas_are_checked() {
    let mut d = frames(two_frames());
    d.name = "   ".into();
    assert_eq!(build(&d), Err(Problem::Name));
    d.name = "x".into();
    d.canvas = 1000;
    assert_eq!(build(&d), Err(Problem::Canvas));
}

#[test]
fn a_text_file_is_not_a_picture() {
    let mut slots = two_frames();
    slots[0] = Some(Picture {
        file_name: "notes.txt".into(),
        bytes: b"hello".to_vec(),
    });
    assert_eq!(
        build(&frames(slots)),
        Err(Problem::NotPicture("notes.txt".into()))
    );
}

#[test]
fn wrong_size_and_lonely_talk_blink_are_warnings() {
    let mut slots = two_frames();
    slots[0] = Some(picture("idle.png", 512));
    slots[FrameSlot::TalkBlink.index()] = Some(picture("tb.png", 1080));
    let built = build(&frames(slots)).expect("built");
    assert_eq!(
        built.warnings,
        [
            Warning::Size("idle.png".into(), 512, 512),
            Warning::TalkBlinkAlone
        ]
    );
}

#[test]
fn layers_keep_order_roles_and_scaled_wobble() {
    let layer = |name: &str| Layer {
        name: name.into(),
        picture: picture(&format!("{name}.png"), 2160),
        role: LayerRole::guess(name),
        wobble: guess_sway(name),
        stays: false,
    };
    let mut d = layered(vec![
        layer("body"),
        layer("hair"),
        layer("mouth open"),
        layer("рот закритий"),
        layer("очі заплющені"),
        layer("muted mic"),
        layer("навушники"),
    ]);
    d.canvas = 2160;
    d.blink_interval_ms = 6000;
    let built = build(&d).expect("built");
    assert!(built.warnings.is_empty());
    let AvatarBody::Rig(rig) = &built.archive.manifest.avatar else {
        panic!("rig expected");
    };
    let roles: Vec<_> = rig
        .parts
        .iter()
        .map(|p| (p.z, p.mouth, p.eyes, p.mic, p.sound))
        .collect();
    use Visibility::{Any, Closed, Open};
    assert_eq!(
        roles,
        [
            (0, Any, Any, Any, Any),
            (1, Any, Any, Any, Any),
            (2, Open, Any, Any, Any),
            (3, Closed, Any, Any, Any),
            (4, Any, Closed, Any, Any),
            (5, Any, Any, Closed, Any),
            (6, Any, Any, Any, Closed)
        ]
    );
    let wobble = rig.parts[1].wobble.expect("hair sways");
    assert!((wobble.x_amp - 8.0).abs() < f32::EPSILON);
    let e = &built.archive.manifest.effects;
    assert_eq!(e.blink.map(|b| b.interval_ms), Some(6000));
    assert_eq!(e.bounce_on_talk.map(|b| b.height_px), Some(24.0));
    built.archive.write().expect("written");
}

#[test]
fn layers_without_a_mouth_warn() {
    let d = layered(vec![Layer {
        name: "all".into(),
        picture: picture("all.png", 1080),
        role: LayerRole::Always,
        wobble: false,
        stays: false,
    }]);
    let built = build(&d).expect("built");
    assert_eq!(built.warnings, [Warning::NoMouth]);
    assert_eq!(build(&layered(vec![])), Err(Problem::NoLayers));
}

#[test]
fn effects_can_be_switched_off() {
    let mut d = frames(two_frames());
    d.bounce = false;
    d.dim = false;
    let e = build(&d).expect("built").archive.manifest.effects;
    assert!(e.bounce_on_talk.is_none() && e.dim_when_silent.is_none());
}

#[test]
fn guesses_follow_the_web_editor() {
    assert_eq!(LayerRole::guess("Eyes_blink.png"), LayerRole::EyesClosed);
    assert_eq!(LayerRole::guess("очі.png"), LayerRole::EyesOpen);
    assert_eq!(LayerRole::guess("mouth_talk.png"), LayerRole::MouthOpen);
    assert_eq!(LayerRole::guess("рот.png"), LayerRole::MouthClosed);
    assert_eq!(LayerRole::guess("body.png"), LayerRole::Always);
    assert_eq!(LayerRole::guess("mouth a.png"), LayerRole::MouthOpen);
    assert_eq!(LayerRole::guess("рот_о"), LayerRole::MouthOpen);
    assert_eq!(LayerRole::guess("Mic_muted.png"), LayerRole::MicOff);
    assert_eq!(LayerRole::guess("мікрофон.png"), LayerRole::MicOff);
    assert_eq!(LayerRole::guess("headphones.png"), LayerRole::SoundOff);
    assert!(guess_sway("Хвіст.png") && !guess_sway("body.png"));
}

#[test]
fn sizes_come_from_headers() {
    assert_eq!(picture_size(&png(720)), Some((720, 720)));
    let gif = b"GIF89a\x10\x00\x20\x00".to_vec();
    assert_eq!(picture_size(&gif), Some((16, 32)));
    assert_eq!(picture_size(b"nope"), None);
    assert_eq!(picture_size(b"\x89PNG\r\n\x1a\n"), None, "too short");
}

#[test]
fn check_agrees_with_build_without_copying() {
    let mut d = frames(two_frames());
    d.frames[0] = Some(picture("idle.png", 512));
    let built = build(&d).expect("built");
    assert_eq!(check(&d), Ok(built.warnings));
    d.frames[1] = None;
    assert_eq!(check(&d), Err(Problem::MissingFrame(FrameSlot::Talk)));
    assert!(d.has_pictures() && !Draft::default().has_pictures());
}

#[test]
fn switching_kind_keeps_both_sets() {
    let mut d = frames(two_frames());
    d.layered = true;
    assert_eq!(check(&d), Err(Problem::NoLayers));
    d.layered = false;
    assert!(check(&d).is_ok());
}

#[test]
fn muted_and_deafened_pictures_are_optional_frames() {
    let mut slots = two_frames();
    slots[FrameSlot::Muted.index()] = Some(picture("muted.png", 1080));
    slots[FrameSlot::Deafened.index()] = Some(picture("deaf.png", 1080));
    let built = build(&frames(slots)).expect("built");
    let AvatarBody::Frames(f) = &built.archive.manifest.avatar else {
        panic!("frames expected");
    };
    assert_eq!(f.muted.as_deref(), Some("images/muted.png"));
    assert_eq!(f.deafened.as_deref(), Some("images/deafened.png"));
    let bytes = built.archive.write().expect("written");
    let back = AvatarArchive::read(&bytes).expect("read back");
    assert_eq!(back.manifest, built.archive.manifest);
    assert_eq!(back.images.len(), 4);
}

#[test]
fn files_without_microphone_parts_keep_their_old_shape() {
    let built = build(&frames(two_frames())).expect("built");
    let json = String::from_utf8(built.archive.manifest.to_json().expect("json")).expect("utf8");
    assert!(
        !json.contains("muted") && !json.contains("deafened"),
        "{json}"
    );
    let rig = build(&layered(vec![Layer {
        name: "mouth".into(),
        picture: picture("mouth.png", 1080),
        role: LayerRole::MouthOpen,
        wobble: false,
        stays: false,
    }]))
    .expect("built");
    let json = String::from_utf8(rig.archive.manifest.to_json().expect("json")).expect("utf8");
    assert!(
        !json.contains("\"mic\"") && !json.contains("\"sound\""),
        "{json}"
    );
}

#[test]
fn dropped_pictures_fill_talking_slots_first() {
    let none = |_: FrameSlot| false;
    assert_eq!(FrameSlot::for_dropped("a.png", none), Some(FrameSlot::Idle));
    assert_eq!(
        FrameSlot::for_dropped("muted.png", none),
        Some(FrameSlot::Muted)
    );
    assert_eq!(
        FrameSlot::for_dropped("навушники.png", none),
        Some(FrameSlot::Deafened)
    );
    let four = |s: FrameSlot| s.index() < 4;
    assert_eq!(FrameSlot::for_dropped("fifth.png", four), None);
    assert_eq!(
        FrameSlot::for_dropped("mic_off.png", four),
        Some(FrameSlot::Muted)
    );
    let muted_taken = |s: FrameSlot| s == FrameSlot::Muted;
    assert_eq!(
        FrameSlot::for_dropped("mute.png", muted_taken),
        Some(FrameSlot::Idle)
    );
}

#[test]
fn a_scream_picture_or_layer_turns_screaming_on() {
    let plain = build(&frames(two_frames())).expect("built");
    assert!(plain.archive.manifest.effects.scream.is_none());
    let mut slots = two_frames();
    slots[FrameSlot::Scream.index()] = Some(picture("scream.png", 1080));
    let built = build(&frames(slots)).expect("built");
    let AvatarBody::Frames(f) = &built.archive.manifest.avatar else {
        panic!("frames expected");
    };
    assert_eq!(f.scream.as_deref(), Some("images/scream.png"));
    assert_eq!(built.archive.manifest.effects.scream, Some(scream(1080)));
    let rig = build(&layered(vec![
        Layer {
            name: "mouth".into(),
            picture: picture("mouth.png", 1080),
            role: LayerRole::MouthOpen,
            wobble: false,
            stays: false,
        },
        Layer {
            name: "крик".into(),
            picture: picture("крик.png", 1080),
            role: LayerRole::guess("крик.png"),
            wobble: false,
            stays: false,
        },
    ]))
    .expect("built");
    let AvatarBody::Rig(r) = &rig.archive.manifest.avatar else {
        panic!("rig expected");
    };
    assert_eq!(LayerRole::of(&r.parts[1]), Some(LayerRole::Scream));
    assert_eq!(
        (r.parts[1].mouth, r.parts[1].scream),
        (Visibility::Open, Visibility::Open)
    );
    assert_eq!(
        r.parts[0].scream,
        Visibility::Any,
        "the talking mouth stays as it is"
    );
    assert!(rig.archive.manifest.effects.scream.is_some());
    let bytes = rig.archive.write().expect("written");
    assert_eq!(
        AvatarArchive::read(&bytes).expect("read back").manifest,
        rig.archive.manifest
    );
    assert_eq!(
        FrameSlot::for_dropped("SCREAM.png", |_| false),
        Some(FrameSlot::Scream)
    );
}

#[test]
fn a_layer_that_stays_put_ignores_the_jump() {
    let layer = |name: &str, stays| Layer {
        name: name.into(),
        picture: picture(&format!("{name}.png"), 1080),
        role: LayerRole::Always,
        wobble: false,
        stays,
    };
    let built = build(&layered(vec![layer("body", false), layer("desk", true)])).expect("built");
    let AvatarBody::Rig(rig) = &built.archive.manifest.avatar else {
        panic!("a rig expected");
    };
    let stays: Vec<bool> = rig.parts.iter().map(|p| p.ignore_bounce).collect();
    assert_eq!(stays, [false, true]);
}

#[test]
fn vowel_mouths_are_guessed_from_names() {
    use crate::Vowel;
    for (name, vowel) in [
        ("mouth a.png", Some(Vowel::A)),
        ("Mouth EE.png", Some(Vowel::I)),
        ("рот_о.png", Some(Vowel::O)),
        ("губи у", Some(Vowel::U)),
        ("mouth-e", Some(Vowel::E)),
        ("рот і.kra", Some(Vowel::I)),
        ("mouth open.png", None),
        ("a.png", None),
        ("eyes o.png", None),
        ("mouth.a", None),
    ] {
        assert_eq!(guess_vowel(name), vowel, "{name}");
    }
}
