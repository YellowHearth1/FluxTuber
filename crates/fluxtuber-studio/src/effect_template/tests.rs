use super::*;

const GIF: &[u8] = b"GIF89a rest of a picture";
const OGG: &[u8] = b"OggS rest of a sound";

fn every_choice() -> Vec<Choices> {
    let mut all = Vec::new();
    for kind in [Kind::Throw, Kind::Appear, Kind::Motion] {
        for picture in [
            Picture::Builtin("heart"),
            Picture::File {
                name: "pie.gif".into(),
                bytes: GIF.to_vec(),
            },
        ] {
            for from in [
                Origin::Anywhere,
                Origin::Left,
                Origin::Right,
                Origin::Top,
                Origin::Beside,
            ] {
                for aim in [Spot::Head, Spot::Face, Spot::Body, Spot::Anywhere] {
                    all.push(Choices {
                        kind,
                        picture: picture.clone(),
                        name: "Пиріг у лице".into(),
                        from,
                        aim,
                        ..Choices::default()
                    });
                }
            }
        }
    }
    for reaction in [
        Reaction::Wobble,
        Reaction::FlyBack,
        Reaction::Squash,
        Reaction::Spin,
        Reaction::Nothing,
    ] {
        for drift in [Drift::Stay, Drift::Rise, Drift::Fall] {
            all.push(Choices {
                name: "Тест".into(),
                reaction,
                drift,
                splat: reaction != Reaction::Nothing,
                ..Choices::default()
            });
        }
    }
    for motion in MOTIONS {
        for strength in [0.5, 1.0, 2.0] {
            all.push(Choices {
                kind: Kind::Motion,
                name: "Рух".into(),
                motion,
                strength,
                ..Choices::default()
            });
        }
    }
    all
}

#[test]
fn every_choice_makes_a_valid_file() {
    for c in every_choice() {
        let file = build(&c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
        let bytes = file.write().expect("write");
        EffectFile::read(&bytes).unwrap_or_else(|e| panic!("{c:?}: {e}"));
    }
}

#[test]
fn own_pictures_go_into_the_file() {
    let file = build(&Choices {
        name: "Пиріг".into(),
        picture: Picture::File {
            name: "pie.gif".into(),
            bytes: GIF.to_vec(),
        },
        ..Choices::default()
    })
    .expect("build");
    assert_eq!(
        file.media.keys().collect::<Vec<_>>(),
        ["images/picture.gif"]
    );
    assert_eq!(file.manifest.json["icon"], "images/picture.gif");
}

#[test]
fn choices_become_params() {
    let file = build(&Choices {
        name: "Дощ".into(),
        hit_chance: 50,
        count: 4,
        ..Choices::default()
    })
    .expect("build");
    let defaults: Vec<f64> = file.manifest.params.iter().map(|p| p.default).collect();
    assert_eq!(defaults, [50.0, 4.0]);
}

#[test]
fn stronger_motion_goes_further() {
    let c = Choices {
        kind: Kind::Motion,
        name: "Стрибок".into(),
        motion: "jump",
        strength: 2.0,
        ..Choices::default()
    };
    let file = build(&c).expect("build");
    assert_eq!(file.manifest.json["layers"][0]["keyframes"][2]["y"], -0.6);
}

#[test]
fn bad_inputs_are_refused() {
    assert_eq!(build(&Choices::default()), Err(TemplateError::NoName));
    let not_a_picture = Choices {
        name: "x".into(),
        picture: Picture::File {
            name: "a.txt".into(),
            bytes: b"hello".to_vec(),
        },
        ..Choices::default()
    };
    assert_eq!(build(&not_a_picture), Err(TemplateError::NotAPicture));
}

#[test]
fn ids_are_latin() {
    assert_eq!(id_from_name("Злива помідорів"), "zlyva-pomidoriv");
    assert_eq!(id_from_name("Big Tomato!"), "big-tomato");
    assert_eq!(id_from_name("!!!"), "effect");
    assert!(id_from_name(&"я".repeat(100)).len() <= 48);
}

#[test]
fn sound_and_text_go_with_any_kind() {
    for kind in [Kind::Throw, Kind::Appear, Kind::Motion, Kind::SoundText] {
        let file = build(&Choices {
            kind,
            name: "Звук".into(),
            sound: Some(("boom.ogg".into(), OGG.to_vec())),
            text: "{viewer} кидає в {target}: {input}".into(),
            ..Choices::default()
        })
        .unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        assert!(file.media.contains_key("sounds/sound.ogg"), "{kind:?}");
        let kinds: Vec<&str> = file.manifest.json["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .filter_map(|l| l["kind"].as_str())
            .collect();
        assert!(kinds.ends_with(&["sound", "text"]), "{kind:?}: {kinds:?}");
        EffectFile::read(&file.write().expect("write")).expect("reads back");
    }
}

#[test]
fn a_built_in_sound_needs_no_file() {
    let file = build(&Choices {
        kind: Kind::SoundText,
        name: "Бонк".into(),
        builtin_sound: Some("bonk"),
        ..Choices::default()
    })
    .expect("a built-in sound is enough");
    assert!(file.media.is_empty());
    let layers = file.manifest.json["layers"]
        .as_array()
        .expect("layers")
        .clone();
    assert_eq!(layers[0]["file"], "builtin:bonk");
    EffectFile::read(&file.write().expect("write")).expect("reads back");
}

#[test]
fn sound_only_needs_something() {
    let c = Choices {
        kind: Kind::SoundText,
        name: "Тиша".into(),
        ..Choices::default()
    };
    assert_eq!(build(&c), Err(TemplateError::NothingToPlay));
    let not_a_sound = Choices {
        kind: Kind::SoundText,
        name: "x".into(),
        sound: Some(("a.flac".into(), b"fLaC....".to_vec())),
        ..Choices::default()
    };
    assert_eq!(build(&not_a_sound), Err(TemplateError::NotASound));
    let text_only = Choices {
        kind: Kind::SoundText,
        name: "Привіт".into(),
        text: "Привіт, {viewer}!".into(),
        ..Choices::default()
    };
    assert!(build(&text_only).is_ok());
}

#[test]
fn costumes_ask_the_avatar_by_name_with_an_optional_picture() {
    for seconds in COSTUME_SECONDS {
        for transition in TRANSITIONS {
            for picture in [
                Picture::Builtin("tomato"),
                Picture::File {
                    name: "frog.gif".into(),
                    bytes: GIF.to_vec(),
                },
            ] {
                let c = Choices {
                    kind: Kind::Costume,
                    name: "Жабка".into(),
                    costume: "Жабка".into(),
                    costume_seconds: seconds,
                    transition,
                    picture,
                    ..Choices::default()
                };
                let file = build(&c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
                let layer = &file.manifest.json["layers"][0];
                assert_eq!(layer["source"]["costume"], "zhabka");
                let own = matches!(c.picture, Picture::File { .. });
                assert_eq!(
                    layer["fallback"],
                    if own { "effect_frames" } else { "skip" }
                );
                assert_eq!(file.media.len(), usize::from(own));
                if seconds == 0 {
                    assert_eq!(layer["duration_ms"], "until_stopped");
                }
                EffectFile::read(&file.write().expect("write")).expect("reads back");
            }
        }
    }
    let unnamed = Choices {
        kind: Kind::Costume,
        name: "Костюм".into(),
        costume: "!!".into(),
        ..Choices::default()
    };
    assert_eq!(build(&unnamed).map(|_| ()), Err(TemplateError::NoCostume));
}
