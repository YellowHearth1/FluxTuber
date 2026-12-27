//! From one face seen to what the overlays are told, whichever tracker saw it.

use std::sync::Arc;
use std::time::Instant;

use super::openseeface::Seen;
use super::{EYE_SHUT, GAP, LookAt, MOUTH_OPEN, Pose, SMOOTH, Settings, lock, pose};
use crate::http::AppState;

/// What the overlays are told about one face.
#[derive(Debug, Clone, PartialEq)]
pub struct Follow {
    /// Both eyes shut; `None` when the eyes do not follow.
    pub eyes_shut: Option<bool>,
    /// The mouth is open; `None` when the mouth does not follow.
    pub mouth_open: Option<bool>,
    /// Lean sideways and up or down, -1 to 1, and tilt in degrees.
    pub x: f32,
    pub y: f32,
    pub tilt: f32,
    /// Where the eyes look, -1 to 1 each way, for parts with a «погляд»; `None` unless they
    /// follow the eyes.
    pub look: Option<(f32, f32)>,
}

/// What the avatar does for one face seen, with the angles already smoothed.
pub fn follow(settings: &Settings, seen: &Seen, pose: Pose) -> Follow {
    let (x, y, tilt) = if seen.fitted {
        pose::lean(
            pose.from(settings.straight),
            settings.strength,
            settings.mirror,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    Follow {
        eyes_shut: settings
            .eyes
            .then(|| seen.eyes.iter().all(|e| *e < EYE_SHUT)),
        mouth_open: settings.mouth.then_some(seen.mouth > MOUTH_OPEN),
        x,
        y,
        tilt,
        look: (settings.look == LookAt::Eyes)
            .then_some(seen.gaze)
            .flatten()
            .map(|(x, y)| (if settings.mirror { -x } else { x }, y)),
    }
}

/// Smooths the angles and tells the overlays, from one face seen to the next.
#[derive(Debug, Default)]
pub struct Follower {
    smooth: Option<Pose>,
    /// The eyes' look, smoothed the same way, as the pupils jump a little between pictures.
    look: Option<(f32, f32)>,
    sent: Option<(Instant, Follow)>,
}

impl Follower {
    /// One more face seen of `person`.
    pub fn seen(&mut self, state: &Arc<AppState>, person: &str, seen: &Seen) {
        let raw = Pose::of_tracker(seen.euler);
        let now = Instant::now();
        *lock(&state.face.last) = Some((now, raw));
        let pose = match self.smooth {
            Some(old) if seen.fitted => old.towards(raw, SMOOTH),
            _ => raw,
        };
        self.smooth = Some(pose);
        // Read each time, so «Сиджу прямо» counts at once without listening anew.
        let mut next = follow(&state.face.settings(), seen, pose);
        next.look = next.look.map(|(x, y)| match self.look {
            Some((ox, oy)) => (ox + (x - ox) * SMOOTH, oy + (y - oy) * SMOOTH),
            None => (x, y),
        });
        self.look = next.look;
        // The eyes and the mouth go at once; leaning waits for its turn.
        let due = match &self.sent {
            None => true,
            Some((at, last)) => {
                last.eyes_shut != next.eyes_shut
                    || last.mouth_open != next.mouth_open
                    || (now.duration_since(*at) >= GAP && *last != next)
            }
        };
        if due {
            state.hub.face(person, &next);
            self.sent = Some((now, next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyes_and_mouth_follow_only_when_chosen() {
        let seen = Seen {
            eyes: [0.1, 0.2],
            euler: [180.0, 0.0, 90.0],
            mouth: 0.6,
            fitted: true,
            gaze: Some((0.5, -0.25)),
        };
        let pose = Pose::of_tracker(seen.euler);
        let plain = follow(&Settings::default(), &seen, pose);
        assert_eq!(plain.eyes_shut, Some(true));
        assert_eq!(
            plain.mouth_open, None,
            "the mouth follows the voice unless chosen"
        );
        let quiet = Settings {
            eyes: false,
            mouth: true,
            ..Settings::default()
        };
        let both = follow(&quiet, &seen, pose);
        assert_eq!((both.eyes_shut, both.mouth_open), (None, Some(true)));
        let one_open = Seen {
            eyes: [0.1, 0.9],
            ..seen
        };
        assert_eq!(
            follow(&Settings::default(), &one_open, pose).eyes_shut,
            Some(false),
            "a wink is not a blink"
        );
        assert_eq!(plain.look, None, "parts follow the head unless chosen");
        let eyes = Settings {
            look: LookAt::Eyes,
            ..Settings::default()
        };
        assert_eq!(
            follow(&eyes, &seen, pose).look,
            Some((-0.5, -0.25)),
            "mirrored"
        );
        let plain_eyes = Settings {
            mirror: false,
            ..eyes
        };
        assert_eq!(follow(&plain_eyes, &seen, pose).look, Some((0.5, -0.25)));
    }

    #[test]
    fn a_face_without_its_3d_fit_does_not_lean() {
        let seen = Seen {
            eyes: [1.0, 1.0],
            euler: [150.0, 40.0, 120.0],
            mouth: 0.0,
            fitted: false,
            gaze: None,
        };
        let f = follow(&Settings::default(), &seen, Pose::of_tracker(seen.euler));
        assert_eq!((f.x, f.y, f.tilt), (0.0, 0.0, 0.0));
    }
}
