//! Trims see-through edges off the pictures of a rig. Layers drawn over the whole canvas are
//! mostly empty, and the browser in OBS still has to hold and blend every empty pixel, so a
//! picture cut to what is drawn makes the same avatar lighter. The avatar looks exactly the
//! same: each trimmed part's pivot moves with the cut, so every pixel stays where it was.
//!
//! Left as they are: pictures that are not PNG, pictures shared with a part that is mirrored
//! (a mirror turns about the picture's centre, which the cut would move), pictures with a normal
//! map (the map would have to be cut the same), sprite sheets (a cut
//! would move the frames' borders), and pictures of parts
//! that an expression or a costume swaps for another picture (the other picture is drawn at
//! the same pivot and would move).

use std::collections::{BTreeMap, BTreeSet};

use fluxtuber_format::{AvatarArchive, AvatarBody, ImageKind};

use crate::drawn::{self, PIXEL};

/// A picture is trimmed only when the cut saves at least this share of its pixels.
const WORTH: f64 = 0.2;

/// What trimming did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Trimmed {
    /// Pictures cut.
    pub pictures: usize,
    /// Pixels of the cut pictures before and after.
    pub pixels_before: u64,
    pub pixels_after: u64,
}

/// Trims the rig's pictures in place and says what changed. Frames avatars are left alone.
pub fn trim_rig(archive: &mut AvatarArchive) -> Trimmed {
    let manifest = &archive.manifest;
    let AvatarBody::Rig(rig) = &manifest.avatar else {
        return Trimmed::default();
    };
    let swapped: BTreeSet<&str> = manifest
        .expressions
        .iter()
        .flat_map(|e| e.parts.keys())
        .chain(manifest.costumes.iter().flat_map(|c| c.parts.keys()))
        .map(String::as_str)
        .collect();
    // Pictures that must keep their size, because of one of the parts that use them.
    let keep: BTreeSet<&str> = rig
        .parts
        .iter()
        .filter(|p| {
            p.flip_x
                || p.flip_y
                || p.sheet.is_some()
                || p.normal_map.is_some()
                || swapped.contains(p.id.as_str())
        })
        .filter_map(|p| p.image.as_deref())
        .collect();
    let candidates: BTreeSet<String> = rig
        .parts
        .iter()
        .filter_map(|p| p.image.as_deref())
        .filter(|path| !keep.contains(path))
        .map(str::to_owned)
        .collect();

    let mut done = Trimmed::default();
    let mut shifts: BTreeMap<String, (f32, f32)> = BTreeMap::new();
    for path in candidates {
        let Some(bytes) = archive.images.get(&path) else {
            continue;
        };
        let Some((cut, left, top, before)) = cut(bytes) else {
            continue;
        };
        let after = u64::from(cut.width) * u64::from(cut.height);
        let Ok(png) = cut.png() else {
            continue;
        };
        done.pictures += 1;
        done.pixels_before += before;
        done.pixels_after += after;
        archive.images.insert(path.clone(), png);
        shifts.insert(path, (left as f32, top as f32));
    }
    if let AvatarBody::Rig(rig) = &mut archive.manifest.avatar {
        for part in &mut rig.parts {
            if let Some((dx, dy)) = part.image.as_ref().and_then(|p| shifts.get(p)) {
                part.pivot_x -= dx;
                part.pivot_y -= dy;
            }
        }
    }
    done
}

/// The drawn box of a PNG picture, where it starts and how many pixels the whole picture has;
/// `None` when the picture is not a PNG, is empty, or the cut would not save enough.
fn cut(bytes: &[u8]) -> Option<(drawn::Drawn, u32, u32, u64)> {
    if ImageKind::sniff(bytes) != Some(ImageKind::Png) {
        return None;
    }
    let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (w, h) = picture.dimensions();
    let before = u64::from(w) * u64::from(h);
    let rgba = picture.into_raw();
    debug_assert_eq!(rgba.len() as u64, before * PIXEL as u64);
    let cut = drawn::trim(rgba, w as usize, h as usize, 0, 0)?;
    let after = u64::from(cut.width) * u64::from(cut.height);
    if (after as f64) > (before as f64) * (1.0 - WORTH) {
        return None;
    }
    let (left, top) = (u32::try_from(cut.left).ok()?, u32::try_from(cut.top).ok()?);
    Some((cut, left, top, before))
}

#[cfg(test)]
mod tests;
