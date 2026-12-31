//! How parts look in the open «Розставити частини»: sprite sheets, replaced pictures, rainbows
//! the squash on blinking, parts that trail behind and clipping.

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
            restart: false,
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
        restart: false,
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

#[test]
fn a_trailing_part_falls_behind_the_jump_in_the_live_preview_and_catches_up() {
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Trail(true));
    edit(&mut a, ArrangeMsg::TrailFollow(0.2));
    edit(&mut a, ArrangeMsg::TrailStretch(1.0));
    edit(&mut a, ArrangeMsg::TrailTurn(30.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let drag = a.chosen_part().expect("body").drag.expect("trails");
    assert_eq!((drag.follow_ms, drag.stretch), (200, 1.0));
    a.preview = true;
    let run = |a: &mut Arrange, from: u32, to: u32| {
        for ms in (from..=to).step_by(20) {
            a.clock_ms = ms;
            a.follow_trails();
        }
    };
    // Speech starts at once and the avatar jumps; the body is left below where it belongs.
    run(&mut a, 0, 100);
    assert!(a.lift_now() > 0.0, "the avatar is in the air");
    let lag = a.trails["body"].lag;
    assert!(lag.1 > 5.0 && lag.0 == 0.0, "behind the jump: {lag:?}");
    assert!(a.trailing());
    assert_eq!(a.preview_tick(), std::time::Duration::from_millis(40));
    let body = |a: &Arrange| {
        a.pose()
            .into_iter()
            .find(|p| p.id == "body")
            .expect("drawn")
    };
    let placed = body(&a);
    assert!(placed.stretch.1 > 1.0, "the trailing picture stretches");
    assert!(placed.angle_deg > 0.0, "and turns while it is below");
    // The preview's made-up speech is silent from 5.1 s to 6 s: the body catches up and stays.
    run(&mut a, 120, 5_900);
    assert_eq!(a.trails["body"].lag, (0.0, 0.0));
    assert_eq!((body(&a).stretch, body(&a).angle_deg), ((1.0, 1.0), 0.0));
    // Off with the preview: nothing is left behind.
    edit(&mut a, ArrangeMsg::Preview);
    a.follow_trails();
    assert!(a.trails.is_empty());
}

#[test]
fn a_part_that_stays_only_turns_in_the_live_preview() {
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Trail(true));
    edit(&mut a, ArrangeMsg::TrailTurn(30.0));
    edit(&mut a, ArrangeMsg::TrailStay(true));
    let drag = a.chosen_part().expect("body").drag.expect("trails");
    assert!(drag.stay);
    let still = a
        .pose()
        .into_iter()
        .find(|p| p.id == "body")
        .expect("drawn");
    a.preview = true;
    for ms in (0..=100).step_by(20) {
        a.clock_ms = ms;
        a.follow_trails();
    }
    assert!(a.trails["body"].lag.1 > 5.0, "it would be behind the jump");
    let body = a
        .pose()
        .into_iter()
        .find(|p| p.id == "body")
        .expect("drawn");
    assert!(body.angle_deg > 0.0, "so it turns");
    // It is drawn where it belongs, not left below the jump.
    assert_eq!((body.x, body.y), (still.x, still.y));
    edit(&mut a, ArrangeMsg::TrailStay(false));
    assert!(!a.chosen_part().expect("body").drag.expect("trails").stay);
}

#[test]
fn a_springy_part_swings_past_in_the_live_preview_and_settles() {
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Trail(true));
    edit(&mut a, ArrangeMsg::TrailSpring(2.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let drag = a.chosen_part().expect("body").drag.expect("trails");
    assert_eq!(drag.spring, fluxtuber_format::manifest::MAX_DRAG_SPRING);
    edit(&mut a, ArrangeMsg::TrailSpring(0.7));
    edit(&mut a, ArrangeMsg::SlideEnd);
    a.preview = true;
    // The jump lifts the avatar; a springy body goes past it (above, a negative lag) at times.
    let mut above = 0.0_f32;
    for ms in (0..=1_000).step_by(20) {
        a.clock_ms = ms;
        a.follow_trails();
        above = above.min(a.trails["body"].lag.1);
    }
    assert!(above < -1.0, "it should swing past: {above}");
    for ms in (1_020..=5_900).step_by(20) {
        a.clock_ms = ms;
        a.follow_trails();
    }
    // A springy part takes longer to come to rest; by the end of the quiet it is nearly there.
    let lag = a.trails["body"].lag;
    assert!(
        lag.0.abs() + lag.1.abs() < 0.5,
        "nearly at rest in the quiet: {lag:?}"
    );
}

#[test]
fn a_talking_mouth_can_be_drawn_for_a_vowel_and_other_roles_drop_it() {
    use fluxtuber_format::{Vowel, builder::LayerRole};
    let mut a = opened();
    a.chosen = Some("mouth".into());
    edit(&mut a, ArrangeMsg::Role(LayerRole::MouthOpen));
    edit(&mut a, ArrangeMsg::Vowel(Some(Vowel::O)));
    assert_eq!(a.chosen_part().expect("mouth").vowel, Some(Vowel::O));
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(a.chosen_part().expect("mouth").vowel, None);
    edit(&mut a, ArrangeMsg::Vowel(Some(Vowel::A)));
    edit(&mut a, ArrangeMsg::Role(LayerRole::EyesOpen));
    assert_eq!(
        a.chosen_part().expect("mouth").vowel,
        None,
        "only a talking mouth has a vowel"
    );
    // The live preview's made-up speech goes round the vowels.
    assert_eq!(crate::arrange::vowel_at(0), Vowel::A);
    assert_eq!(crate::arrange::vowel_at(450), Vowel::U);
}

#[test]
fn clipping_to_the_parent_is_one_undoable_step() {
    let mut a = opened();
    if let Some(mouth) = a.parts.iter_mut().find(|p| p.id == "mouth") {
        mouth.parent = Some("body".into());
    }
    a.chosen = Some("mouth".into());
    edit(&mut a, ArrangeMsg::Clip(true));
    assert!(a.chosen_part().expect("mouth").clip);
    assert!(a.changed());
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.chosen_part().expect("mouth").clip);
}

#[test]
fn a_part_can_be_set_to_be_knocked_back_by_hits() {
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Hit(true));
    let hit = a.chosen_part().expect("body").hit.expect("knocked back");
    assert!(
        hit.push_px > 0.0 && hit.turn_deg > 0.0,
        "a new knock back moves: {hit:?}"
    );
    edit(&mut a, ArrangeMsg::HitPush(30.0));
    edit(&mut a, ArrangeMsg::HitTurn(-500.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let hit = a.chosen_part().expect("body").hit.expect("knocked back");
    assert_eq!(
        (hit.push_px, hit.turn_deg),
        (30.0, -fluxtuber_format::manifest::MAX_HIT_TURN)
    );
    edit(&mut a, ArrangeMsg::Hit(false));
    assert_eq!(a.chosen_part().expect("body").hit, None);
}

#[test]
fn a_part_can_bend_and_wag() {
    use crate::app::BendKnob;
    let mut a = opened();
    a.chosen = Some("body".into());
    edit(&mut a, ArrangeMsg::Bend(true));
    let bend = |a: &Arrange| a.chosen_part().expect("body").bend.clone().expect("bends");
    assert_eq!(bend(&a), fluxtuber_format::manifest::Bend::default());
    edit(&mut a, ArrangeMsg::BendSet(BendKnob::WagMs, 500.0));
    assert_eq!(bend(&a).wag, None, "no wag yet, so no wag speed");
    edit(&mut a, ArrangeMsg::BendSet(BendKnob::WagDeg, 20.0));
    edit(&mut a, ArrangeMsg::BendSet(BendKnob::WagMs, 50.0));
    edit(&mut a, ArrangeMsg::BendSet(BendKnob::Gravity, 3.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let b = bend(&a);
    assert_eq!(
        b.wag.map(|w| (w.deg, w.period_ms)),
        Some((20.0, 100)),
        "kept in range"
    );
    assert_eq!(b.gravity, 1.0);
    edit(&mut a, ArrangeMsg::BendSet(BendKnob::WagDeg, 0.0));
    assert_eq!(bend(&a).wag, None, "0 degrees is no wag");
    edit(&mut a, ArrangeMsg::Bend(false));
    assert_eq!(a.chosen_part().expect("body").bend, None);
}
