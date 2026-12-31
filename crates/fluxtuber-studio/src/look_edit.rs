//! Adding expressions and toggles to an avatar file and taking them out again (docs/FORMAT.md
//! "Expressions and toggles"). Like costumes, it works on the whole archive, so pictures and
//! the manifest always change together.

use std::collections::{BTreeMap, BTreeSet};

use fluxtuber_format::costume::{MAX_COSTUME_NAME, is_costume_name};
use fluxtuber_format::{AvatarArchive, AvatarBody, CostumeFrames, Expression, Toggle};

use crate::costume_edit::{CostumeError, NewCostume, STATES, store};

/// What one rig part does in a new expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PartRole {
    /// Shown as it always is.
    #[default]
    Keep,
    /// Hidden while the expression is on.
    Hide,
    /// Shown only while this expression (or another that shows it) is on.
    OnlyHere,
}

/// A short id from the shown name, unique among `taken`; `fallback` when the name has no
/// Latin letters or digits to keep.
fn unique_name(label: &str, fallback: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base: String = crate::effect_template::id_from_name(label)
        .chars()
        .take(MAX_COSTUME_NAME - 3)
        .collect();
    if !is_costume_name(&base) {
        base = fallback.into();
    }
    let mut name = base.clone();
    let mut number = 2;
    while taken(&name) {
        name = format!("{base}-{number}");
        number += 1;
    }
    name
}

fn checked(out: AvatarArchive, name: String) -> Result<(AvatarArchive, String), CostumeError> {
    out.manifest
        .validate()
        .map_err(|e| CostumeError::Format(e.to_string()))?;
    Ok((out, name))
}

/// Adds an expression from pictures (frames, part pictures) and part roles, and gives its
/// name. On any error the archive stays as it was.
pub fn add_expression(
    archive: &AvatarArchive,
    new: NewCostume,
    roles: &BTreeMap<String, PartRole>,
) -> Result<(AvatarArchive, String), CostumeError> {
    let label = new.label.trim();
    if label.is_empty() {
        return Err(CostumeError::NoName);
    }
    let rig = matches!(archive.manifest.avatar, AvatarBody::Rig(_));
    let pick = |role: PartRole| -> Vec<String> {
        roles
            .iter()
            .filter(|(_, r)| **r == role)
            .map(|(id, _)| id.clone())
            .collect()
    };
    let (hide, show) = if rig {
        (pick(PartRole::Hide), pick(PartRole::OnlyHere))
    } else {
        (Vec::new(), Vec::new())
    };
    let has_idle = new.frames[0].is_some();
    let changes_parts = !new.parts.is_empty() || !hide.is_empty() || !show.is_empty();
    if !has_idle && (!rig || !changes_parts) {
        return Err(CostumeError::NoPicture);
    }
    let mut out = archive.clone();
    let taken = |n: &str| out.manifest.expressions.iter().any(|e| e.name == n);
    let name = unique_name(label, "expression", taken);
    let mut paths: [Option<String>; 4] = Default::default();
    for (i, bytes) in new.frames.into_iter().enumerate() {
        if let Some(bytes) = bytes {
            let stem = format!("expression-{name}-{}", STATES[i]);
            paths[i] = Some(store(&mut out, &stem, bytes)?);
        }
    }
    let [idle, talk, blink, talk_blink] = paths;
    let frames = idle.map(|idle| CostumeFrames {
        idle,
        talk,
        blink,
        talk_blink,
    });
    let mut parts = BTreeMap::new();
    for (part, bytes) in new.parts {
        let path = store(&mut out, &format!("expression-{name}-{part}"), bytes)?;
        parts.insert(part, path);
    }
    out.manifest.expressions.push(Expression {
        name: name.clone(),
        label: Some(label.chars().take(60).collect()),
        frames,
        parts,
        show,
        hide,
        moves: BTreeMap::new(),
        light: None,
        light_off: false,
    });
    checked(out, name)
}

/// Adds a toggle that shows `parts` while it is on, and gives its name.
pub fn add_toggle(
    archive: &AvatarArchive,
    label: &str,
    parts: &BTreeSet<String>,
    on: bool,
    group: &str,
) -> Result<(AvatarArchive, String), CostumeError> {
    let label = label.trim();
    if label.is_empty() {
        return Err(CostumeError::NoName);
    }
    if parts.is_empty() {
        return Err(CostumeError::NoPicture);
    }
    let mut out = archive.clone();
    let taken = |n: &str| out.manifest.toggles.iter().any(|t| t.name == n);
    let name = unique_name(label, "toggle", taken);
    let group = group.trim();
    let group = (!group.is_empty()).then(|| unique_name(group, "group", |_| false));
    // A new toggle that starts on takes the place of the one of its group that did.
    if on && let Some(g) = &group {
        for t in &mut out.manifest.toggles {
            if t.group.as_ref() == Some(g) {
                t.on = false;
            }
        }
    }
    out.manifest.toggles.push(Toggle {
        name: name.clone(),
        label: Some(label.chars().take(60).collect()),
        parts: parts.iter().cloned().collect(),
        on,
        group,
    });
    checked(out, name)
}

/// Takes an expression out, with the pictures nothing else uses any more.
pub fn remove_expression(archive: &AvatarArchive, name: &str) -> AvatarArchive {
    let mut out = archive.clone();
    out.manifest.expressions.retain(|e| e.name != name);
    let used: BTreeSet<String> = out
        .manifest
        .image_paths()
        .into_iter()
        .map(str::to_owned)
        .collect();
    out.images.retain(|path, _| used.contains(path));
    out
}

/// Takes a toggle out; its parts then always show.
pub fn remove_toggle(archive: &AvatarArchive, name: &str) -> AvatarArchive {
    let mut out = archive.clone();
    out.manifest.toggles.retain(|t| t.name != name);
    out
}

#[cfg(test)]
#[path = "look_edit_tests.rs"]
mod tests;
