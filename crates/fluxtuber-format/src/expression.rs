//! Expressions and toggles: the two optional manifest fields a streamer switches by hand, by a
//! key or by a reward (docs/PLAN-PNGTUBER.md Stage B, docs/FORMAT.md "Expressions and toggles").
//!
//! An expression is a mood of the whole avatar (angry, sad, sleepy): other pictures for a
//! frames avatar, or picture swaps, parts shown or hidden and parts moved for a rig. One is on at a time,
//! and none means the avatar as drawn. A toggle is an extra a rig can wear on its own
//! (glasses, a hat): its parts show only while it is on. Toggles and expressions are
//! independent, and keys or rewards that switch them live in the streamer's settings, never
//! in the file.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::costume::{CostumeFrames, MAX_COSTUME_LABEL, is_costume_name};
use crate::error::{FormatError, Result};
use crate::manifest::AvatarBody;

/// Most expressions in one avatar.
pub const MAX_EXPRESSIONS: usize = 32;
/// Most toggles in one avatar.
pub const MAX_TOGGLES: usize = 32;
/// Most parts one expression or toggle may list.
pub const MAX_LISTED_PARTS: usize = 128;
/// The furthest a mood moves a part, in pixels of the space the part is placed in.
pub const MAX_NUDGE_PX: f32 = 20_000.0;
/// The most a mood turns a part, either way.
pub const MAX_NUDGE_DEG: f32 = 360.0;

/// How a mood moves one part of a rig, on top of where the part is placed: an arm raised, a
/// head tilted. Its children move with it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Nudge {
    /// Pixels to the right, in the space the part's own `x` is given in.
    #[serde(default)]
    pub dx: f32,
    /// Pixels down, in the same space.
    #[serde(default)]
    pub dy: f32,
    /// Degrees clockwise, added to the part's own turn.
    #[serde(default)]
    pub turn_deg: f32,
}

impl Nudge {
    /// Whether every number is in range.
    pub fn is_valid(&self) -> bool {
        [self.dx, self.dy, self.turn_deg]
            .iter()
            .all(|v| v.is_finite())
            && self.dx.abs() <= MAX_NUDGE_PX
            && self.dy.abs() <= MAX_NUDGE_PX
            && self.turn_deg.abs() <= MAX_NUDGE_DEG
    }
}

/// One mood of the avatar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Expression {
    /// What keys, rewards and the program call it: like a costume name, `a-z`, `0-9`, `-`, `_`.
    pub name: String,
    /// Name shown in the program, for example "Злість". Optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Frames avatars: the pictures of this mood. Required for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<CostumeFrames>,
    /// Rigs: part id → picture drawn instead of the part's own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, String>,
    /// Rigs: parts that appear only in this mood (and in other moods that list them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub show: Vec<String>,
    /// Rigs: parts hidden while this mood is on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    /// Rigs: part id → how far this mood moves and turns it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub moves: BTreeMap<String, Nudge>,
    /// Rigs: the light while this mood is on, instead of the avatar's (`effects.light`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<crate::manifest::Light>,
    /// Rigs: no light at all while this mood is on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub light_off: bool,
}

/// An extra a rig wears on its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Toggle {
    /// Same rules as an expression name; unique among toggles.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The parts that show only while the toggle is on.
    pub parts: Vec<String>,
    /// On when the avatar first appears.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
    /// Toggles in one group take turns: switching one on switches the others off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

fn bad(msg: String) -> Result<()> {
    Err(FormatError::InvalidValue(msg))
}

fn check_label(what: &str, name: &str, label: Option<&String>) -> Result<()> {
    match label {
        Some(l) if l.trim().is_empty() || l.chars().count() > MAX_COSTUME_LABEL => {
            bad(format!("{what} {name:?} has an empty or too long label"))
        }
        _ => Ok(()),
    }
}

/// Checks a list of part ids: known, not repeated, not too many.
fn check_parts<'a>(
    what: &str,
    name: &str,
    ids: impl IntoIterator<Item = &'a String>,
    known: &HashSet<&str>,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !known.contains(id.as_str()) {
            return bad(format!("{what} {name:?} names unknown part {id:?}"));
        }
        if !seen.insert(id.as_str()) {
            return bad(format!("{what} {name:?} lists part {id:?} twice"));
        }
    }
    if seen.len() > MAX_LISTED_PARTS {
        return bad(format!(
            "{what} {name:?} lists more than {MAX_LISTED_PARTS} parts"
        ));
    }
    Ok(())
}

fn check_name(what: &str, name: &str, names: &mut BTreeSet<String>) -> Result<()> {
    if !is_costume_name(name) {
        return bad(format!(
            "{what} name {name:?} must be 1 to 32 of a-z, 0-9, - and _"
        ));
    }
    if !names.insert(name.to_owned()) {
        return bad(format!("{what} {name:?} is listed twice"));
    }
    Ok(())
}

/// Checks the expressions and toggles against the avatar they belong to.
pub fn validate(expressions: &[Expression], toggles: &[Toggle], avatar: &AvatarBody) -> Result<()> {
    if expressions.len() > MAX_EXPRESSIONS {
        return bad(format!("more than {MAX_EXPRESSIONS} expressions"));
    }
    if toggles.len() > MAX_TOGGLES {
        return bad(format!("more than {MAX_TOGGLES} toggles"));
    }
    let known: HashSet<&str> = match avatar {
        AvatarBody::Rig(rig) => rig.parts.iter().map(|p| p.id.as_str()).collect(),
        AvatarBody::Frames(_) => HashSet::new(),
    };
    let rig = matches!(avatar, AvatarBody::Rig(_));
    let mut names = BTreeSet::new();
    for e in expressions {
        let name = e.name.as_str();
        check_name("expression", name, &mut names)?;
        check_label("expression", name, e.label.as_ref())?;
        let lit = e.light.is_some() || e.light_off;
        let rig_bits = !e.parts.is_empty()
            || !e.show.is_empty()
            || !e.hide.is_empty()
            || !e.moves.is_empty()
            || lit;
        if !rig && rig_bits {
            return bad(format!(
                "expression {name:?}: parts, show, hide, moves and light are only for rigs"
            ));
        }
        if e.light.as_ref().is_some_and(|l| !l.is_valid()) || (e.light.is_some() && e.light_off) {
            return bad(format!(
                "expression {name:?} has a broken light, or both a light and light_off"
            ));
        }
        if !rig && e.frames.is_none() {
            return bad(format!("expression {name:?} needs frames"));
        }
        if rig && e.frames.is_none() && !rig_bits {
            return bad(format!(
                "expression {name:?} needs frames, parts, show, hide, moves or a light"
            ));
        }
        check_parts("expression", name, e.parts.keys(), &known)?;
        check_parts("expression", name, &e.show, &known)?;
        check_parts("expression", name, &e.hide, &known)?;
        check_parts("expression", name, e.moves.keys(), &known)?;
        if let Some((id, _)) = e.moves.iter().find(|(_, n)| !n.is_valid()) {
            return bad(format!(
                "expression {name:?} moves part {id:?} too far or by a number that is not one"
            ));
        }
        if let Some(id) = e.show.iter().find(|id| e.hide.contains(id)) {
            return bad(format!(
                "expression {name:?} both shows and hides part {id:?}"
            ));
        }
    }
    let mut names = BTreeSet::new();
    for t in toggles {
        let name = t.name.as_str();
        check_name("toggle", name, &mut names)?;
        check_label("toggle", name, t.label.as_ref())?;
        if !rig {
            return bad(format!("toggle {name:?}: toggles are only for rigs"));
        }
        if t.parts.is_empty() {
            return bad(format!("toggle {name:?} needs at least one part"));
        }
        check_parts("toggle", name, &t.parts, &known)?;
        if let Some(group) = &t.group
            && !is_costume_name(group)
        {
            return bad(format!(
                "toggle {name:?}: group {group:?} must be 1 to 32 of a-z, 0-9, - and _"
            ));
        }
    }
    // Two toggles of one group that start on would fight over which one stays.
    let mut groups_on = BTreeSet::new();
    for t in toggles.iter().filter(|t| t.on) {
        if let Some(group) = &t.group
            && !groups_on.insert(group.as_str())
        {
            return bad(format!("more than one toggle of group {group:?} starts on"));
        }
    }
    Ok(())
}

/// Every picture path the expressions refer to.
pub fn expression_paths(expressions: &[Expression]) -> impl Iterator<Item = &str> {
    expressions.iter().flat_map(|e| {
        e.frames
            .iter()
            .flat_map(CostumeFrames::paths)
            .chain(e.parts.values().map(String::as_str))
    })
}

/// What a rig shows right now: which parts are hidden and which pictures are swapped, from
/// the expression that is on (if any) and the toggles that are on. The overlay and the studio
/// preview both follow these rules; the overlay's copy lives in `assets/expressions.js`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shown {
    /// Parts not drawn, with their children.
    pub hidden: BTreeSet<String>,
    /// Part id → picture drawn instead of the part's own.
    pub swaps: BTreeMap<String, String>,
    /// Part id → how far the mood moves it.
    pub moves: BTreeMap<String, Nudge>,
}

/// Works out [`Shown`] for a rig. `expression` is the name of the one that is on, if any;
/// unknown names count as none. `toggles_on` are the names of the toggles that are on.
pub fn shown(
    expressions: &[Expression],
    toggles: &[Toggle],
    expression: Option<&str>,
    toggles_on: &BTreeSet<String>,
) -> Shown {
    let active = expression.and_then(|name| expressions.iter().find(|e| e.name == name));
    let mut out = Shown::default();
    // Parts some mood shows appear only in the moods that show them.
    for e in expressions {
        for id in &e.show {
            if !active.is_some_and(|a| a.show.contains(id)) {
                out.hidden.insert(id.clone());
            }
        }
    }
    if let Some(a) = active {
        out.hidden.extend(a.hide.iter().cloned());
        out.swaps = a.parts.clone();
        out.moves = a.moves.clone();
    }
    // A toggle's parts appear only while it is on.
    for t in toggles {
        if !toggles_on.contains(&t.name) {
            out.hidden.extend(t.parts.iter().cloned());
        }
    }
    // A toggle that is on shows its parts even when an off toggle lists them too; only the
    // mood's own `hide` wins over it.
    for t in toggles.iter().filter(|t| toggles_on.contains(&t.name)) {
        for id in &t.parts {
            if !active.is_some_and(|a| a.hide.contains(id)) {
                out.hidden.remove(id);
            }
        }
    }
    out
}

/// The toggles that are on when the avatar first appears.
pub fn toggles_at_start(toggles: &[Toggle]) -> BTreeSet<String> {
    toggles
        .iter()
        .filter(|t| t.on)
        .map(|t| t.name.clone())
        .collect()
}

/// Switches a toggle and returns the new set: on goes off, off goes on and switches off the
/// rest of its group. Unknown names change nothing.
pub fn flip(toggles: &[Toggle], on: &BTreeSet<String>, name: &str) -> BTreeSet<String> {
    let Some(toggle) = toggles.iter().find(|t| t.name == name) else {
        return on.clone();
    };
    let mut next = on.clone();
    if next.remove(name) {
        return next;
    }
    if let Some(group) = &toggle.group {
        for other in toggles.iter().filter(|t| t.group.as_ref() == Some(group)) {
            next.remove(&other.name);
        }
    }
    next.insert(name.to_owned());
    next
}

#[cfg(test)]
#[path = "expression_tests.rs"]
mod tests;
