//! One face from an OpenSeeFace UDP packet. Written from the packet layout the tracker's own
//! sender and reader use (OpenSeeFace, BSD-2-Clause); no OpenSeeFace code is used. Every value
//! is little-endian:
//!
//! | bytes | what |
//! |---|---|
//! | 8 | time (f64) |
//! | 4 | face id (i32) |
//! | 2 × 4 | picture width and height |
//! | 2 × 4 | right and left eye open, 0 (shut) to 1 |
//! | 1 | the 3D fit succeeded |
//! | 4 | 3D fit error |
//! | 4 × 4 | rotation as a quaternion |
//! | 3 × 4 | rotation as Euler angles, in degrees |
//! | 3 × 4 | translation |
//! | 68 × 4 | landmark confidence |
//! | 68 × 2 × 4 | landmarks, x before y, in the picture's pixels; the last two are the pupils |
//! | 70 × 3 × 4 | 3D points |
//! | 14 × 4 | features: `eye_l`, `eye_r`, six eyebrow values, four mouth corner values, `mouth_open`, `mouth_wide` |
//!
//! A packet holds one such block for each face seen.

/// Bytes of one face.
pub const FACE_BYTES: usize = 8
    + 4
    + 2 * 4
    + 2 * 4
    + 1
    + 4
    + 4 * 4
    + 3 * 4
    + 3 * 4
    + 4 * 68
    + 4 * 2 * 68
    + 4 * 3 * 70
    + 4 * 14;

/// Where the Euler angles start.
const EULER_AT: usize = 8 + 4 + 2 * 4 + 2 * 4 + 1 + 4 + 4 * 4;
/// Where the features start.
const FEATURES_AT: usize = FACE_BYTES - 4 * 14;
/// `mouth_open` among the features.
const MOUTH_OPEN: usize = 12;
/// Where the landmarks' confidence starts, and where the landmarks start.
const SURE_AT: usize = EULER_AT + 3 * 4 + 3 * 4;
const POINTS_AT: usize = SURE_AT + 4 * 68;
/// The corners of each eye, the one on the picture's left first, and its pupil: the face's
/// right eye, then its left.
const EYES: [(usize, usize, usize); 2] = [(36, 39, 66), (42, 45, 67)];
/// Below this the tracker itself takes a pupil as not seen.
const SURE_PUPIL: f32 = 0.2;
/// As in fluxtuber-face's gaze.rs, so the look is as strong from OpenSeeFace beside FluxTuber
/// as from FluxTuber's own tracking: how much wider and taller than half the distance of its
/// corners an eye counts, and how far the pupil moves before the look is full.
const WIDER: f32 = 1.4;
const TALLER: f32 = 1.2;
const FULL_LOOK: f32 = 0.5;

/// What FluxTuber reads of one face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    /// Right and left eye open, 0 to 1.
    pub eyes: [f32; 2],
    /// The tracker's Euler angles as sent.
    pub euler: [f32; 3],
    /// How far the mouth is open, about 0 to 1.
    pub mouth: f32,
    /// The 3D fit worked; without it the angles mean nothing.
    pub fitted: bool,
    /// Where the eyes look, -1 to 1 towards the picture's right and down: from where the
    /// pupils are between the corners of the eyes, when the tracker found them.
    pub gaze: Option<(f32, f32)>,
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The first face of a packet, or `None` for anything that is not a whole face with numbers
/// that make sense.
pub fn first_face(packet: &[u8]) -> Option<Seen> {
    let b = packet.get(..FACE_BYTES)?;
    let eyes = [f32_at(b, 20), f32_at(b, 24)];
    let euler = [
        f32_at(b, EULER_AT),
        f32_at(b, EULER_AT + 4),
        f32_at(b, EULER_AT + 8),
    ];
    let mouth = f32_at(b, FEATURES_AT + 4 * MOUTH_OPEN);
    let all = eyes.iter().chain(&euler).chain(std::iter::once(&mouth));
    if !all.into_iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(Seen {
        eyes,
        euler,
        mouth,
        fitted: b[28] == 1,
        gaze: gaze(b),
    })
}

/// Where the eyes look, from the pupils the tracker sends with the landmarks: `None` when it
/// was started without its gaze model or did not find them.
fn gaze(b: &[u8]) -> Option<(f32, f32)> {
    let point = |i: usize| {
        (
            f32_at(b, POINTS_AT + 8 * i),
            f32_at(b, POINTS_AT + 8 * i + 4),
        )
    };
    let mut sum = (0.0, 0.0);
    for (left, right, pupil) in EYES {
        if f32_at(b, SURE_AT + 4 * pupil) < SURE_PUPIL {
            return None;
        }
        let ((ax, ay), (bx, by), (px, py)) = (point(left), point(right), point(pupil));
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx.hypot(dy);
        if length.is_nan() || length <= 1.0 {
            return None;
        }
        let (ux, uy) = (dx / length, dy / length);
        let r = length / 2.0;
        let (cx, cy) = ((ax + bx) / 2.0 - px, (ay + by) / 2.0 - py);
        // Along the eye towards the picture's right, and square to it, down when level.
        sum.0 += -(cx * ux + cy * uy) / (r * WIDER);
        sum.1 += -(cx * -uy + cy * ux) / (r * TALLER);
    }
    let full = FULL_LOOK / WIDER;
    let (x, y) = (sum.0 / 2.0 / full, sum.1 / 2.0 / full);
    (x.is_finite() && y.is_finite()).then(|| (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0)))
}

#[cfg(test)]
pub(crate) fn packet(seen: &Seen) -> Vec<u8> {
    let mut b = vec![0u8; FACE_BYTES];
    let mut put = |at: usize, v: f32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put(20, seen.eyes[0]);
    put(24, seen.eyes[1]);
    for (i, v) in seen.euler.iter().enumerate() {
        put(EULER_AT + 4 * i, *v);
    }
    put(FEATURES_AT + 4 * MOUTH_OPEN, seen.mouth);
    b[28] = u8::from(seen.fitted);
    b
}

/// The same with the eyes' corners and pupils at these points of the picture, each pupil
/// as sure as `sure`.
#[cfg(test)]
pub(crate) fn with_eyes(seen: &Seen, eyes: [[(f32, f32); 3]; 2], sure: f32) -> Vec<u8> {
    let mut b = packet(seen);
    for ((left, right, pupil), points) in EYES.into_iter().zip(eyes) {
        for (i, (x, y)) in [left, right, pupil].into_iter().zip(points) {
            b[POINTS_AT + 8 * i..][..4].copy_from_slice(&x.to_le_bytes());
            b[POINTS_AT + 8 * i + 4..][..4].copy_from_slice(&y.to_le_bytes());
        }
        b[SURE_AT + 4 * pupil..][..4].copy_from_slice(&sure.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_1785_bytes_as_the_tracker_sends_it() {
        assert_eq!(FACE_BYTES, 1785);
        assert_eq!(EULER_AT, 49);
    }

    #[test]
    fn reads_the_eyes_the_angles_and_the_mouth() {
        let seen = Seen {
            eyes: [0.9, 0.1],
            euler: [-178.0, 12.5, 95.0],
            mouth: 0.6,
            fitted: true,
            gaze: None,
        };
        let mut bytes = packet(&seen);
        // A second face after the first changes nothing.
        bytes.extend(packet(&Seen { mouth: 0.0, ..seen }));
        assert_eq!(first_face(&bytes), Some(seen));
        assert_eq!(first_face(&bytes[..FACE_BYTES - 1]), None, "a cut face");
        let mut broken = packet(&seen);
        broken[20..24].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(first_face(&broken), None);
    }

    const LEVEL: [[(f32, f32); 3]; 2] = [
        [(100.0, 200.0), (140.0, 200.0), (120.0, 200.0)],
        [(180.0, 200.0), (220.0, 200.0), (200.0, 200.0)],
    ];

    fn look(eyes: [[(f32, f32); 3]; 2], sure: f32) -> Option<(f32, f32)> {
        let seen = Seen {
            eyes: [1.0, 1.0],
            euler: [0.0; 3],
            mouth: 0.0,
            fitted: true,
            gaze: None,
        };
        first_face(&with_eyes(&seen, eyes, sure)).and_then(|s| s.gaze)
    }

    #[test]
    fn the_look_comes_from_where_the_pupils_are_between_the_corners() {
        assert_eq!(look(LEVEL, 0.9), Some((0.0, 0.0)), "pupils in the middle");
        let mut right = LEVEL;
        // Half way to the corner on the picture's right is a full look that way.
        right[0][2].0 += 10.0;
        right[1][2].0 += 10.0;
        let (x, y) = look(right, 0.9).expect("look");
        assert!((x - 1.0).abs() < 1e-5 && y.abs() < 1e-5, "{x} {y}");
        let mut down = LEVEL;
        down[0][2].1 += 3.0;
        down[1][2].1 += 3.0;
        let (_, y) = look(down, 0.9).expect("look");
        assert!(y > 0.2 && y < 0.5, "a little down: {y}");
        assert_eq!(
            look(LEVEL, 0.0),
            None,
            "the tracker runs without its gaze model"
        );
        assert_eq!(look([[(0.0, 0.0); 3]; 2], 0.9), None, "no eyes found");
    }

    /// The look is as strong as from FluxTuber's own tracking for the same pupils.
    #[cfg(feature = "camera")]
    #[test]
    fn the_look_matches_fluxtubers_own_tracking() {
        use fluxtuber_face::decode::Point;
        use fluxtuber_face::gaze::{EyeCut, look as own_look};
        let pt = |(x, y): (f32, f32)| Point { x, y, sure: 1.0 };
        // A tilted head, the pupils up and to the side in the eyes' own cut-outs.
        let corners = [
            ((100.0, 210.0), (140.0, 200.0)),
            ((180.0, 190.0), (220.0, 180.0)),
        ];
        let (s, t) = (0.2, -0.15);
        let mut eyes = [[(0.0, 0.0); 3]; 2];
        for (eye, (a, b)) in eyes.iter_mut().zip(corners) {
            let cut = EyeCut::new(pt(a), pt(b), false).expect("cut");
            *eye = [a, b, cut.place(s, t)];
        }
        let (x, y) = look(eyes, 0.9).expect("look");
        let (ox, oy) = own_look([(s, t), (s, t)]);
        assert!(
            (x - ox).abs() < 1e-4 && (y - oy).abs() < 1e-4,
            "{x},{y} against {ox},{oy}"
        );
    }
}
