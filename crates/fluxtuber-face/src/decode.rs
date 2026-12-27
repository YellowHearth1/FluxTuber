//! Reading what the two models give back.
//!
//! The face model gives a 56 × 56 map of how sure it is that a face's middle is there, a map of
//! how large that face is, and the first map once more after a max-pool: a spot that keeps its
//! value through the pool is a peak. The landmark model gives, for each of the 66 points, a
//! 28 × 28 map of how sure it is and two maps of the offset inside each cell, squashed with a
//! logistic curve.

use tract_onnx::prelude::tract_ndarray::ArrayView4;

use crate::frame::Rect;

/// How many points the landmark models find.
pub const POINTS: usize = 66;

/// The side of the face model's maps.
const FACE_MAP: usize = 56;
/// The side of the landmark model's maps.
const POINT_MAP: usize = 28;
/// The side of the square both models take.
const INPUT: f32 = 224.0;

/// A face found in the picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    /// How sure the model is, 0 to 1.
    pub sure: f32,
    pub rect: Rect,
}

/// The faces that the face model is at least `min` sure of, surest first, at most `max`.
/// `width` and `height` are the picture's.
pub fn faces(
    heat: ArrayView4<'_, f32>,
    pooled: ArrayView4<'_, f32>,
    min: f32,
    max: usize,
    width: f32,
    height: f32,
) -> Vec<Found> {
    let mut found = Vec::new();
    if heat.shape() != [1, 2, FACE_MAP, FACE_MAP] || pooled.shape()[2..] != [FACE_MAP, FACE_MAP] {
        return found;
    }
    let (sx, sy) = (width / INPUT, height / INPUT);
    for y in 0..FACE_MAP {
        for x in 0..FACE_MAP {
            let sure = heat[[0, 0, y, x]];
            // A NaN is never a face.
            if sure.is_nan() || sure < min || sure != pooled[[0, 0, y, x]] {
                continue;
            }
            // The radius map counts in halves of the square.
            let r = heat[[0, 1, y, x]] * INPUT / 2.0;
            let (cx, cy) = (x as f32 * 4.0, y as f32 * 4.0);
            found.push(Found {
                sure,
                rect: Rect {
                    x: (cx - r) * sx,
                    y: (cy - r) * sy,
                    w: 2.0 * r * sx,
                    h: 2.0 * r * sy,
                },
            });
        }
    }
    found.sort_by(|a, b| b.sure.total_cmp(&a.sure));
    found.truncate(max);
    found
}

/// One point on the face, in the picture's pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    /// How sure the model is of this point, 0 to 1.
    pub sure: f32,
}

/// Undoes the logistic squash of an offset.
fn unsquash(p: f32) -> f32 {
    let p = p.clamp(1e-7, 1.0 - 1e-7);
    (p / (1.0 - p)).ln() / 16.0
}

/// The 66 points of a face from the landmark model's output for the square cut from `from`,
/// and how sure the model is of them on average. `None` when the output has the wrong shape.
pub fn points(out: ArrayView4<'_, f32>, from: Rect) -> Option<([Point; POINTS], f32)> {
    if out.shape() != [1, 3 * POINTS, POINT_MAP, POINT_MAP] {
        return None;
    }
    let cells = (POINT_MAP - 1) as f32;
    let (sx, sy) = (from.w / INPUT, from.h / INPUT);
    let mut pts = [Point::default(); POINTS];
    let mut total = 0.0;
    for (k, pt) in pts.iter_mut().enumerate() {
        let (mut best, mut row, mut col) = (f32::MIN, 0, 0);
        for r in 0..POINT_MAP {
            for c in 0..POINT_MAP {
                let v = out[[0, k, r, c]];
                if v > best {
                    (best, row, col) = (v, r, c);
                }
            }
        }
        let along_rows = (INPUT - 1.0) * unsquash(out[[0, POINTS + k, row, col]]);
        let along_cols = (INPUT - 1.0) * unsquash(out[[0, 2 * POINTS + k, row, col]]);
        let y = from.y + sy * ((INPUT - 1.0) * row as f32 / cells + along_rows);
        let x = from.x + sx * ((INPUT - 1.0) * col as f32 / cells + along_cols);
        *pt = if x.is_finite() && y.is_finite() {
            Point { x, y, sure: best }
        } else {
            Point::default()
        };
        total += pt.sure;
    }
    Some((pts, total / POINTS as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tract_onnx::prelude::tract_ndarray::Array4;

    #[test]
    fn faces_are_the_peaks_above_the_bar() {
        let mut heat = Array4::<f32>::zeros((1, 2, 56, 56));
        heat[[0, 0, 28, 14]] = 0.9;
        heat[[0, 1, 28, 14]] = 0.25;
        heat[[0, 0, 10, 40]] = 0.7;
        heat[[0, 1, 10, 40]] = 0.1;
        // Next to the first peak but lower, so not a peak after the pool.
        heat[[0, 0, 28, 15]] = 0.8;
        heat[[0, 0, 50, 50]] = 0.3;
        let mut pooled = heat.clone();
        pooled[[0, 0, 28, 15]] = 0.9;
        let found = faces(heat.view(), pooled.view(), 0.6, 4, 448.0, 224.0);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].sure, 0.9);
        // Centre 56,112 in the square, radius 28: the picture is twice as wide.
        let r = found[0].rect;
        assert_eq!((r.x, r.y, r.w, r.h), (56.0, 84.0, 112.0, 56.0));
        assert_eq!(
            faces(heat.view(), pooled.view(), 0.6, 1, 448.0, 224.0).len(),
            1
        );
    }

    #[test]
    fn a_wrong_shape_finds_nothing() {
        let heat = Array4::<f32>::zeros((1, 2, 28, 28));
        assert!(faces(heat.view(), heat.view(), 0.0, 4, 1.0, 1.0).is_empty());
        let out = Array4::<f32>::zeros((1, 66, 28, 28));
        assert!(
            points(
                out.view(),
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0
                }
            )
            .is_none()
        );
    }

    #[test]
    fn points_come_from_the_surest_cell_and_its_offsets() {
        let mut out = Array4::<f32>::zeros((1, 198, 28, 28));
        // Offsets of one half are no offset at all.
        for v in out.iter_mut().skip(66 * 28 * 28) {
            *v = 0.5;
        }
        for k in 0..66 {
            out[[0, k, 27, 0]] = 0.8;
        }
        out[[0, 0, 27, 0]] = 0.0;
        out[[0, 0, 0, 27]] = 0.6;
        let from = Rect {
            x: 100.0,
            y: 50.0,
            w: 448.0,
            h: 224.0,
        };
        let Some((pts, sure)) = points(out.view(), from) else {
            panic!("shape")
        };
        // Row 27 is the bottom: 223 of 224 in the square, scaled by the cut-out's height.
        assert!((pts[1].y - (50.0 + 223.0)).abs() < 1e-3, "{:?}", pts[1]);
        assert!((pts[1].x - 100.0).abs() < 1e-3);
        assert!(
            (pts[0].x - (100.0 + 2.0 * 223.0)).abs() < 1e-3,
            "{:?}",
            pts[0]
        );
        assert!((pts[0].y - 50.0).abs() < 1e-3);
        assert!((sure - (0.6 + 65.0 * 0.8) / 66.0).abs() < 1e-5);
    }
}
