//! Shrinks a whole avatar to a smaller canvas, for example a 4K drawing to 1080p. Every
//! picture is scaled by the same factor and every distance in the manifest with it (where the
//! parts sit, their pivots, jump heights, sway, shaking and the hit points), so the avatar looks
//! the same on stream, only lighter for the browser in OBS and the graphics card.
//!
//! Only PNG pictures can be scaled; an avatar with a GIF or another picture is left alone,
//! because a picture that keeps its size would no longer fit the others.

use std::io::Cursor;

use fluxtuber_format::{AvatarArchive, AvatarBody, ImageKind, Manifest};
use image::imageops::FilterType;

/// What shrinking did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shrunk {
    /// Canvas size before and after.
    pub before: (u32, u32),
    pub after: (u32, u32),
    /// Pictures scaled.
    pub pictures: usize,
}

/// Why an avatar could not be shrunk.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ShrinkError {
    /// A picture is not a PNG, for example an animated GIF.
    #[error("picture {0:?} is not a PNG and can not be scaled")]
    NotPng(String),
    /// A picture could not be read or written again.
    #[error("picture {0:?} could not be scaled")]
    Broken(String),
    /// The new size is too small to draw anything.
    #[error("{0} pixels is too small for an avatar")]
    TooSmall(u32),
}

/// Smallest longest side an avatar can be shrunk to.
pub const MIN_SIDE: u32 = 64;

/// Shrinks the avatar so that the longer side of its canvas is `side` pixels. An avatar that
/// is already that small or smaller is left as it is, and so is nothing else: the result says
/// how many pictures changed.
pub fn shrink(archive: &mut AvatarArchive, side: u32) -> Result<Shrunk, ShrinkError> {
    if side < MIN_SIDE {
        return Err(ShrinkError::TooSmall(side));
    }
    let canvas = &archive.manifest.canvas;
    let before = (canvas.width, canvas.height);
    let longest = before.0.max(before.1);
    if longest <= side {
        return Ok(Shrunk {
            before,
            after: before,
            pictures: 0,
        });
    }
    let factor = side as f32 / longest as f32;
    let filter = if archive.manifest.effects.pixel_art {
        FilterType::Nearest
    } else {
        FilterType::Lanczos3
    };

    // Scale every picture first, so a picture that can not be scaled leaves the avatar as it is.
    let mut scaled = Vec::with_capacity(archive.images.len());
    for (path, bytes) in &archive.images {
        if ImageKind::sniff(bytes) != Some(ImageKind::Png) {
            return Err(ShrinkError::NotPng(path.clone()));
        }
        let png =
            scale_png(bytes, factor, filter).ok_or_else(|| ShrinkError::Broken(path.clone()))?;
        scaled.push((path.clone(), png));
    }
    let pictures = scaled.len();
    archive.images.extend(scaled);
    scale_manifest(&mut archive.manifest, factor);
    let canvas = &archive.manifest.canvas;
    Ok(Shrunk {
        before,
        after: (canvas.width, canvas.height),
        pictures,
    })
}

/// A size times the factor, never below one pixel.
fn times(size: u32, factor: f32) -> u32 {
    ((size as f32 * factor).round() as u32).max(1)
}

fn scale_png(bytes: &[u8], factor: f32, filter: FilterType) -> Option<Vec<u8>> {
    let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .into_rgba8();
    let (w, h) = picture.dimensions();
    let small = image::imageops::resize(&picture, times(w, factor), times(h, factor), filter);
    let mut out = Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Every distance of the manifest in canvas pixels, times the factor.
fn scale_manifest(m: &mut Manifest, factor: f32) {
    m.canvas.width = times(m.canvas.width, factor);
    m.canvas.height = times(m.canvas.height, factor);
    if let Some(b) = &mut m.effects.bounce_on_talk {
        b.height_px *= factor;
    }
    if let Some(s) = &mut m.effects.scream {
        s.shake_px *= factor;
    }
    if let Some(a) = &mut m.anchors {
        for p in [&mut a.head, &mut a.face, &mut a.body, &mut a.feet]
            .into_iter()
            .flatten()
        {
            p.x *= factor;
            p.y *= factor;
        }
        if let Some(r) = &mut a.hit_box {
            r.x *= factor;
            r.y *= factor;
            r.w *= factor;
            r.h *= factor;
        }
    }
    if let AvatarBody::Rig(rig) = &mut m.avatar {
        for part in &mut rig.parts {
            part.x *= factor;
            part.y *= factor;
            part.pivot_x *= factor;
            part.pivot_y *= factor;
            if let Some(h) = &mut part.hop {
                h.height_px *= factor;
            }
            if let Some(w) = &mut part.wobble {
                w.x_amp *= factor;
                w.y_amp *= factor;
            }
        }
    }
}

#[cfg(test)]
mod tests;
