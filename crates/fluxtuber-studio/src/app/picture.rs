//! Avatar pictures decoded for a canvas: a shrunk copy to draw and a small map of where the
//! picture is see-through, so a click on an empty corner of a part does not pick it.

use std::sync::OnceLock;

use iced::widget::image::Handle;

/// Longest side a picture is decoded to. The canvas shows the avatar at a few hundred pixels,
/// so bigger copies would only cost memory.
const DECODE_SIDE: u32 = 1024;
/// Longest side of the see-through map.
const MASK_SIDE: u32 = 256;
/// Alpha above which a pixel counts as drawn.
const SOLID: u8 = 24;

/// A decoded picture and the size it has in the avatar file.
#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: Handle,
    pub width: f32,
    pub height: f32,
    mask: Mask,
    /// Mirrored copies, made the first time a part is drawn that way: left to right, upside
    /// down, and both. The canvas cannot mirror a picture while drawing it, so the pixels are.
    mirrored: [OnceLock<Handle>; 3],
}

/// Which pixels are drawn, on a coarse grid.
#[derive(Debug, Clone, Default)]
struct Mask {
    width: u32,
    height: u32,
    solid: Vec<bool>,
}

impl Picture {
    /// The picture to draw for a part mirrored this way.
    pub fn drawn(&self, flip_x: bool, flip_y: bool) -> &Handle {
        let slot = match (flip_x, flip_y) {
            (false, false) => return &self.handle,
            (true, false) => 0,
            (false, true) => 1,
            (true, true) => 2,
        };
        self.mirrored.get(slot).map_or(&self.handle, |m| {
            m.get_or_init(|| mirror(&self.handle, flip_x, flip_y))
        })
    }

    /// Whether a part showing this picture, mirrored this way, is drawn at this point.
    pub fn solid_at_mirrored(&self, x: f32, y: f32, flip_x: bool, flip_y: bool) -> bool {
        let x = if flip_x { self.width - x } else { x };
        let y = if flip_y { self.height - y } else { y };
        self.solid_at(x, y)
    }

    /// Whether the picture is drawn at this point, in picture pixels.
    pub fn solid_at(&self, x: f32, y: f32) -> bool {
        if !(0.0..self.width).contains(&x) || !(0.0..self.height).contains(&y) {
            return false;
        }
        let m = &self.mask;
        if m.solid.is_empty() {
            return true;
        }
        let mx = ((x / self.width) * m.width as f32) as u32;
        let my = ((y / self.height) * m.height as f32) as u32;
        let i = my.min(m.height - 1) * m.width + mx.min(m.width - 1);
        m.solid.get(i as usize).copied().unwrap_or(false)
    }
}

/// The first frame of a picture, shrunk to [`DECODE_SIDE`], with its size in the file.
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    let picture = image::load_from_memory(bytes).ok()?;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let small = if picture.width() > DECODE_SIDE || picture.height() > DECODE_SIDE {
        picture.thumbnail(DECODE_SIDE, DECODE_SIDE)
    } else {
        picture
    };
    let coarse = small.thumbnail(MASK_SIDE, MASK_SIDE).into_rgba8();
    let mask = Mask {
        width: coarse.width(),
        height: coarse.height(),
        solid: coarse.pixels().map(|p| p.0[3] > SOLID).collect(),
    };
    let rgba = small.into_rgba8();
    Some(Picture {
        handle: Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()),
        width,
        height,
        mask,
        mirrored: Default::default(),
    })
}

/// A copy of the picture's pixels turned over left to right, upside down, or both.
fn mirror(handle: &Handle, flip_x: bool, flip_y: bool) -> Handle {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return handle.clone();
    };
    let row = *width as usize * 4;
    if row == 0 {
        return handle.clone();
    }
    let mut rows: Vec<&[u8]> = pixels.chunks_exact(row).collect();
    if flip_y {
        rows.reverse();
    }
    let mut out = Vec::with_capacity(pixels.len());
    for line in rows {
        if flip_x {
            for pixel in line.chunks_exact(4).rev() {
                out.extend_from_slice(pixel);
            }
        } else {
            out.extend_from_slice(line);
        }
    }
    Handle::from_rgba(*width, *height, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(handle: &Handle) -> Vec<u8> {
        match handle {
            Handle::Rgba { pixels, .. } => pixels.to_vec(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn mirrored_pictures_turn_their_pixels_over() {
        // Two by two: red, green on top; blue, white below.
        let original = Handle::from_rgba(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, //
                0, 0, 255, 255, 255, 255, 255, 255,
            ],
        );
        let across = pixels(&mirror(&original, true, false));
        assert_eq!(&across[..8], &[0, 255, 0, 255, 255, 0, 0, 255]);
        let upside = pixels(&mirror(&original, false, true));
        assert_eq!(&upside[..8], &[0, 0, 255, 255, 255, 255, 255, 255]);
        let both = pixels(&mirror(&original, true, true));
        assert_eq!(&both[..4], &[255, 255, 255, 255]);
    }

    #[test]
    fn a_mirrored_part_is_picked_where_its_picture_is_drawn() {
        // Only the left half is drawn.
        let picture = Picture {
            handle: Handle::from_rgba(1, 1, vec![0; 4]),
            width: 10.0,
            height: 10.0,
            mask: Mask {
                width: 2,
                height: 1,
                solid: vec![true, false],
            },
            mirrored: Default::default(),
        };
        assert!(picture.solid_at_mirrored(2.0, 5.0, false, false));
        assert!(!picture.solid_at_mirrored(2.0, 5.0, true, false));
        assert!(picture.solid_at_mirrored(8.0, 5.0, true, false));
    }
}
