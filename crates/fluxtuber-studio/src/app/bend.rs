//! Parts that bend along their length (`bend`), in the window as the overlay's bend.js draws
//! them: the picture is cut into segments from its pivot towards its far side, and each joint
//! is a damped spring. The window has no avatar moving under the part, so it shows the shape
//! the part settles into (its curl and its sag), and in the live preview its wag as well, at a
//! few steps of each swing. The swinging that follows the avatar's own moves is the overlay's.

mod warp;

pub use warp::bent;

use fluxtuber_format::manifest::Bend;

/// Steps of one wag the live preview shows; each is one more bent copy of the picture.
pub const WAG_STEPS: u8 = 12;
/// Longest physics step, in seconds, as bend.js's `STEP_MS`.
const STEP: f32 = 0.004;
/// Longest time a part is given to settle, in seconds.
const SETTLE: f32 = 20.0;
/// Swings run before the preview's wag is taken, so it has found its own rhythm.
const WARM_UP_SWINGS: u32 = 3;
/// Below these the chain counts as still, as bend.js's `STILL_SPEED` and `STILL_PUSH`.
const STILL_SPEED: f32 = 0.01;
const STILL_PUSH: f32 = 0.01;

/// Where the picture bends: from the pivot towards its farthest edge, in picture units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub width: f32,
    pub height: f32,
    pub pivot: (f32, f32),
    pub segments: usize,
    /// One step along the bending line, and one step across it (a quarter turn clockwise).
    pub along: (f32, f32),
    pub across_dir: (f32, f32),
    /// The angle of `along`, in radians.
    pub angle: f32,
    /// From the pivot to the far edge.
    pub length: f32,
    /// How far the picture reaches on either side of the line.
    pub across: (f32, f32),
    /// The box around the picture with room for the part to swing round its pivot: left, top,
    /// width and height.
    pub area: (f32, f32, f32, f32),
}

impl Shape {
    pub fn new(width: f32, height: f32, pivot: (f32, f32), segments: u8) -> Self {
        let (px, py) = pivot;
        let ways = [
            ((1.0, 0.0), width - px),
            ((-1.0, 0.0), px),
            ((0.0, 1.0), height - py),
            ((0.0, -1.0), py),
        ];
        // The first of the longest, as `reduce` with `>` picks it in bend.js.
        let ((dx, dy), length) = ways
            .into_iter()
            .reduce(|a, b| if b.1 > a.1 { b } else { a })
            .unwrap_or(((1.0, 0.0), width));
        let (ax, ay) = (-dy, dx);
        let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
        let across = corners.map(|(x, y)| (x - px) * ax + (y - py) * ay);
        let lo = across.iter().copied().fold(f32::INFINITY, f32::min);
        let hi = across.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let reach = length.hypot(lo.abs().max(hi.abs()));
        let (left, top) = ((px - reach).min(0.0), (py - reach).min(0.0));
        let (right, bottom) = ((px + reach).max(width), (py + reach).max(height));
        Self {
            width,
            height,
            pivot,
            segments: usize::from(segments.clamp(2, 16)),
            along: (dx, dy),
            across_dir: (ax, ay),
            angle: dy.atan2(dx),
            length,
            across: (lo, hi),
            area: (left, top, right - left, bottom - top),
        }
    }

    fn segment(&self) -> f32 {
        self.length / self.segments as f32
    }
}

/// Where the joints are, in picture units, with each segment's angle and how fast it turns.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub joints: Vec<(f32, f32)>,
    pub angles: Vec<f32>,
    speeds: Vec<f32>,
    still: bool,
}

fn wrap(a: f32) -> f32 {
    a.sin().atan2(a.cos())
}

/// A straight chain with each joint curled as at rest.
pub fn rest(shape: &Shape, bend: &Bend) -> Chain {
    let seg = shape.segment();
    let curl = bend.curl_deg.to_radians();
    let mut joints = vec![shape.pivot];
    let mut angles = Vec::with_capacity(shape.segments);
    let mut angle = shape.angle;
    for i in 0..shape.segments {
        angle += curl;
        let (x, y) = joints[i];
        joints.push((x + seg * angle.cos(), y + seg * angle.sin()));
        angles.push(angle);
    }
    Chain {
        speeds: vec![0.0; angles.len()],
        joints,
        angles,
        still: false,
    }
}

/// One physics step of `dt` seconds, as bend.js's `step` with the part standing still: `down`
/// is the angle of "down" in picture units, `seconds` drives the wag.
pub fn step(chain: &Chain, shape: &Shape, bend: &Bend, down: f32, seconds: f32, dt: f32) -> Chain {
    let k = (2.0 * std::f32::consts::PI * bend.stiffness.max(0.1) / 10.0).powi(2);
    let c = 2.0 * bend.damping.clamp(0.0, 1.0) * k.sqrt();
    let curl = bend.curl_deg.to_radians();
    let most = bend.max_deg.max(1.0).to_radians();
    let seg = shape.segment();
    let wag = bend.wag.map_or(0.0, |w| {
        let period = (w.period_ms.max(100)) as f32;
        w.deg.to_radians() * (2.0 * std::f32::consts::PI * seconds * 1000.0 / period).sin()
    });
    let mut before = shape.angle + wag;
    let mut turning = 0.0;
    let mut still = bend.wag.is_none_or(|w| w.deg == 0.0);
    let mut joints = vec![shape.pivot];
    let (mut angles, mut speeds) = (Vec::new(), Vec::new());
    for i in 0..shape.segments {
        let (px, py) = joints[i];
        let mut angle = chain.angles[i];
        let ideal = before + curl;
        let push = k * wrap(ideal - angle) + bend.gravity * k * wrap(down - angle).sin()
            - c * chain.speeds[i];
        let mut speed = chain.speeds[i] + push * dt;
        angle += speed * dt;
        let off = wrap(angle - ideal);
        if off.abs() > most {
            angle = ideal + off.signum() * most;
            if (speed - turning).signum() == off.signum() {
                speed = turning;
            }
        }
        if (speed - turning).abs() > STILL_SPEED || push.abs() > STILL_PUSH * k {
            still = false;
        }
        joints.push((px + seg * angle.cos(), py + seg * angle.sin()));
        angles.push(angle);
        speeds.push(speed);
        before = angle;
        turning = speed;
    }
    Chain {
        joints,
        angles,
        speeds,
        still,
    }
}

/// The shape the part comes to rest in when `down` is the angle of "down" in its picture: how
/// it curls and sags. Where it settles does not depend on how it swings, so it is let settle
/// without swinging.
pub fn settled(shape: &Shape, bend: &Bend, down: f32) -> Chain {
    let calm = Bend {
        damping: 1.0,
        wag: None,
        ..bend.clone()
    };
    let mut chain = rest(shape, &calm);
    let mut t = 0.0;
    while t < SETTLE && !chain.still {
        chain = step(&chain, shape, &calm, down, 0.0, STEP);
        t += STEP;
    }
    chain
}

/// The part at each of [`WAG_STEPS`] steps through one wag, once it has wagged for a while.
pub fn wagging(shape: &Shape, bend: &Bend, down: f32) -> Vec<Chain> {
    let Some(wag) = bend.wag.filter(|w| w.deg > 0.0) else {
        return vec![settled(shape, bend, down)];
    };
    let period = wag.period_ms.max(100) as f32 / 1000.0;
    let mut chain = settled(shape, bend, down);
    let mut t = 0.0;
    let mut shapes = Vec::with_capacity(usize::from(WAG_STEPS));
    for n in 0..usize::from(WAG_STEPS) {
        let until = period * (WARM_UP_SWINGS as f32 + n as f32 / f32::from(WAG_STEPS));
        while t + STEP / 2.0 < until {
            let dt = STEP.min(until - t);
            chain = step(&chain, shape, bend, down, t + dt, dt);
            t += dt;
        }
        shapes.push(chain.clone());
    }
    shapes
}

#[cfg(test)]
mod tests;
