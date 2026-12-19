//! Where every picture of an avatar sits at rest (silent, eyes open, microphone and sound on),
//! the same way the overlay places them, so the window can draw the avatar on a canvas.
//! Wobble and bounce are left out: a pose to place points on should stand still.

use std::collections::HashMap;

use fluxtuber_format::{AvatarBody, Manifest, Part, Visibility};

/// One picture of the resting avatar.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Picture path in the avatar file.
    pub image: String,
    /// Where the part's pivot sits on the canvas, in canvas pixels.
    pub x: f32,
    pub y: f32,
    /// Clockwise rotation in degrees and uniform scale, both about the pivot.
    pub angle_deg: f32,
    pub scale: f32,
    /// The pivot inside the picture, in picture pixels.
    pub pivot_x: f32,
    pub pivot_y: f32,
}

/// The pictures shown at rest, bottom first.
pub fn rest(manifest: &Manifest) -> Vec<Placed> {
    match &manifest.avatar {
        AvatarBody::Frames(frames) => vec![Placed {
            image: frames.idle.clone(),
            x: 0.0,
            y: 0.0,
            angle_deg: 0.0,
            scale: 1.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
        }],
        AvatarBody::Rig(rig) => {
            let by_id: HashMap<&str, &Part> =
                rig.parts.iter().map(|p| (p.id.as_str(), p)).collect();
            let mut parts: Vec<&Part> = rig.parts.iter().filter(|p| p.image.is_some()).collect();
            // A stable sort keeps file order among parts with the same z, as the overlay does.
            parts.sort_by_key(|p| p.z);
            parts
                .into_iter()
                .filter_map(|part| placed(part, &by_id))
                .collect()
        }
    }
}

/// Shown while silent, eyes open, microphone and sound on.
fn at_rest(part: &Part) -> bool {
    part.mouth != Visibility::Open
        && part.eyes != Visibility::Closed
        && part.mic != Visibility::Closed
        && part.sound != Visibility::Closed
}

fn placed(part: &Part, by_id: &HashMap<&str, &Part>) -> Option<Placed> {
    // The chain from the root down to the part; a broken chain (validated files have none)
    // stops at the part.
    let mut chain = vec![part];
    let mut current = part;
    while let Some(parent) = current.parent.as_deref().and_then(|id| by_id.get(id)) {
        if chain.len() > by_id.len() {
            break;
        }
        chain.push(parent);
        current = parent;
    }
    chain.reverse();
    if !chain.iter().all(|p| at_rest(p)) {
        return None;
    }
    let (mut x, mut y, mut angle, mut scale) = (0.0_f32, 0.0_f32, 0.0_f32, 1.0_f32);
    for p in &chain {
        let (sin, cos) = angle.to_radians().sin_cos();
        x += scale * (p.x * cos - p.y * sin);
        y += scale * (p.x * sin + p.y * cos);
        angle += p.rotation_deg;
        scale *= p.scale;
    }
    Some(Placed {
        image: part.image.clone()?,
        x,
        y,
        angle_deg: angle,
        scale,
        pivot_x: part.pivot_x,
        pivot_y: part.pivot_y,
    })
}

#[cfg(test)]
mod tests;
