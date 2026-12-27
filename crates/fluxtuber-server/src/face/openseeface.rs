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
//! | 68 × 2 × 4 | landmarks |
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
    /// Where the eyes look, -1 to 1 towards the picture's right and down; only FluxTuber's own
    /// tracking with the gaze model knows it.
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
        gaze: None,
    })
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
}
