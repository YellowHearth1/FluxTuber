use std::collections::BTreeMap;

use super::*;

/// A PNG of the given size, half red and half blue from left to right.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_fn(w, h, |x, _| {
        if x < w / 2 {
            image::Rgba([220, 30, 30, 255])
        } else {
            image::Rgba([30, 30, 220, 255])
        }
    });
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    out.into_inner()
}

/// A 2000 × 1000 rig with one part that hops and sways, a jump, a shake and hit points.
fn big(pixel_art: bool) -> AvatarArchive {
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Великий",
        "canvas": { "width": 2000, "height": 1000 },
        "avatar": { "kind": "rig", "parts": [
            { "id": "body", "image": "images/body.png", "x": 1000, "y": 600, "pivot_x": 400, "pivot_y": 300,
              "hop": { "height_px": 40, "squash": 0.2, "duration_ms": 300 },
              "wobble": { "x_amp": 10, "x_freq": 1, "y_amp": 4, "y_freq": 2 } }
        ] },
        "effects": { "bounce_on_talk": { "height_px": 60, "duration_ms": 300 }, "dim_when_silent": null,
                     "blink": null, "scream": { "level": 0.8, "shake_px": 20 }, "pixel_art": pixel_art },
        "anchors": { "head": { "x": 1000, "y": 200 }, "hit_box": { "x": 600, "y": 100, "w": 800, "h": 900 } }
    });
    let manifest = Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("valid");
    let images = BTreeMap::from([("images/body.png".to_owned(), picture(800, 600))]);
    AvatarArchive { manifest, images }
}

fn size(bytes: &[u8]) -> (u32, u32) {
    image::load_from_memory(bytes)
        .expect("png")
        .into_rgba8()
        .dimensions()
}

#[test]
fn everything_shrinks_by_the_same_factor() {
    let mut a = big(false);
    let done = shrink(&mut a, 1000).expect("shrunk");
    assert_eq!(
        (done.before, done.after, done.pictures),
        ((2000, 1000), (1000, 500), 1)
    );
    assert_eq!(size(&a.images["images/body.png"]), (400, 300));
    let AvatarBody::Rig(rig) = &a.manifest.avatar else {
        panic!("a rig");
    };
    let p = &rig.parts[0];
    assert_eq!(
        (p.x, p.y, p.pivot_x, p.pivot_y),
        (500.0, 300.0, 200.0, 150.0)
    );
    assert_eq!(p.hop.expect("hop").height_px, 20.0);
    let w = p.wobble.expect("wobble");
    assert_eq!((w.x_amp, w.y_amp, w.x_freq), (5.0, 2.0, 1.0));
    assert_eq!(
        a.manifest.effects.bounce_on_talk.expect("bounce").height_px,
        30.0
    );
    assert_eq!(a.manifest.effects.scream.expect("scream").shake_px, 10.0);
    let anchors = a.manifest.anchors.expect("anchors");
    assert_eq!(anchors.head.map(|p| (p.x, p.y)), Some((500.0, 100.0)));
    assert_eq!(anchors.hit_box.map(|r| (r.x, r.w)), Some((300.0, 400.0)));
    a.manifest.validate().expect("still a valid avatar");
}

#[test]
fn pixel_art_keeps_hard_edges() {
    let mut a = big(true);
    shrink(&mut a, 500).expect("shrunk");
    let small = image::load_from_memory(&a.images["images/body.png"])
        .expect("png")
        .into_rgba8();
    let mixed = small
        .pixels()
        .filter(|p| p.0[0] != 220 && p.0[0] != 30)
        .count();
    assert_eq!(
        mixed, 0,
        "only the two drawn colours, no blend between them"
    );
}

#[test]
fn small_avatars_and_gifs_stay_as_they_are() {
    let mut a = big(false);
    let before = a.clone();
    let done = shrink(&mut a, 2000).expect("nothing to do");
    assert_eq!(done.pictures, 0);
    assert_eq!(a, before);

    let mut gif = big(false);
    gif.images
        .insert("images/body.png".into(), b"GIF89a....".to_vec());
    let before = gif.clone();
    assert_eq!(
        shrink(&mut gif, 1000),
        Err(ShrinkError::NotPng("images/body.png".into()))
    );
    assert_eq!(gif, before, "nothing changed");
    assert_eq!(shrink(&mut big(false), 10), Err(ShrinkError::TooSmall(10)));
}
