//! Parts that bend along their length (`bend`), like a tail, hair or a rope: the picture is cut
//! into segments from its pivot towards its far side, and each joint is a damped spring, so the
//! part lags and swings when the avatar moves, sags under gravity and can wag on its own.

use serde::{Deserialize, Serialize};

/// How a part bends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// How many pieces the picture is cut into, from the pivot to the far side.
    #[serde(default = "segments")]
    pub segments: u8,
    /// How quickly each joint swings back, in tenths of a swing per second: 20 swings about
    /// twice a second.
    #[serde(default = "stiffness")]
    pub stiffness: f32,
    /// How quickly the swinging dies down: 0 swings on and on, 1 comes back without swinging
    /// past.
    #[serde(default = "damping")]
    pub damping: f32,
    /// How much it sags: 1 pulls each joint down as hard as it straightens, negative floats up.
    #[serde(default)]
    pub gravity: f32,
    /// The most one joint bends from the one before, in degrees.
    #[serde(default = "max_deg")]
    pub max_deg: f32,
    /// How much each joint bends at rest, in degrees, for a part drawn straight that should
    /// curl; negative curls the other way.
    #[serde(default)]
    pub curl_deg: f32,
    /// Swinging from side to side on its own, like a wagging tail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wag: Option<Wag>,
    /// The id of another part its far end is tied to, like a rope between two parts: the far
    /// end follows that part's pivot, and the part stretches when it is pulled farther than it
    /// is long. Older readers ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at: Option<String>,
}

/// A wag: the part's root swings `deg` degrees either way, once every `period_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Wag {
    #[serde(default)]
    pub deg: f32,
    #[serde(default = "wag_ms")]
    pub period_ms: u32,
}

/// Fewest and most pieces.
pub const BEND_SEGMENTS: std::ops::RangeInclusive<u8> = 2..=16;
/// Softest and stiffest.
pub const BEND_STIFFNESS: std::ops::RangeInclusive<f32> = 0.1..=100.0;
/// The most a joint may bend, and the most curl or wag, in degrees.
pub const MAX_BEND_DEG: f32 = 90.0;
/// Shortest and longest wag.
pub const WAG_MS: std::ops::RangeInclusive<u32> = 100..=10_000;

fn segments() -> u8 {
    6
}

fn stiffness() -> f32 {
    20.0
}

fn damping() -> f32 {
    0.5
}

fn max_deg() -> f32 {
    45.0
}

fn wag_ms() -> u32 {
    1_000
}

impl Default for Bend {
    fn default() -> Self {
        Self {
            segments: segments(),
            stiffness: stiffness(),
            damping: damping(),
            gravity: 0.0,
            max_deg: max_deg(),
            curl_deg: 0.0,
            wag: None,
            end_at: None,
        }
    }
}

impl Bend {
    /// Whether every number is in range.
    pub fn is_valid(&self) -> bool {
        let within = |n: f32, lo: f32, hi: f32| n.is_finite() && (lo..=hi).contains(&n);
        BEND_SEGMENTS.contains(&self.segments)
            && within(
                self.stiffness,
                *BEND_STIFFNESS.start(),
                *BEND_STIFFNESS.end(),
            )
            && within(self.damping, 0.0, 1.0)
            && within(self.gravity, -1.0, 1.0)
            && within(self.max_deg, 1.0, MAX_BEND_DEG)
            && within(self.curl_deg, -MAX_BEND_DEG / 2.0, MAX_BEND_DEG / 2.0)
            && self
                .wag
                .is_none_or(|w| within(w.deg, 0.0, MAX_BEND_DEG) && WAG_MS.contains(&w.period_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_out_of_range_are_refused() {
        assert!(Bend::default().is_valid());
        let read: Bend = serde_json::from_str("{}").expect("defaults");
        assert_eq!(read, Bend::default());
        for broken in [
            Bend {
                segments: 1,
                ..Bend::default()
            },
            Bend {
                stiffness: 0.0,
                ..Bend::default()
            },
            Bend {
                damping: 1.5,
                ..Bend::default()
            },
            Bend {
                gravity: f32::NAN,
                ..Bend::default()
            },
            Bend {
                max_deg: 120.0,
                ..Bend::default()
            },
            Bend {
                curl_deg: -50.0,
                ..Bend::default()
            },
            Bend {
                wag: Some(Wag {
                    deg: 10.0,
                    period_ms: 50,
                }),
                ..Bend::default()
            },
        ] {
            assert!(!broken.is_valid(), "{broken:?}");
        }
        let wagging: Bend =
            serde_json::from_str(r#"{"wag": {"deg": 20}}"#).expect("wag with its usual period");
        assert_eq!(
            wagging.wag,
            Some(Wag {
                deg: 20.0,
                period_ms: 1000
            })
        );
    }
}
