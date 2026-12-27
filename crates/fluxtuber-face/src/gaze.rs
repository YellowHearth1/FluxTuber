//! Where the eyes look, from OpenSeeFace's gaze model.
//!
//! Each eye is cut out square along the line of its two corners, a little wider than the eye,
//! and scaled to 32 × 32; the left eye is mirrored so that both look like a right eye, as the
//! model was trained. The model gives an 8 × 8 map of how sure it is that the pupil is there and
//! two maps of the offset inside each cell, squashed with a logistic curve. Like OpenSeeFace,
//! the picture goes in with its columns first.

use tract_onnx::prelude::tract_ndarray::{Array4, ArrayView4};
use tract_onnx::prelude::{IntoTensor, Tensor};

use crate::decode::Point;
use crate::frame::Frame;

/// The side of the square the gaze model takes.
pub const SIDE: usize = 32;
/// The side of its maps.
const MAP: usize = 8;

/// How much wider and taller than half the distance of its corners an eye is cut out.
const WIDER: f32 = 1.4;
const TALLER: f32 = 1.2;

/// How far the pupil may move from the middle before the look is full, as a share of the way to
/// a corner. Not yet checked with a real camera.
const FULL_LOOK: f32 = 0.5;

/// Where an eye was cut out, to put the pupil back into the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeCut {
    /// The middle of the eye.
    pub centre: (f32, f32),
    /// The direction from the corner on the picture's left to the other, as a unit vector.
    pub along: (f32, f32),
    /// Half the width and height of the cut-out, in the picture's pixels.
    pub half: (f32, f32),
    /// Mirrored, as the left eye is.
    pub mirrored: bool,
}

impl EyeCut {
    /// The cut-out for an eye with these corners, the one on the picture's left first.
    pub fn new(left: Point, right: Point, mirrored: bool) -> Option<Self> {
        let (dx, dy) = (right.x - left.x, right.y - left.y);
        let length = dx.hypot(dy);
        if length.is_nan() || length <= 1.0 {
            return None;
        }
        let r = length / 2.0;
        Some(Self {
            centre: ((left.x + right.x) / 2.0, (left.y + right.y) / 2.0),
            along: (dx / length, dy / length),
            half: (r * WIDER, r * TALLER),
            mirrored,
        })
    }

    /// A place in the cut-out, -1 to 1 each way (across before mirroring), in the picture.
    pub fn place(&self, s: f32, t: f32) -> (f32, f32) {
        let s = if self.mirrored { -s } else { s };
        let (ux, uy) = self.along;
        // Square to `along` and pointing down the picture when the eye is level.
        let (vx, vy) = (-uy, ux);
        let (a, b) = (s * self.half.0, t * self.half.1);
        (
            self.centre.0 + ux * a + vx * b,
            self.centre.1 + uy * a + vy * b,
        )
    }

    /// The eye as the model takes it: 1 × 3 × 32 × 32, columns before rows.
    pub fn square(&self, frame: &Frame) -> Tensor {
        let mut t = Array4::<f32>::zeros((1, 3, SIDE, SIDE));
        for col in 0..SIDE {
            for row in 0..SIDE {
                let s = (col as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
                let v = (row as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
                let (x, y) = self.place(s, v);
                let rgb = frame.sample(x, y);
                for c in 0..3 {
                    t[[0, c, col, row]] = rgb[c];
                }
            }
        }
        t.into_tensor()
    }
}

fn unsquash(p: f32) -> f32 {
    let p = p.clamp(1e-7, 1.0 - 1e-7);
    (p / (1.0 - p)).ln() / 8.0
}

/// Where the pupil is in the cut-out, -1 to 1 each way across and down the eye as the picture
/// shows it, and how sure the model is. `None` when the output has the wrong shape.
pub fn pupil(out: ArrayView4<'_, f32>, cut: &EyeCut) -> Option<((f32, f32), f32)> {
    if out.shape() != [1, 3, MAP, MAP] {
        return None;
    }
    let (mut best, mut cx, mut cy) = (f32::MIN, 0, 0);
    for x in 0..MAP {
        for y in 0..MAP {
            let v = out[[0, 0, x, y]];
            if v > best {
                (best, cx, cy) = (v, x, y);
            }
        }
    }
    let side = SIDE as f32;
    let px = side * cx as f32 / MAP as f32 + side * unsquash(out[[0, 1, cx, cy]]);
    let py = side * cy as f32 / MAP as f32 + side * unsquash(out[[0, 2, cx, cy]]);
    let mut s = px / side * 2.0 - 1.0;
    if cut.mirrored {
        s = -s;
    }
    let t = py / side * 2.0 - 1.0;
    (s.is_finite() && t.is_finite()).then_some(((s, t), best))
}

/// The look of both eyes from where their pupils are: -1 to 1 towards the picture's right and
/// down, full when a pupil is half way to a corner.
pub fn look(pupils: [(f32, f32); 2]) -> (f32, f32) {
    let corner = 1.0 / WIDER;
    let mean = |f: fn(&(f32, f32)) -> f32| pupils.iter().map(f).sum::<f32>() / 2.0;
    let x = mean(|p| p.0) / (corner * FULL_LOOK);
    let y = mean(|p| p.1) / (corner * FULL_LOOK);
    (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f32, y: f32) -> Point {
        Point { x, y, sure: 1.0 }
    }

    #[test]
    fn a_level_eye_is_cut_around_its_corners() {
        let Some(cut) = EyeCut::new(pt(10.0, 20.0), pt(30.0, 20.0), false) else {
            panic!("cut")
        };
        assert_eq!(cut.centre, (20.0, 20.0));
        assert_eq!(cut.half, (14.0, 12.0));
        assert_eq!(cut.place(-1.0, -1.0), (6.0, 8.0));
        assert_eq!(cut.place(1.0, 1.0), (34.0, 32.0));
        let Some(mirror) = EyeCut::new(pt(10.0, 20.0), pt(30.0, 20.0), true) else {
            panic!("cut")
        };
        assert_eq!(mirror.place(-1.0, 1.0), (34.0, 32.0));
        assert!(EyeCut::new(pt(5.0, 5.0), pt(5.0, 5.5), false).is_none());
    }

    #[test]
    fn a_turned_eye_is_cut_along_its_line() {
        // Corners going down to the right at 90°: «down the eye» is then to the picture's left.
        let Some(cut) = EyeCut::new(pt(0.0, 0.0), pt(0.0, 20.0), false) else {
            panic!("cut")
        };
        let (x, y) = cut.place(0.0, 1.0);
        assert!(
            (x + 12.0).abs() < 1e-4 && (y - 10.0).abs() < 1e-4,
            "{x} {y}"
        );
    }

    #[test]
    fn the_pupil_comes_from_the_surest_cell_and_is_mirrored_back() {
        let mut out = Array4::<f32>::zeros((1, 3, 8, 8));
        for v in out.iter_mut().skip(64) {
            *v = 0.5;
        }
        // Column 6, row 4: right of the middle, at the middle's height.
        out[[0, 0, 6, 4]] = 0.9;
        let Some(cut) = EyeCut::new(pt(0.0, 0.0), pt(20.0, 0.0), false) else {
            panic!("cut")
        };
        let Some(((s, t), sure)) = pupil(out.view(), &cut) else {
            panic!("shape")
        };
        assert!(
            (s - 0.5).abs() < 1e-5 && t.abs() < 1e-5 && sure == 0.9,
            "{s} {t}"
        );
        let mirrored = EyeCut {
            mirrored: true,
            ..cut
        };
        let Some(((s, _), _)) = pupil(out.view(), &mirrored) else {
            panic!("shape")
        };
        assert!((s + 0.5).abs() < 1e-5);
        assert!(pupil(Array4::<f32>::zeros((1, 3, 4, 4)).view(), &cut).is_none());
    }

    #[test]
    fn looks_are_full_half_way_to_a_corner() {
        let half_way = 0.5 / WIDER;
        assert_eq!(look([(half_way, 0.0), (half_way, 0.0)]), (1.0, 0.0));
        assert_eq!(look([(0.0, 0.0), (0.0, 0.0)]), (0.0, 0.0));
        let (x, y) = look([(-half_way / 2.0, 0.9), (-half_way / 2.0, 0.9)]);
        assert!((x + 0.5).abs() < 1e-5 && y == 1.0);
    }
}
