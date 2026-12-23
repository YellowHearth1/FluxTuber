use fluxtuber_format::Manifest;
use fluxtuber_format::builder::LayerRole;

use super::*;
use crate::app::picture::decode;

/// A see-through 100×100 picture with a solid square from (40, 40) to (60, 60).
fn square() -> Picture {
    decode(&square_png()).expect("decodes")
}

fn square_png() -> Vec<u8> {
    let mut img = image::RgbaImage::new(100, 100);
    for y in 40..60 {
        for x in 40..60 {
            img.put_pixel(x, y, image::Rgba([200, 30, 30, 255]));
        }
    }
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .expect("png");
    bytes
}

fn opened() -> Arrange {
    let m = serde_json::json!({
        "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
        "canvas": { "width": 400, "height": 400 },
        "avatar": { "kind": "rig", "parts": [
            { "id": "body", "image": "images/sq.png", "x": 100, "y": 100,
              "pivot_x": 50, "pivot_y": 50, "z": 0 },
            { "id": "mouth", "image": "images/sq.png", "x": 300, "y": 300,
              "pivot_x": 50, "pivot_y": 50, "z": 1, "mouth": "open" }
        ] }
    });
    let manifest = Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("valid");
    let archive = AvatarArchive {
        manifest,
        images: Default::default(),
    };
    let mut a = Arrange::new("kit".into());
    a.parts = rig_parts(&archive);
    a.saved = a.parts.clone();
    a.fx = archive.manifest.effects.clone();
    a.saved_fx = a.fx.clone();
    a.archive = Some(archive);
    a.pictures.insert("images/sq.png".into(), square());
    a
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[test]
fn only_drawn_pixels_of_shown_parts_are_picked() {
    let mut a = opened();
    assert_eq!(a.part_at(at(105.0, 95.0)).as_deref(), Some("body"));
    assert_eq!(a.part_at(at(70.0, 70.0)), None, "see-through corner");
    assert_eq!(
        a.part_at(at(300.0, 300.0)),
        None,
        "the open mouth is hidden while silent"
    );
    edit(&mut a, ArrangeMsg::Look(LookFlag::Talking));
    assert_eq!(a.part_at(at(300.0, 300.0)).as_deref(), Some("mouth"));
}

#[test]
fn a_drag_moves_the_picked_part_and_undoes_in_one_step() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::Press(at(105.0, 95.0)));
    edit(&mut a, ArrangeMsg::Drag(at(125.0, 115.0)));
    edit(&mut a, ArrangeMsg::Drag(at(155.0, 145.0)));
    edit(&mut a, ArrangeMsg::Release);
    let body = a.chosen_part().expect("chosen");
    assert_eq!((body.x, body.y), (150.0, 150.0));
    assert!(a.changed());
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.changed());
    assert!(!a.can_undo());
}

#[test]
fn turning_and_sizing_follow_the_pointer_around_the_pivot() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Tool(Tool::Turn));
    edit(&mut a, ArrangeMsg::Press(at(150.0, 100.0)));
    edit(&mut a, ArrangeMsg::Drag(at(100.0, 150.0)));
    edit(&mut a, ArrangeMsg::Release);
    assert!((a.chosen_part().expect("body").rotation_deg - 90.0).abs() < 1e-3);
    edit(&mut a, ArrangeMsg::Tool(Tool::Size));
    edit(&mut a, ArrangeMsg::Press(at(110.0, 100.0)));
    edit(&mut a, ArrangeMsg::Drag(at(130.0, 100.0)));
    edit(&mut a, ArrangeMsg::Release);
    assert!((a.chosen_part().expect("body").scale - 3.0).abs() < 1e-3);
    edit(&mut a, ArrangeMsg::Straighten);
    let body = a.chosen_part().expect("body");
    assert_eq!((body.rotation_deg, body.scale), (0.0, 1.0));
}

#[test]
fn a_slide_is_one_undo_step() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("mouth".into()));
    for deg in [10.0, 20.0, 30.0] {
        edit(&mut a, ArrangeMsg::Angle(deg));
    }
    edit(&mut a, ArrangeMsg::SlideEnd);
    assert_eq!(a.undo.len(), 1);
    edit(&mut a, ArrangeMsg::Restack(false));
    assert_eq!(a.parts[1].z, 0, "the mouth went under the body");
}

#[test]
fn zooming_keeps_the_point_under_the_mouse_and_stays_in_bounds() {
    let view = View::whole((400.0, 400.0));
    let closer = view.zoomed(2.0, at(100.0, 100.0));
    assert_eq!(closer.zoom, 2.0);
    // The point was 100 px left and up of the middle; at twice the size it is 50 px away.
    assert_eq!((closer.centre.x, closer.centre.y), (150.0, 150.0));
    assert_eq!(view.zoomed(100.0, at(0.0, 0.0)).zoom, MAX_ZOOM);
    assert_eq!(view.zoomed(0.01, at(0.0, 0.0)).zoom, MIN_ZOOM);
}

#[test]
fn roles_and_sway_change_the_chosen_part() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Role(LayerRole::EyesClosed));
    edit(&mut a, ArrangeMsg::Sway(true));
    let body = a.chosen_part().expect("body");
    assert_eq!(LayerRole::of(body), Some(LayerRole::EyesClosed));
    assert!(body.wobble.is_some());
    edit(&mut a, ArrangeMsg::Preview);
    assert!(a.look_now().talking, "the preview starts mid-word");
}

#[test]
fn typing_a_name_is_one_undo_step_and_arrows_nudge() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    for name in ["т", "ті", "тіло"] {
        edit(&mut a, ArrangeMsg::Rename(name.into()));
    }
    edit(&mut a, ArrangeMsg::SlideEnd);
    assert_eq!(a.chosen_part().expect("body").name, "тіло");
    assert_eq!(a.undo.len(), 1);
    edit(&mut a, ArrangeMsg::Rename("x".repeat(200)));
    assert_eq!(
        a.chosen_part().expect("body").name.chars().count(),
        MAX_PART_NAME
    );
    edit(&mut a, ArrangeMsg::Nudge(10.0, -1.0));
    let body = a.chosen_part().expect("body");
    assert_eq!((body.x, body.y), (110.0, 99.0));
}

#[test]
fn sway_sliders_and_mirrors_change_the_chosen_part() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::SwayX(9.0));
    assert!(
        a.chosen_part().expect("body").wobble.is_none(),
        "no sway to size yet"
    );
    edit(&mut a, ArrangeMsg::Sway(true));
    edit(&mut a, ArrangeMsg::SwayX(9.0));
    edit(&mut a, ArrangeMsg::SwaySpeed(2.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let w = a.chosen_part().expect("body").wobble.expect("sways");
    let usual = fluxtuber_format::builder::sway(1080);
    assert_eq!(w.x_amp, 9.0);
    assert!((w.x_freq - usual.x_freq * 2.0).abs() < 1e-6);
    edit(&mut a, ArrangeMsg::Flip(true, true));
    assert!(a.chosen_part().expect("body").flip_x);
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.chosen_part().expect("body").flip_x);
}

#[test]
fn a_hop_is_set_sized_and_seen_in_the_live_preview() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Hop(true));
    edit(&mut a, ArrangeMsg::HopHeight(30.0));
    edit(&mut a, ArrangeMsg::HopSquash(2.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let hop = a.chosen_part().expect("body").hop.expect("hops");
    assert_eq!(hop.height_px, 30.0);
    assert_eq!(
        hop.squash,
        fluxtuber_format::manifest::MAX_SQUASH,
        "kept in range"
    );
    // Speech in the preview starts at 0 ms; 125 ms later the hop is at its top.
    let still = a.pose();
    a.preview = true;
    a.clock_ms = 125;
    let moving = a.pose();
    let (before, after) = (&still[0], &moving[0]);
    assert!(
        (before.y - after.y - 30.0).abs() < 0.5,
        "{} {}",
        before.y,
        after.y
    );
    assert!(after.stretch.1 < 1.0, "squashed at the top");
}

#[test]
fn spins_and_breaths_are_set_and_move_the_live_preview() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Spin(true));
    edit(&mut a, ArrangeMsg::SpinSpeed(90.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    edit(&mut a, ArrangeMsg::Breathe(true));
    edit(&mut a, ArrangeMsg::BreathePeriod(2.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let part = a.chosen_part().expect("body").clone();
    assert_eq!(part.spin.expect("spins").deg_per_s, 90.0);
    assert_eq!(part.breathe.expect("breathes").period_ms, 2_000);
    a.preview = true;
    a.clock_ms = 1_000;
    let turned = a.pose();
    assert!(
        (turned[0].angle_deg - 90.0).abs() < 0.5,
        "{}",
        turned[0].angle_deg
    );
    // Half a breath in: back to its own size.
    assert!((turned[0].scale - 1.0).abs() < 1e-3, "{}", turned[0].scale);
    edit(&mut a, ArrangeMsg::Undo);
    let slower = a
        .chosen_part()
        .expect("body")
        .breathe
        .expect("still breathes");
    assert_eq!(slower.period_ms, 3_000, "the slider was one step");
    edit(&mut a, ArrangeMsg::Undo);
    assert!(
        a.chosen_part().expect("body").breathe.is_none(),
        "the switch was another"
    );
}

#[test]
fn opacity_and_blend_change_the_chosen_part_and_undo() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Opacity(0.4));
    edit(&mut a, ArrangeMsg::Opacity(1.7));
    edit(&mut a, ArrangeMsg::SlideEnd);
    assert_eq!(a.chosen_part().expect("body").opacity, 1.0, "kept in 0..=1");
    edit(&mut a, ArrangeMsg::Opacity(0.4));
    edit(&mut a, ArrangeMsg::SlideEnd);
    edit(&mut a, ArrangeMsg::Blend(fluxtuber_format::Blend::Multiply));
    let body = a.chosen_part().expect("body");
    assert!((body.opacity - 0.4).abs() < 1e-6);
    assert_eq!(body.blend, fluxtuber_format::Blend::Multiply);
    let shown = a
        .pose()
        .into_iter()
        .find(|p| p.id == "body")
        .expect("drawn");
    assert!(
        (shown.opacity - 0.4).abs() < 1e-6,
        "the board shows it see-through"
    );
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(
        a.chosen_part().expect("body").blend,
        fluxtuber_format::Blend::Normal
    );
}

#[test]
fn the_jump_changes_with_undo_and_counts_as_a_change() {
    use fluxtuber_format::BounceKind;
    let mut a = opened();
    let usual = a.fx.bounce_on_talk.expect("the usual jump of a new file");
    assert!(!a.changed());
    edit(&mut a, ArrangeMsg::Jump(Some(BounceKind::Loudness)));
    let b = a.fx.bounce_on_talk.expect("still jumps");
    assert_eq!(b.kind, BounceKind::Loudness);
    assert_eq!(b.height_px, usual.height_px, "the height stays");
    assert!(a.changed(), "a changed jump can be saved");
    edit(&mut a, ArrangeMsg::JumpHeight(30.0));
    edit(&mut a, ArrangeMsg::JumpHeight(5000.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    assert_eq!(
        a.fx.bounce_on_talk.expect("jumps").height_px,
        MAX_JUMP_PX,
        "kept in range"
    );
    edit(&mut a, ArrangeMsg::JumpMs(10.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    assert_eq!(
        a.fx.bounce_on_talk.expect("jumps").duration_ms,
        *JUMP_MS.start()
    );
    assert_eq!(
        a.effects().bounce_on_talk,
        a.fx.bounce_on_talk,
        "the preview uses it"
    );
    edit(&mut a, ArrangeMsg::Jump(None));
    assert!(a.fx.bounce_on_talk.is_none() && a.lift_now() == 0.0);
    edit(&mut a, ArrangeMsg::Undo);
    edit(&mut a, ArrangeMsg::Undo);
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(
        a.fx.bounce_on_talk.map(|b| b.height_px),
        Some(usual.height_px),
        "one undo step per slide"
    );
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(a.fx.bounce_on_talk, Some(usual));
    assert!(!a.changed());
    edit(&mut a, ArrangeMsg::Redo);
    assert_eq!(
        a.fx.bounce_on_talk.map(|b| b.kind),
        Some(BounceKind::Loudness)
    );
}

#[test]
fn screaming_turns_on_with_undo_and_shakes_the_preview() {
    let mut a = opened();
    assert!(a.fx.scream.is_none());
    edit(&mut a, ArrangeMsg::Scream(true));
    let s = a.fx.scream.expect("screams");
    assert!(a.changed());
    edit(&mut a, ArrangeMsg::ScreamLevel(1.4));
    edit(&mut a, ArrangeMsg::SlideEnd);
    edit(&mut a, ArrangeMsg::ScreamShake(500.0));
    edit(&mut a, ArrangeMsg::SlideEnd);
    let now = a.fx.scream.expect("screams");
    assert_eq!(
        (now.level, now.shake_px),
        (1.0, MAX_SHAKE_PX),
        "kept in range"
    );
    // The mouth part becomes a scream mouth; the look shows it while screaming.
    edit(&mut a, ArrangeMsg::GrabLayer("mouth".into()));
    edit(&mut a, ArrangeMsg::Role(LayerRole::Scream));
    edit(&mut a, ArrangeMsg::Look(LookFlag::Screaming));
    assert!(a.look.talking, "screaming turns talking on");
    assert!(a.pose().iter().any(|p| p.id == "mouth"));
    edit(&mut a, ArrangeMsg::Look(LookFlag::Talking));
    assert!(!a.look.screaming, "quiet ends screaming");
    for _ in 0..4 {
        edit(&mut a, ArrangeMsg::Undo);
    }
    assert_eq!(a.fx.scream, None);
    edit(&mut a, ArrangeMsg::Redo);
    assert_eq!(a.fx.scream, Some(s));
    // In the live preview the made-up loudness passes a low scream level now and then, and the
    // avatar shakes only then.
    edit(&mut a, ArrangeMsg::ScreamLevel(0.5));
    edit(&mut a, ArrangeMsg::SlideEnd);
    edit(&mut a, ArrangeMsg::GrabLayer("mouth".into()));
    edit(&mut a, ArrangeMsg::Role(LayerRole::Scream));
    edit(&mut a, ArrangeMsg::Preview);
    let mut shook = false;
    let mut still = false;
    for ms in (0..6000).step_by(20) {
        a.clock_ms = ms;
        let screaming = a.look_now().for_parts(&a.parts).screaming;
        shook |= screaming && a.shake_now() != (0.0, 0.0);
        still |= !screaming && a.shake_now() == (0.0, 0.0);
    }
    assert!(shook && still);
}

#[test]
fn pixel_art_is_one_undoable_step() {
    let mut a = opened();
    assert!(!a.fx.pixel_art);
    edit(&mut a, ArrangeMsg::PixelArt(true));
    assert!(a.fx.pixel_art);
    assert!(a.changed());
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.fx.pixel_art);
    assert!(!a.changed());
}

#[test]
fn a_part_can_stay_put_while_the_avatar_jumps() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Stays(true));
    assert!(a.chosen_part().expect("body").ignore_bounce);
    let pose = a.pose();
    let stays = |id: &str| pose.iter().find(|p| p.id == id).map(|p| p.ignores_bounce);
    assert_eq!(stays("body"), Some(true));
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.chosen_part().expect("body").ignore_bounce);
}

#[test]
fn the_jump_on_a_mood_change_is_one_undoable_step() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::JumpOnMood(true));
    assert!(a.fx.bounce_on_mood);
    edit(&mut a, ArrangeMsg::Undo);
    assert!(!a.fx.bounce_on_mood);
}

#[test]
fn a_tint_shows_in_the_preview_and_can_be_undone() {
    let mut a = opened();
    edit(&mut a, ArrangeMsg::GrabLayer("body".into()));
    edit(&mut a, ArrangeMsg::Tint(Some("#99ddff".into())));
    assert_eq!(
        a.chosen_part().expect("body").tint.as_deref(),
        Some("#99ddff")
    );
    let tint = |a: &Arrange| {
        a.pose()
            .into_iter()
            .find(|p| p.id == "body")
            .and_then(|p| p.tint)
    };
    assert_eq!(tint(&a), Some([0x99, 0xdd, 0xff]));
    edit(&mut a, ArrangeMsg::Undo);
    assert_eq!(tint(&a), None);
}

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
