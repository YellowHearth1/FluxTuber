//! Avatar costumes and hit points: the two optional manifest fields that redeem effects use
//! (docs/effects/SPEC.md §8, docs/FORMAT.md "Costumes and hit points").
//!
//! A costume is a named other look of the avatar. An effect asks for it by name, so every
//! friend can wear their own drawn version of the same costume. Hit points tell effects where
//! the head, the face and the rest are, instead of guessing from the drawn box.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{FormatError, Result};
use crate::manifest::{AvatarBody, Canvas};

/// Most costumes in one avatar.
pub const MAX_COSTUMES: usize = 16;

/// Longest costume name. Names are short ids that effects refer to, like `frog`.
pub const MAX_COSTUME_NAME: usize = 32;

/// Longest name shown for a costume in the program.
pub const MAX_COSTUME_LABEL: usize = 60;

/// One other look of the avatar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Costume {
    /// What effects call it: lower-case letters, digits, `-` and `_`.
    pub name: String,
    /// Name shown in the program, for example "Жабка". Optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Whole pictures that replace the avatar while the costume is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<CostumeFrames>,
    /// For rigs: pictures that replace some parts, by part id. The other parts stay.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
}

/// Pictures of a costume for each state. Missing ones fall back to `idle` or `talk`, the way
/// avatar frames do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostumeFrames {
    pub idle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk_blink: Option<String>,
}

impl CostumeFrames {
    /// Every picture path, in state order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        [
            Some(&self.idle),
            self.talk.as_ref(),
            self.blink.as_ref(),
            self.talk_blink.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
    }
}

/// A point on the canvas, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

/// A rectangle on the canvas, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Where effects aim. Every field is optional; the overlay guesses the missing ones from the
/// drawn box.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Anchors {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feet: Option<Point>,
    /// The part of the canvas that has the drawing: throws miss outside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_box: Option<Rect>,
}

impl Anchors {
    /// Nothing is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The named points, in the order the program lists them.
    pub fn points(&self) -> [(&'static str, Option<Point>); 4] {
        [
            ("head", self.head),
            ("face", self.face),
            ("body", self.body),
            ("feet", self.feet),
        ]
    }

    /// Checks that every point and the box lie on the canvas.
    pub fn validate(&self, canvas: Canvas) -> Result<()> {
        let (w, h) = (canvas.width as f32, canvas.height as f32);
        let inside = |x: f32, y: f32| {
            x.is_finite() && y.is_finite() && (0.0..=w).contains(&x) && (0.0..=h).contains(&y)
        };
        for (name, point) in self.points() {
            if let Some(p) = point
                && !inside(p.x, p.y)
            {
                return bad(format!("anchors.{name} is outside the canvas"));
            }
        }
        if let Some(r) = self.hit_box
            && (!inside(r.x, r.y) || r.w <= 0.0 || r.h <= 0.0 || !inside(r.x + r.w, r.y + r.h))
        {
            return bad("anchors.hit_box must be a non-empty box on the canvas".into());
        }
        Ok(())
    }
}

fn bad(msg: String) -> Result<()> {
    Err(FormatError::InvalidValue(msg))
}

/// Whether a costume name is a short id effects can refer to.
pub fn is_costume_name(name: &str) -> bool {
    (1..=MAX_COSTUME_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Checks the costume list against the avatar it belongs to.
pub fn validate_costumes(costumes: &[Costume], avatar: &AvatarBody) -> Result<()> {
    if costumes.len() > MAX_COSTUMES {
        return bad(format!("more than {MAX_COSTUMES} costumes"));
    }
    let part_ids: HashSet<&str> = match avatar {
        AvatarBody::Rig(rig) => rig.parts.iter().map(|p| p.id.as_str()).collect(),
        AvatarBody::Frames(_) => HashSet::new(),
    };
    let mut names = BTreeSet::new();
    for costume in costumes {
        let name = &costume.name;
        if !is_costume_name(name) {
            return bad(format!(
                "costume name {name:?} must be 1 to {MAX_COSTUME_NAME} of a-z, 0-9, - and _"
            ));
        }
        if !names.insert(name.as_str()) {
            return bad(format!("costume {name:?} is listed twice"));
        }
        if let Some(label) = &costume.label
            && (label.trim().is_empty() || label.chars().count() > MAX_COSTUME_LABEL)
        {
            return bad(format!("costume {name:?} has an empty or too long label"));
        }
        match avatar {
            AvatarBody::Frames(_) if costume.frames.is_none() => {
                return bad(format!("costume {name:?} needs frames"));
            }
            AvatarBody::Frames(_) if !costume.parts.is_empty() => {
                return bad(format!("costume {name:?}: parts are only for rigs"));
            }
            AvatarBody::Rig(_) if costume.frames.is_none() && costume.parts.is_empty() => {
                return bad(format!("costume {name:?} needs frames or parts"));
            }
            _ => {}
        }
        if let Some(id) = costume
            .parts
            .keys()
            .find(|id| !part_ids.contains(id.as_str()))
        {
            return bad(format!("costume {name:?} names unknown part {id:?}"));
        }
    }
    Ok(())
}

/// Every picture path the costumes refer to.
pub fn costume_paths(costumes: &[Costume]) -> impl Iterator<Item = &str> {
    costumes.iter().flat_map(|c| {
        c.frames
            .iter()
            .flat_map(CostumeFrames::paths)
            .chain(c.parts.values().map(String::as_str))
    })
}

#[cfg(test)]
mod tests;
