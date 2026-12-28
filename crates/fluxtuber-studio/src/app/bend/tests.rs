use fluxtuber_format::manifest::{Bend, Wag};
use iced::widget::image::Handle;

use super::*;

/// A tail drawn pointing right from its pivot on the left edge, 100 by 20.
fn tail() -> Shape {
    Shape::new(100.0, 20.0, (0.0, 10.0), 5)
}

const DOWN: f32 = std::f32::consts::FRAC_PI_2;

#[test]
fn the_picture_bends_from_its_pivot_towards_its_far_edge() {
    let s = tail();
    assert_eq!(s.along, (1.0, 0.0));
    assert_eq!(s.length, 100.0);
    assert_eq!(s.across, (-10.0, 10.0));
    // Room to swing all the way round the pivot.
    let (left, top, w, h) = s.area;
    assert!(left <= -100.0 && top <= -90.0 && w >= 200.0 && h >= 200.0);
    let up = Shape::new(20.0, 100.0, (10.0, 100.0), 5);
    assert_eq!(up.along, (0.0, -1.0), "a pivot at the bottom bends upwards");
}

#[test]
fn a_plain_part_rests_straight() {
    let s = tail();
    let c = settled(&s, &Bend::default(), DOWN);
    let end = c.joints[s.segments];
    assert!(
        (end.0 - 100.0).abs() < 0.01 && (end.1 - 10.0).abs() < 0.01,
        "{end:?}"
    );
}

#[test]
fn a_curl_bends_each_joint_and_gravity_makes_it_sag() {
    let s = tail();
    let curled = settled(
        &s,
        &Bend {
            curl_deg: 10.0,
            ..Bend::default()
        },
        DOWN,
    );
    // Clockwise on screen, where y grows downwards: the tip ends below the line.
    let tip = curled.joints[s.segments];
    assert!(tip.1 > 30.0, "{tip:?}");
    let sagging = settled(
        &s,
        &Bend {
            gravity: 0.5,
            ..Bend::default()
        },
        DOWN,
    );
    assert!(sagging.joints[s.segments].1 > 20.0, "it hangs down");
    let floating = settled(
        &s,
        &Bend {
            gravity: -0.5,
            ..Bend::default()
        },
        DOWN,
    );
    assert!(floating.joints[s.segments].1 < 0.0, "it floats up");
    // Turned upside down, the same part sags the other way on its own picture.
    let turned = settled(
        &s,
        &Bend {
            gravity: 0.5,
            ..Bend::default()
        },
        -DOWN,
    );
    assert!(turned.joints[s.segments].1 < 0.0);
}

#[test]
fn no_joint_bends_more_than_its_most() {
    let s = tail();
    let b = Bend {
        gravity: 1.0,
        max_deg: 5.0,
        ..Bend::default()
    };
    let c = settled(&s, &b, DOWN);
    let mut before = s.angle;
    for a in &c.angles {
        assert!(
            (a - before).abs() <= 5f32.to_radians() + 1e-3,
            "{a} after {before}"
        );
        before = *a;
    }
}

#[test]
fn a_wag_swings_either_way_in_steps() {
    let s = tail();
    let b = Bend {
        wag: Some(Wag {
            deg: 20.0,
            period_ms: 1_000,
        }),
        ..Bend::default()
    };
    let shapes = wagging(&s, &b, DOWN);
    assert_eq!(shapes.len(), usize::from(WAG_STEPS));
    let tips: Vec<f32> = shapes.iter().map(|c| c.joints[s.segments].1).collect();
    let (lo, hi) = tips
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &y| (a.min(y), b.max(y)));
    assert!(lo < 0.0 && hi > 20.0, "it swings both ways: {tips:?}");
    let still = wagging(&s, &Bend::default(), DOWN);
    assert_eq!(still.len(), 1, "no wag, one shape");
}

/// A picture of `w` by `h` pixels, red on its left half and blue on its right.
fn halves(w: u32, h: u32) -> Handle {
    let mut px = Vec::new();
    for _ in 0..h {
        for i in 0..w {
            px.extend_from_slice(if i < w / 2 {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 255]
            });
        }
    }
    Handle::from_rgba(w, h, px)
}

fn pixel(h: &Handle, x: u32, y: u32) -> [u8; 4] {
    let Handle::Rgba { width, pixels, .. } = h else {
        panic!("rgba")
    };
    let at = ((y * width + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

#[test]
fn a_straight_part_is_drawn_as_it_is() {
    let s = tail();
    let (out, (left, top, _, _)) = bent(
        &halves(100, 20),
        (100.0, 20.0),
        &s,
        &settled(&s, &Bend::default(), DOWN),
    )
    .expect("bent");
    let at = |x: f32, y: f32| pixel(&out, (x - left) as u32, (y - top) as u32);
    assert_eq!(at(10.5, 10.5), [255, 0, 0, 255]);
    assert_eq!(at(90.5, 3.5), [0, 0, 255, 255]);
    assert_eq!(at(50.5, 25.5)[3], 0, "nothing below the picture");
    assert_eq!(at(-5.5, 10.5)[3], 0, "nothing behind the pivot's edge");
}

#[test]
fn a_hanging_part_is_drawn_hanging() {
    let s = tail();
    let b = Bend {
        gravity: 1.0,
        max_deg: 90.0,
        ..Bend::default()
    };
    let chain = settled(&s, &b, DOWN);
    let (out, (left, top, _, _)) = bent(&halves(100, 20), (100.0, 20.0), &s, &chain).expect("bent");
    let tip = chain.joints[s.segments];
    let at = |x: f32, y: f32| pixel(&out, (x - left) as u32, (y - top) as u32);
    assert_eq!(
        at(tip.0, tip.1 - 1.0),
        [0, 0, 255, 255],
        "the far half went down with the tip"
    );
    assert_eq!(at(95.0, 10.0)[3], 0, "and is no longer where it was drawn");
}
