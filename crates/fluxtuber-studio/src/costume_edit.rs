//! Adding costumes to an avatar file and taking them out again (docs/FORMAT.md `costumes`).
//! Works on the whole archive, so the pictures and the manifest always change together.

use fluxtuber_format::costume::{MAX_COSTUME_NAME, MAX_COSTUMES, is_costume_name};
use fluxtuber_format::{AvatarArchive, AvatarBody, Costume, CostumeFrames, ImageKind};

/// The four pictures a costume may have, in this order.
pub const STATES: [&str; 4] = ["idle", "talk", "blink", "talk_blink"];

/// Why a costume could not be added; `code()` names it for the window's texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CostumeError {
    /// Every avatar may have at most [`MAX_COSTUMES`].
    TooMany,
    /// A name is needed.
    NoName,
    /// Frame avatars need at least the silent picture; rigs need it or a part picture.
    NoPicture,
    /// A file is not a PNG, GIF or WebP picture.
    NotAPicture,
    /// The avatar file refused the change, with its own words.
    Format(String),
}

impl CostumeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooMany => "too_many_costumes",
            Self::NoName => "no_costume_name",
            Self::NoPicture => "no_costume_picture",
            Self::NotAPicture => "not_a_picture",
            Self::Format(_) => "bad_avatar_file",
        }
    }
}

impl std::fmt::Display for CostumeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format(detail) => f.write_str(detail),
            other => f.write_str(other.code()),
        }
    }
}

/// A costume to add: the name shown in the program, pictures by state, and for rigs the
/// pictures of parts it replaces.
#[derive(Debug, Clone, Default)]
pub struct NewCostume {
    pub label: String,
    pub frames: [Option<Vec<u8>>; 4],
    pub parts: Vec<(String, Vec<u8>)>,
}

/// A costume name from the shown name: Latin letters, digits and dashes, unique in the file.
pub fn name_for(label: &str, archive: &AvatarArchive) -> String {
    let mut base: String = crate::effect_template::id_from_name(label)
        .chars()
        .take(MAX_COSTUME_NAME - 3)
        .collect();
    if !is_costume_name(&base) {
        base = "costume".into();
    }
    let taken = |n: &str| archive.manifest.costumes.iter().any(|c| c.name == n);
    let mut name = base.clone();
    let mut number = 2;
    while taken(&name) {
        name = format!("{base}-{number}");
        number += 1;
    }
    name
}

fn extension(bytes: &[u8]) -> Result<&'static str, CostumeError> {
    match ImageKind::sniff(bytes) {
        Some(ImageKind::Png) => Ok("png"),
        Some(ImageKind::Gif) => Ok("gif"),
        Some(ImageKind::Webp) => Ok("webp"),
        None => Err(CostumeError::NotAPicture),
    }
}

/// Puts a picture into the archive under a new path and gives the path.
pub(crate) fn store(
    archive: &mut AvatarArchive,
    stem: &str,
    bytes: Vec<u8>,
) -> Result<String, CostumeError> {
    let ext = extension(&bytes)?;
    let mut path = format!("images/{stem}.{ext}");
    let mut number = 2;
    while archive.images.contains_key(&path) {
        path = format!("images/{stem}-{number}.{ext}");
        number += 1;
    }
    archive.images.insert(path.clone(), bytes);
    Ok(path)
}

/// Adds a costume and gives its name. On any error the archive stays as it was.
pub fn add(
    archive: &AvatarArchive,
    new: NewCostume,
) -> Result<(AvatarArchive, String), CostumeError> {
    if archive.manifest.costumes.len() >= MAX_COSTUMES {
        return Err(CostumeError::TooMany);
    }
    let label = new.label.trim();
    if label.is_empty() {
        return Err(CostumeError::NoName);
    }
    let rig = matches!(archive.manifest.avatar, AvatarBody::Rig(_));
    let has_idle = new.frames[0].is_some();
    if !has_idle && (!rig || new.parts.is_empty()) {
        return Err(CostumeError::NoPicture);
    }
    let mut out = archive.clone();
    let name = name_for(label, &out);
    let mut paths: [Option<String>; 4] = Default::default();
    for (i, bytes) in new.frames.into_iter().enumerate() {
        if let Some(bytes) = bytes {
            paths[i] = Some(store(
                &mut out,
                &format!("costume-{name}-{}", STATES[i]),
                bytes,
            )?);
        }
    }
    let [idle, talk, blink, talk_blink] = paths;
    let frames = idle.map(|idle| CostumeFrames {
        idle,
        talk,
        blink,
        talk_blink,
    });
    let mut parts = std::collections::BTreeMap::new();
    for (part, bytes) in new.parts {
        let path = store(&mut out, &format!("costume-{name}-{part}"), bytes)?;
        parts.insert(part, path);
    }
    out.manifest.costumes.push(Costume {
        name: name.clone(),
        label: Some(label.chars().take(60).collect()),
        frames,
        parts,
    });
    out.manifest
        .validate()
        .map_err(|e| CostumeError::Format(e.to_string()))?;
    Ok((out, name))
}

/// Takes a costume out, with the pictures nothing else uses any more.
pub fn remove(archive: &AvatarArchive, name: &str) -> AvatarArchive {
    let mut out = archive.clone();
    out.manifest.costumes.retain(|c| c.name != name);
    let used: std::collections::BTreeSet<String> = out
        .manifest
        .image_paths()
        .into_iter()
        .map(str::to_owned)
        .collect();
    out.images.retain(|path, _| used.contains(path));
    out
}

#[cfg(test)]
mod tests;
