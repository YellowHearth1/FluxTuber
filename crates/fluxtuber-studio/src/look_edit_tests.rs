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
        serde_json::json!({ "kind": "rig", "parts": [
            { "id": "face", "image": "images/a.png" },
            { "id": "smile", "image": "images/a.png" },
            { "id": "tears", "image": "images/a.png" },
            { "id": "cap", "image": "images/a.png" },
            { "id": "crown", "image": "images/a.png" }
        ] })
    } else {
        serde_json::json!({ "kind": "frames", "idle": "images/a.png", "talk": "images/a.png" })
    };
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 10, "height": 10 }, "avatar": avatar
    });
    AvatarArchive {
        manifest: Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("ok"),
        images: [("images/a.png".to_owned(), png())].into(),
    }
}

fn new(label: &str) -> NewCostume {
    NewCostume {
        label: label.into(),
        ..NewCostume::default()
    }
}

#[test]
fn rig_expressions_take_pictures_and_part_roles() {
    let a = archive(true);
    let roles = BTreeMap::from([
        ("smile".to_owned(), PartRole::Hide),
        ("tears".to_owned(), PartRole::OnlyHere),
        ("face".to_owned(), PartRole::Keep),
    ]);
    let mut sad = new("Сум");
    sad.parts = vec![("face".into(), png())];
    let (out, name) = add_expression(&a, sad, &roles).expect("sad");
    assert_eq!(name, "sum");
    let e = &out.manifest.expressions[0];
    assert_eq!(
        (e.hide.clone(), e.show.clone()),
        (vec!["smile".into()], vec!["tears".into()])
    );
    assert!(out.images.contains_key(&e.parts["face"]));
    assert_eq!(e.label.as_deref(), Some("Сум"));

    // The same name again gets a number; nothing at all to change is refused.
    let (out, again) = add_expression(&out, new("Сум"), &roles).expect("again");
    assert_eq!(again, "sum-2");
    assert_eq!(
        add_expression(&out, new("Порожній"), &BTreeMap::new()).map(|_| ()),
        Err(CostumeError::NoPicture)
    );
    assert_eq!(
        add_expression(&out, new(" "), &roles).map(|_| ()),
        Err(CostumeError::NoName)
    );

    // Taking it out drops the picture only it used.
    let path = out.manifest.expressions[0].parts["face"].clone();
    let gone = remove_expression(&out, "sum");
    assert!(!gone.images.contains_key(&path));
    assert!(gone.images.contains_key("images/a.png"));
}

#[test]
fn frame_expressions_need_the_silent_picture() {
    let a = archive(false);
    let roles = BTreeMap::from([("x".to_owned(), PartRole::Hide)]);
    assert_eq!(
        add_expression(&a, new("Злість"), &roles).map(|_| ()),
        Err(CostumeError::NoPicture),
        "part roles mean nothing without parts"
    );
    let mut angry = new("Злість");
    angry.frames[0] = Some(png());
    let (out, name) = add_expression(&a, angry, &BTreeMap::new()).expect("angry");
    let frames = out.manifest.expressions[0].frames.as_ref().expect("frames");
    assert!(out.images.contains_key(&frames.idle));
    assert_eq!(name, "zlist");
}

#[test]
fn toggles_take_parts_and_turns_in_a_group() {
    let a = archive(true);
    let caps = BTreeSet::from(["cap".to_owned()]);
    let (out, cap) = add_toggle(&a, "Кепка", &caps, true, "Шапки").expect("cap");
    let crowns = BTreeSet::from(["crown".to_owned()]);
    let (out, crown) = add_toggle(&out, "Корона", &crowns, true, "Шапки").expect("crown");
    let t = &out.manifest.toggles;
    assert_eq!(
        (t[0].name.as_str(), t[0].on),
        (cap.as_str(), false),
        "the crown took over"
    );
    assert_eq!((t[1].name.as_str(), t[1].on), (crown.as_str(), true));
    assert_eq!(t[0].group, t[1].group);
    assert_eq!(
        add_toggle(&out, "Нічого", &BTreeSet::new(), false, "").map(|_| ()),
        Err(CostumeError::NoPicture)
    );
    assert_eq!(remove_toggle(&out, &cap).manifest.toggles.len(), 1);
    assert!(add_toggle(&archive(false), "Окуляри", &caps, false, "").is_err());
}
