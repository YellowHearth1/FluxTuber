use super::*;
use fluxtuber_format::Manifest;

/// The smallest PNG: one transparent pixel.
fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, 1, 1);
    encoder.set_color(::png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&[0, 0, 0, 0]).expect("data");
    drop(writer);
    out
}

fn archive(rig: bool) -> AvatarArchive {
    let avatar = if rig {
        serde_json::json!({ "kind": "rig", "parts": [{ "id": "hat", "image": "images/hat.png" }] })
    } else {
        serde_json::json!({ "kind": "frames", "idle": "images/hat.png", "talk": "images/hat.png" })
    };
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 10, "height": 10 }, "avatar": avatar
    });
    AvatarArchive {
        manifest: Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("ok"),
        images: [("images/hat.png".to_owned(), png())].into(),
    }
}

#[test]
fn a_frames_costume_is_added_and_taken_out_with_its_pictures() {
    let start = archive(false);
    let new = NewCostume {
        label: "Жабка".into(),
        frames: [Some(png()), Some(png()), None, None],
        parts: Vec::new(),
    };
    let (with, name) = add(&start, new).expect("added");
    assert_eq!(name, "zhabka");
    let costume = &with.manifest.costumes[0];
    assert_eq!(costume.label.as_deref(), Some("Жабка"));
    let frames = costume.frames.as_ref().expect("frames");
    assert_eq!(frames.idle, "images/costume-zhabka-idle.png");
    assert!(with.images.contains_key(&frames.idle));
    assert!(with.write().is_ok(), "the file can be written");
    let (twice, second) = add(
        &with,
        NewCostume {
            label: "Жабка".into(),
            frames: [Some(png()), None, None, None],
            parts: Vec::new(),
        },
    )
    .expect("again");
    assert_eq!(second, "zhabka-2");
    let back = remove(&twice, "zhabka");
    assert_eq!(back.manifest.costumes.len(), 1);
    assert!(!back.images.contains_key("images/costume-zhabka-idle.png"));
    assert!(
        back.images.contains_key("images/hat.png"),
        "the avatar's own pictures stay"
    );
}

#[test]
fn rigs_may_swap_only_parts_and_wrong_input_changes_nothing() {
    let start = archive(true);
    let crown = NewCostume {
        label: "Корона".into(),
        parts: vec![("hat".into(), png())],
        ..NewCostume::default()
    };
    let (with, _) = add(&start, crown).expect("part costume");
    assert_eq!(
        with.manifest.costumes[0].parts["hat"],
        "images/costume-korona-hat.png"
    );
    let nothing = NewCostume {
        label: "Порожньо".into(),
        ..NewCostume::default()
    };
    assert_eq!(
        add(&start, nothing).map(|_| ()),
        Err(CostumeError::NoPicture)
    );
    let junk = NewCostume {
        label: "Х".into(),
        frames: [Some(b"junk".to_vec()), None, None, None],
        parts: Vec::new(),
    };
    assert_eq!(
        add(&start, junk).map(|_| ()),
        Err(CostumeError::NotAPicture)
    );
    let unknown = NewCostume {
        label: "Плащ".into(),
        parts: vec![("cape".into(), png())],
        ..NewCostume::default()
    };
    assert!(matches!(add(&start, unknown), Err(CostumeError::Format(_))));
    let unnamed = NewCostume {
        label: "  ".into(),
        frames: [Some(png()), None, None, None],
        parts: Vec::new(),
    };
    assert_eq!(add(&start, unnamed).map(|_| ()), Err(CostumeError::NoName));
}
