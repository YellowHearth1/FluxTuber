use super::*;
use fluxtuber_format::Manifest;

/// A 100×80 PNG with a solid 10×20 box from (30, 40).
fn layer() -> Vec<u8> {
    let mut img = image::RgbaImage::new(100, 80);
    for y in 40..60 {
        for x in 30..40 {
            img.put_pixel(x, y, image::Rgba([200, 30, 30, 255]));
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    out.into_inner()
}

fn rig(parts: serde_json::Value, extra: serde_json::Value) -> AvatarArchive {
    let mut m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 100, "height": 80 },
        "avatar": { "kind": "rig", "parts": parts }
    });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    let manifest = Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("valid");
    let mut images = BTreeMap::new();
    for name in ["a", "b", "c"] {
        images.insert(format!("images/{name}.png"), layer());
    }
    AvatarArchive { manifest, images }
}

fn part<'a>(a: &'a AvatarArchive, id: &str) -> &'a fluxtuber_format::Part {
    let AvatarBody::Rig(r) = &a.manifest.avatar else {
        panic!("a rig");
    };
    r.parts.iter().find(|p| p.id == id).expect("part")
}

#[test]
fn trimmed_pictures_keep_every_pixel_in_place() {
    let mut a = rig(
        serde_json::json!([
            { "id": "a", "image": "images/a.png", "x": 5, "y": 7, "pivot_x": 50, "pivot_y": 40 },
            { "id": "b", "image": "images/b.png", "flip_x": true },
            { "id": "c", "image": "images/c.png" }
        ]),
        serde_json::json!({ "expressions": [ { "name": "sad", "parts": { "c": "images/a.png" } } ] }),
    );
    let done = trim_rig(&mut a);
    assert_eq!(
        done.pictures, 1,
        "the mirrored and the swapped part keep their pictures"
    );
    assert_eq!((done.pixels_before, done.pixels_after), (8000, 200));
    let cut = image::load_from_memory(&a.images["images/a.png"])
        .expect("png")
        .into_rgba8();
    assert_eq!(cut.dimensions(), (10, 20));
    assert!(
        cut.pixels().all(|p| p.0[3] == 255),
        "only the drawn box is left"
    );
    let p = part(&a, "a");
    // The picture's corner was at 5 + 0 - 50 = -45; the box at -45 + 30 = -15. It still is.
    assert_eq!((p.pivot_x, p.pivot_y), (20.0, 0.0));
    assert_eq!((p.x - p.pivot_x, p.y - p.pivot_y), (-15.0, 7.0));
    assert_eq!(a.images["images/b.png"], layer(), "untouched");
    assert_eq!(a.images["images/c.png"], layer(), "untouched");
    let bytes = a.write().expect("still a valid file");
    AvatarArchive::read(&bytes).expect("reads back");
    assert_eq!(trim_rig(&mut a), Trimmed::default(), "nothing left to cut");
}

#[test]
fn pictures_drawn_all_over_are_left_alone() {
    let mut full = image::RgbaImage::from_pixel(100, 80, image::Rgba([1, 2, 3, 255]));
    full.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
    let mut out = std::io::Cursor::new(Vec::new());
    full.write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    let mut a = rig(
        serde_json::json!([{ "id": "a", "image": "images/a.png" }]),
        serde_json::json!({}),
    );
    a.images.insert("images/a.png".into(), out.into_inner());
    let before = a.clone();
    assert_eq!(trim_rig(&mut a), Trimmed::default());
    assert_eq!(a, before);
}
