//! From the 66 points to what an avatar can do: eyes open or shut, the mouth open, and how the
//! head is turned.
//!
//! The points follow the usual 68-point layout with the two inner mouth corners left out: 0 to
//! 16 the jaw from the face's right to its left, 17 to 26 the brows, 27 to 35 the nose (30 its
//! tip), 36 to 41 the right eye, 42 to 47 the left eye, 48 to 59 the outer lips and 60 to 65 the
//! inner lips, upper first. «Right» is the face's own right, the left side of a camera picture.
//!
//! The head angles come from where the points sit in the picture, not from a 3D fit, so they
//! are rough; FluxTuber counts them from how the streamer sits when they sit straight anyway.

use crate::decode::{POINTS, Point};

/// What one face does in one picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// How open the right and left eye are, 0 (shut) to 1, against how open they have been.
    pub eyes: [f32; 2],
    /// How far the mouth is open, 0 to 1.
    pub mouth: f32,
    /// Head angles in degrees: down is a positive pitch, the face's left a positive yaw, and the
    /// head towards its left shoulder a positive roll.
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
    /// Where the eyes look, -1 to 1 towards the picture's right and down; `None` without the
    /// gaze model.
    pub gaze: Option<(f32, f32)>,
}

/// Each eye's openness is counted against the widest it has been lately. That widest value
/// shrinks by this share each picture, so a new person or new light is learnt in seconds.
const PEAK_FADE: f32 = 0.998;

/// An eye is never counted against less than this gap to width, so closed eyes from the very
/// first picture do not read as open.
const PEAK_FLOOR: f32 = 0.15;

/// Below this share of the widest, an eye counts as fully shut; it is fully open at
/// `SHUT_SHARE + OPEN_SPAN`.
const SHUT_SHARE: f32 = 0.2;
const OPEN_SPAN: f32 = 0.6;

/// Where the tip of the nose sits between the eyes and the chin when looking straight ahead,
/// as a share of that distance, and how much one share turns into the sine of the angle.
const NOSE_LEVEL: f32 = 0.4;
const NOSE_PITCH: f32 = 2.5;

fn mean(pts: &[Point; POINTS], which: &[usize]) -> (f32, f32) {
    let n = which.len() as f32;
    let (x, y) = which
        .iter()
        .fold((0.0, 0.0), |(x, y), &i| (x + pts[i].x, y + pts[i].y));
    (x / n, y / n)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// How far the lids are apart against the eye's width; about 0.3 open and under 0.1 shut.
fn eye_gap(
    pts: &[Point; POINTS],
    corners: [usize; 2],
    upper: [usize; 2],
    lower: [usize; 2],
) -> f32 {
    let width = distance(mean(pts, &corners[..1]), mean(pts, &corners[1..]));
    if width <= f32::EPSILON {
        return 0.0;
    }
    distance(mean(pts, &upper), mean(pts, &lower)) / width
}

/// The points turned around the middle of the eyes so that the eyes are level.
fn levelled(pts: &[Point; POINTS], roll: f32, around: (f32, f32)) -> [(f32, f32); POINTS] {
    let (s, c) = (-roll).sin_cos();
    let mut out = [(0.0, 0.0); POINTS];
    for (o, p) in out.iter_mut().zip(pts) {
        let (dx, dy) = (p.x - around.0, p.y - around.1);
        *o = (around.0 + dx * c - dy * s, around.1 + dx * s + dy * c);
    }
    out
}

fn sine_to_degrees(s: f32) -> f32 {
    s.clamp(-1.0, 1.0).asin().to_degrees()
}

/// Keeps what is learnt from one picture to the next.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    peaks: [f32; 2],
}

impl Reader {
    /// Forgets what was learnt, as for a new person.
    pub fn reset(&mut self) {
        self.peaks = [0.0; 2];
    }

    /// What the face with these points does.
    pub fn read(&mut self, pts: &[Point; POINTS]) -> Look {
        let gaps = [
            eye_gap(pts, [36, 39], [37, 38], [41, 40]),
            eye_gap(pts, [42, 45], [43, 44], [47, 46]),
        ];
        let mut eyes = [0.0; 2];
        for ((eye, gap), peak) in eyes.iter_mut().zip(gaps).zip(&mut self.peaks) {
            *peak = gap.max(*peak * PEAK_FADE).max(PEAK_FLOOR);
            *eye = ((gap / *peak - SHUT_SHARE) / OPEN_SPAN).clamp(0.0, 1.0);
        }

        let mouth_width = distance(mean(pts, &[48]), mean(pts, &[54]));
        let mouth_gap = distance(mean(pts, &[60, 61, 62]), mean(pts, &[63, 64, 65]));
        let mouth = if mouth_width > f32::EPSILON {
            (2.0 * mouth_gap / mouth_width).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let right = mean(pts, &[36, 37, 38, 39, 40, 41]);
        let left = mean(pts, &[42, 43, 44, 45, 46, 47]);
        // In the picture the face's left eye is on the right, so a level head gives 0.
        let roll_rad = (left.1 - right.1).atan2(left.0 - right.0);
        let middle = ((right.0 + left.0) / 2.0, (right.1 + left.1) / 2.0);
        let level = levelled(pts, roll_rad, middle);
        let (jaw_r, jaw_l, nose, chin) = (level[0], level[16], level[30], level[8]);
        let span = jaw_l.0 - jaw_r.0;
        let yaw = if span.abs() > f32::EPSILON {
            sine_to_degrees(2.0 * (nose.0 - jaw_r.0) / span - 1.0)
        } else {
            0.0
        };
        let drop = chin.1 - middle.1;
        let pitch = if drop.abs() > f32::EPSILON {
            sine_to_degrees(((nose.1 - middle.1) / drop - NOSE_LEVEL) * NOSE_PITCH)
        } else {
            0.0
        };
        Look {
            eyes,
            mouth,
            pitch,
            yaw,
            // Towards the face's left shoulder lowers the left eye, the one on the picture's right.
            roll: roll_rad.to_degrees(),
            gaze: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain front face in a 200 × 200 picture, eyes open and mouth shut.
    fn face() -> [Point; POINTS] {
        let mut p = [Point::default(); POINTS];
        let mut put = |i: usize, x: f32, y: f32| p[i] = Point { x, y, sure: 1.0 };
        for i in 0..17 {
            // The jaw from (40,80) round the chin (100,180) to (160,80).
            let t = i as f32 / 16.0 * std::f32::consts::PI;
            put(i, 100.0 - 60.0 * t.cos(), 80.0 + 100.0 * t.sin());
        }
        for (base, cx) in [(36, 75.0), (42, 125.0)] {
            put(base, cx - 15.0, 80.0);
            put(base + 1, cx - 5.0, 75.5);
            put(base + 2, cx + 5.0, 75.5);
            put(base + 3, cx + 15.0, 80.0);
            put(base + 4, cx + 5.0, 84.5);
            put(base + 5, cx - 5.0, 84.5);
        }
        // Nose tip 40 % of the way from the eyes to the chin.
        put(30, 100.0, 120.0);
        put(48, 80.0, 150.0);
        put(54, 120.0, 150.0);
        for i in 60..66 {
            put(i, 100.0, 150.0);
        }
        p
    }

    fn turn(p: &[Point; POINTS], deg: f32) -> [Point; POINTS] {
        let (s, c) = deg.to_radians().sin_cos();
        p.map(|q| {
            let (dx, dy) = (q.x - 100.0, q.y - 100.0);
            Point {
                x: 100.0 + dx * c - dy * s,
                y: 100.0 + dx * s + dy * c,
                sure: 1.0,
            }
        })
    }

    #[test]
    fn a_straight_face_looks_straight() {
        let look = Reader::default().read(&face());
        assert!(
            look.yaw.abs() < 0.5 && look.pitch.abs() < 0.5 && look.roll.abs() < 0.5,
            "{look:?}"
        );
        assert_eq!(look.eyes, [1.0, 1.0]);
        assert_eq!(look.mouth, 0.0);
    }

    #[test]
    fn shut_eyes_and_an_open_mouth_are_seen() {
        let mut r = Reader::default();
        r.read(&face());
        let mut p = face();
        for i in [37, 38, 41, 40, 43, 44, 47, 46] {
            p[i].y = 80.0;
        }
        for lower in &mut p[63..66] {
            lower.y = 165.0;
        }
        let look = r.read(&p);
        assert_eq!(look.eyes, [0.0, 0.0]);
        assert!((look.mouth - 0.75).abs() < 1e-4, "{look:?}");
    }

    #[test]
    fn eyes_are_counted_against_this_person() {
        // Narrow eyes, open as far as they go, read as open once learnt.
        let mut p = face();
        for i in [37, 38, 43, 44] {
            p[i].y = 77.6;
        }
        for i in [41, 40, 47, 46] {
            p[i].y = 82.4;
        }
        let look = Reader::default().read(&p);
        assert_eq!(look.eyes, [1.0, 1.0], "{look:?}");
    }

    #[test]
    fn tilting_the_head_rolls() {
        // Turning the picture clockwise lowers the face's left eye: towards the left shoulder.
        let look = Reader::default().read(&turn(&face(), 20.0));
        assert!((look.roll - 20.0).abs() < 0.1, "{look:?}");
        assert!(
            look.yaw.abs() < 0.5 && look.pitch.abs() < 0.5,
            "only the roll: {look:?}"
        );
    }

    #[test]
    fn the_nose_tells_turning_and_nodding() {
        let mut p = face();
        p[30].x = 130.0;
        let look = Reader::default().read(&p);
        assert!((look.yaw - 30.0).abs() < 0.5, "{look:?}");
        let mut p = face();
        p[30].y = 140.0;
        let look = Reader::default().read(&p);
        assert!(look.pitch > 20.0, "looking down: {look:?}");
    }

    #[test]
    fn a_collapsed_face_reads_as_nothing_moving() {
        let look = Reader::default().read(&[Point::default(); POINTS]);
        assert!(look.yaw.is_finite() && look.pitch.is_finite() && look.roll.is_finite());
        assert_eq!(look.mouth, 0.0);
    }
}
