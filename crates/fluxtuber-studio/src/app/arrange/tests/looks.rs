//! How parts look in the open «Розставити частини»: sprite sheets, replaced pictures, rainbows
//! and the squash on blinking.

use super::*;

#[test]
fn a_sprite_sheet_shows_one_frame_and_undo_brings_the_whole_picture_back() {
    let mut a = opened();
    if let Some(archive) = a.archive.as_mut() {
        archive.images.insert("images/sq.png".into(), square_png());
    }
    let size = |a: &Arrange| {
        let p = &a.pictures["images/sq.png"];
        (p.width, p.height)
    };
    a.chosen = Some("body".into());
    edit(
        &mut a,
        ArrangeMsg::Sheet(Some(fluxtuber_format::Sheet {
            columns: 4,
            rows: 2,
            fps: 8.0,
            once: false,
            frame: 0,
        })),
    );
    a.sync_sheets();
    assert_eq!(size(&a), (25.0, 50.0), "one frame of a 4 × 2 sheet");
    edit(&mut a, ArrangeMsg::Undo);
    a.sync_sheets();
    assert_eq!(size(&a), (100.0, 100.0));
}

#[test]
fn a_replaced_picture_keeps_the_pivot_on_the_drawing_and_undo_brings_the_old_one_back() {
    let mut a = opened();
    if let Some(archive) = a.archive.as_mut() {
        archive.images.insert("images/sq.png".into(), square_png());
    }
    let big = {
        let img = image::RgbaImage::from_pixel(200, 50, image::Rgba([0, 0, 0, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("png");
        bytes
    };
    assert_eq!(
        a.replace_picture(big.clone()),
        Err(replace::Refused::NoPart),
        "nothing is chosen"
    );
    a.chosen = Some("body".into());
    assert_eq!(
        a.replace_picture(b"not a picture".to_vec()),
        Err(replace::Refused::NotAPicture)
    );
    assert_eq!(a.replace_picture(big), Ok(()));
    let body = a.chosen_part().expect("body").clone();
    assert_eq!(body.image.as_deref(), Some("images/replaced-1.png"));
    assert_eq!((body.pivot_x, body.pivot_y), (100.0, 25.0));
    let mouth = a.parts.iter().find(|p| p.id == "mouth").expect("mouth");
    assert_eq!(
        mouth.image.as_deref(),
        Some("images/sq.png"),
        "only the chosen part"
    );
    assert!(a.changed());

    edit(&mut a, ArrangeMsg::Undo);
    let body = a.chosen_part().expect("body");
    assert_eq!(body.image.as_deref(), Some("images/sq.png"));
    let mut archive = a.archive.clone().expect("open");
    if let AvatarBody::Rig(rig) = &mut archive.manifest.avatar {
        rig.parts = a.parts.clone();
    }
    replace::drop_unused(&mut archive, &a.swapped);
    assert!(
        !archive.images.contains_key("images/replaced-1.png"),
        "a picture nobody uses is not saved"
    );
    assert!(archive.images.contains_key("images/sq.png"));
    edit(&mut a, ArrangeMsg::Redo);
    assert_eq!(
        a.chosen_part().expect("body").image.as_deref(),
        Some("images/replaced-1.png")
    );
}

#[test]
fn the_live_preview_plays_a_sprite_sheet() {
    let mut a = opened();
    if let Some(archive) = a.archive.as_mut() {
        archive.images.insert("images/sq.png".into(), square_png());
    }
    a.chosen = Some("body".into());
    let sheet = fluxtuber_format::Sheet {
        columns: 4,
        rows: 1,
        fps: 2.0,
        once: false,
        frame: 0,
    };
    edit(&mut a, ArrangeMsg::Sheet(Some(sheet)));
    a.sync_sheets();
    let shown = |a: &Arrange| {
        a.pose()
            .into_iter()
            .find(|p| p.id == "body")
            .map(|p| p.image)
            .expect("body")
    };
    assert_eq!(shown(&a), "images/sq.png", "still while the preview is off");
    edit(&mut a, ArrangeMsg::Preview);
    a.sync_frames();
    a.clock_ms = 1600;
    assert_eq!(shown(&a), "images/sq.png#4x1#3");
    assert_eq!(a.pictures[&shown(&a)].width, 25.0);
    edit(&mut a, ArrangeMsg::Preview);
    a.sync_frames();
    assert!(a.pictures.keys().all(|k| !k.contains('#')), "frames let go");
}

#[test]
fn a_rainbow_part_changes_colour_only_in_the_live_preview() {
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Tint(Some("#99ddff".into())));
    edit(&mut a, ArrangeMsg::Rainbow(true));
    edit(&mut a, ArrangeMsg::RainbowSeconds(6.0));
    assert_eq!(a.chosen_part().expect("body").rainbow_ms, Some(6000));
    let tint = |a: &Arrange| {
        a.pose()
            .into_iter()
            .find(|p| p.id == "body")
            .and_then(|p| p.tint)
    };
    assert_eq!(
        tint(&a),
        Some([0x99, 0xdd, 0xff]),
        "the tint while the preview is off"
    );
    edit(&mut a, ArrangeMsg::Preview);
    a.clock_ms = 0;
    assert_eq!(tint(&a), Some([255, 0, 0]));
    a.clock_ms = 2000;
    assert_eq!(tint(&a), Some([0, 255, 0]), "a third of the round");
    edit(&mut a, ArrangeMsg::Rainbow(false));
    assert_eq!(a.chosen_part().expect("body").rainbow_ms, None);
}

#[test]
fn squashing_on_a_blink_is_set_for_the_whole_avatar() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::SquishOnBlink(true));
    assert_eq!(a.fx.squish_on_blink, Some(0.1));
    edit(&mut a, ArrangeMsg::SquishAmount(0.9));
    assert_eq!(
        a.fx.squish_on_blink,
        Some(fluxtuber_format::manifest::MAX_SQUISH)
    );
    edit(&mut a, ArrangeMsg::SlideEnd);
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(a.fx.squish_on_blink, Some(0.1));
    edit(&mut a, ArrangeMsg::SquishOnBlink(false));
    assert_eq!(a.fx.squish_on_blink, None);
}
