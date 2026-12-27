//! A check with the real model files and a real photo of a face, which the repository does not
//! carry. Set FLUXTUBER_FACE_MODELS to a folder with OpenSeeFace's model files and
//! FLUXTUBER_FACE_PICTURE to a PNG of one face that fills most of the picture; without them the
//! test only says so.

use std::path::PathBuf;

use fluxtuber_face::{Frame, Rect, Tracker, model};

fn given(name: &str) -> Option<PathBuf> {
    let value = std::env::var_os(name).map(PathBuf::from);
    if value.is_none() {
        eprintln!("{name} is not set; nothing checked with real files");
    }
    value
}

#[test]
fn real_models_find_the_points_of_a_real_face() {
    let (Some(dir), Some(picture)) = (
        given("FLUXTUBER_FACE_MODELS"),
        given("FLUXTUBER_FACE_PICTURE"),
    ) else {
        return;
    };
    for known in model::ALL {
        assert!(
            model::is_ready(&dir, known),
            "{} is missing or changed",
            known.file
        );
    }
    let Ok(img) = image::open(&picture) else {
        panic!("cannot read the picture")
    };
    let img = img.to_rgb8();
    let Some(frame) = Frame::new(img.width(), img.height(), img.into_raw()) else {
        panic!("size")
    };
    for exact in [false, true] {
        let Ok(tracker) = Tracker::open(&dir, exact) else {
            panic!("models")
        };
        // A picture that is all face: the cut-out, once grown, is the whole picture.
        let (w, h) = (frame.width as f32, frame.height as f32);
        let face = Rect {
            x: w * 0.1 / 1.2,
            y: h * 0.125 / 1.25,
            w: w / 1.2,
            h: h / 1.25,
        };
        let started = std::time::Instant::now();
        let Ok(Some((pts, sure))) = tracker.points_in(&frame, face) else {
            panic!("no points")
        };
        eprintln!("exact {exact}: sure {sure:.3} in {:?}", started.elapsed());
        assert!(sure > 0.6, "sure {sure}");
        assert!(
            pts.iter()
                .all(|p| (0.0..w).contains(&p.x) && (0.0..h).contains(&p.y))
        );
        // The face is upright: brows over the eyes, eyes over the nose tip, nose over the lips,
        // lips over the chin; and the face's right eye is on the picture's left.
        let y = |i: usize| pts[i].y;
        assert!(y(19) < y(37) && y(37) < y(30) && y(30) < y(51) && y(51) < y(8));
        assert!(pts[36].x < pts[45].x);
        let mut reader = fluxtuber_face::features::Reader::default();
        let look = reader.read(&pts);
        eprintln!("{look:?}");
        assert!(look.yaw.abs() < 45.0 && look.roll.abs() < 45.0, "{look:?}");
        // The pupils of eyes looking about ahead sit about in the middle.
        if tracker.sees_gaze() {
            let Ok(Some((x, y))) = tracker.gaze_of(&frame, &pts) else {
                panic!("no gaze")
            };
            eprintln!("gaze {x:.2} {y:.2}");
            assert!(x.abs() < 0.5 && y.abs() < 0.9, "{x} {y}");
        }
    }
}
