//! Plain checks on a placed avatar, shown under the canvas so an artist sees at once what
//! still needs a picture or a fix (docs/editor/ASSEMBLY-EDITOR.md, stage A3).

use std::collections::HashMap;

use fluxtuber_format::{Part, Visibility};

use crate::avatar_pose;

/// Something the artist may want to fix. Names are the parts' own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No part shows only while talking, so the mouth never moves.
    NoMouth,
    /// No part shows only while blinking, so the eyes never close.
    NoBlink,
    /// The part's picture could not be read.
    Unreadable(String),
    /// The whole picture of the part lies outside the canvas.
    OffCanvas(String),
    /// A part that spins, breathes or squashes does it about a point outside its own picture,
    /// so it circles or drifts. Swaying only moves the part, so it does not count.
    PivotOutside(String),
    /// The part's picture is larger than [`BIG_SIDE`] and than the canvas on a side: width and
    /// height in pixels.
    Huge(String, u32, u32),
}

/// Longest picture side that needs no warning on a small canvas. The browser in OBS keeps every
/// picture whole in memory, four bytes a pixel, and more than this is rarely seen on a stream.
/// A bigger canvas (4K, 8K) is the artist's choice, so pictures up to its size are fine too.
pub const BIG_SIDE: f32 = 2048.0;

fn name(part: &Part) -> String {
    if part.name.trim().is_empty() {
        part.id.clone()
    } else {
        part.name.clone()
    }
}

/// What to tell the artist. `sizes` are the picture sizes that could be read, by path.
pub fn problems(
    parts: &[Part],
    sizes: &HashMap<String, (f32, f32)>,
    canvas: (f32, f32),
) -> Vec<Problem> {
    let mut found = Vec::new();
    if !parts.iter().any(|p| p.mouth == Visibility::Open) {
        found.push(Problem::NoMouth);
    }
    if !parts.iter().any(|p| p.eyes == Visibility::Closed) {
        found.push(Problem::NoBlink);
    }
    let by_id = avatar_pose::index(parts);
    for part in parts {
        let Some(image) = &part.image else {
            continue;
        };
        let Some(&(w, h)) = sizes.get(image) else {
            found.push(Problem::Unreadable(name(part)));
            continue;
        };
        let limit = BIG_SIDE.max(canvas.0).max(canvas.1);
        if w > limit || h > limit {
            found.push(Problem::Huge(name(part), w as u32, h as u32));
        }
        let world = avatar_pose::world(part, &by_id);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
            .map(|(x, y)| world.apply(x - part.pivot_x, y - part.pivot_y));
        let (min_x, max_x) = span(corners.iter().map(|c| c.0));
        let (min_y, max_y) = span(corners.iter().map(|c| c.1));
        if max_x <= 0.0 || max_y <= 0.0 || min_x >= canvas.0 || min_y >= canvas.1 {
            found.push(Problem::OffCanvas(name(part)));
        }
        let inside = (0.0..=w).contains(&part.pivot_x) && (0.0..=h).contains(&part.pivot_y);
        let turns = part.spin.is_some()
            || part.breathe.is_some()
            || part.hop.is_some_and(|h| h.squash > 0.0);
        if turns && !inside {
            found.push(Problem::PivotOutside(name(part)));
        }
    }
    found
}

fn span(values: impl Iterator<Item = f32>) -> (f32, f32) {
    values.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    })
}
