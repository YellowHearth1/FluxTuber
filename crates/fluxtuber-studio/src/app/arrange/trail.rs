//! Parts that trail behind (`drag`) in the live preview of «Розставити частини»: on every tick
//! each trailing part moves towards where the preview puts it, as the overlay's `motion.js`
//! does, and the board draws it, and everything hanging from it, that far behind.

use std::collections::HashMap;

use fluxtuber_format::manifest::follow;

use super::Arrange;
use crate::avatar_pose::{self, Placed};

/// A trailing part this close to where it belongs, in canvas pixels, is put there (as in the
/// overlay), so the preview can slow its clock again.
const SETTLED_PX: f32 = 0.2;

/// Where a trailing part is drawn in the live preview.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Trail {
    /// Where it is, with the avatar's jump and shake, in canvas pixels.
    at: (f32, f32),
    /// The preview's clock when it was last moved.
    ms: u32,
    /// How far it is from where it belongs: `at` minus where the preview puts it.
    pub(super) lag: (f32, f32),
}

impl Arrange {
    /// Moves every trailing part a step towards where the preview puts it now. The jump and
    /// the shake are counted in, as they move the whole avatar in the overlay.
    pub(super) fn follow_trails(&mut self) {
        if !self.preview {
            self.trails.clear();
            return;
        }
        let by_id = avatar_pose::index(&self.parts);
        let clock = Some(self.clock());
        let lift = self.lift_now();
        let (shake_x, shake_y) = self.shake_now();
        let mut next = HashMap::new();
        for part in &self.parts {
            let Some(drag) = part.drag else { continue };
            let chain = avatar_pose::chain(part, &by_id);
            let w = avatar_pose::world_at(part, &by_id, clock);
            let stays = chain.iter().any(|p| p.ignore_bounce);
            let target = (
                w.x + shake_x,
                w.y + shake_y - if stays { 0.0 } else { lift },
            );
            let trail = match self.trails.get(&part.id) {
                Some(old) => {
                    let dt = self.clock_ms.saturating_sub(old.ms) as f32;
                    let at = follow(old.at, target, dt, drag.follow_ms);
                    let lag = (at.0 - target.0, at.1 - target.1);
                    if lag.0.abs() + lag.1.abs() < SETTLED_PX {
                        Trail {
                            at: target,
                            ms: self.clock_ms,
                            lag: (0.0, 0.0),
                        }
                    } else {
                        Trail {
                            at,
                            ms: self.clock_ms,
                            lag,
                        }
                    }
                }
                None => Trail {
                    at: target,
                    ms: self.clock_ms,
                    lag: (0.0, 0.0),
                },
            };
            next.insert(part.id.clone(), trail);
        }
        self.trails = next;
    }

    /// Whether some part is still catching up, so the preview needs a fast clock.
    pub(super) fn trailing(&self) -> bool {
        self.trails.values().any(|t| t.lag != (0.0, 0.0))
    }

    /// Draws trailing parts, and the parts hanging from them, as far behind as they are and
    /// turned as far, and stretches the trailing pictures themselves. (The overlay also swings
    /// the hanging parts round the turn; the preview only turns them.)
    pub(super) fn place_trails(&self, placed: &mut [Placed]) {
        if self.trails.is_empty() {
            return;
        }
        let by_id = avatar_pose::index(&self.parts);
        for p in placed {
            let Some(part) = by_id.get(p.id.as_str()) else {
                continue;
            };
            for link in avatar_pose::chain(part, &by_id) {
                if let (Some(t), Some(drag)) = (self.trails.get(&link.id), link.drag) {
                    p.x += t.lag.0;
                    p.y += t.lag.1;
                    p.angle_deg += drag.turn_at(t.lag);
                }
            }
            if let (Some(drag), Some(t)) = (part.drag, self.trails.get(&part.id)) {
                let k = drag.stretch_at(t.lag.0.hypot(t.lag.1));
                p.stretch.0 *= 1.0 - k / 2.0;
                p.stretch.1 *= 1.0 + k;
            }
        }
    }
}
