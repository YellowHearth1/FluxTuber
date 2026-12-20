//! Avatar pictures decoded for a canvas: a shrunk copy to draw and a small map of where the
//! picture is see-through, so a click on an empty corner of a part does not pick it.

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
}

/// Which pixels are drawn, on a coarse grid.
#[derive(Debug, Clone, Default)]
struct Mask {
    width: u32,
    height: u32,
    solid: Vec<bool>,
}

impl Picture {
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
    })
}
