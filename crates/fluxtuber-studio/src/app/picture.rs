//! Avatar pictures decoded for a canvas: a shrunk copy to draw and a small map of where the
//! picture is see-through, so a click on an empty corner of a part does not pick it.

use std::sync::{Arc, Mutex, OnceLock};

use fluxtuber_format::manifest::Light;
use fluxtuber_format::{AvatarBody, Manifest, Sheet};
use iced::widget::image::Handle;
use image::DynamicImage;

use crate::avatar_pose::Placed;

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
    /// Tinted copies, made the first time a part with that tint and mirroring is drawn.
    tinted: Arc<Mutex<Vec<(Tinted, Handle)>>>,
    /// Copies clipped to a parent's picture, made the first time they are drawn that way.
    clipped: Arc<Mutex<super::clip::Made>>,
    /// Bent copies, made the first time a part bends that way.
    bent: Arc<Mutex<Vec<(BentKey, Bent)>>>,
    /// Lit copies, made the first time a part is lit that way.
    lit: Arc<Mutex<Vec<(LitKey, Handle)>>>,
    /// Leaning copies, made the first time a part leans that way.
    twisted: Arc<Mutex<Vec<(TwistKey, Bent)>>>,
    /// The sprite sheet the picture was decoded as one frame of, if any.
    pub sheet: Option<Sheet>,
    /// Width and height of the whole file, before a sheet's frame was cut out.
    pub whole: (u32, u32),
}

/// Which tinted copy: mirrored left to right, upside down, and the colour.
type Tinted = (bool, bool, [u8; 3]);

/// Which bent copy: mirroring, tint, pivot, the bend's numbers, which way is down (in whole
/// degrees) and the step of the wag.
type BentKey = (bool, bool, Option<[u8; 3]>, [u32; 2], String, i32, u8);

/// Which lit copy: mirroring, tint, the light, where its middle is in the picture's own
/// pixels (in steps of a few pixels) and the scale (in hundredths).
type LitKey = (bool, bool, Option<[u8; 3]>, String, [i32; 2], i32);

/// Which leaning copy: mirroring, tint, the twist's numbers, the step of the swing and the lit
/// copy it leans, if any.
type TwistKey = (bool, bool, Option<[u8; 3]>, String, u8, Option<String>);

/// Leaning copies kept per picture: a whole swing, and a few more for the same picture leaning
/// another way.
const TWISTED_KEPT: usize = super::twist::TWIST_STEPS as usize + 4;

/// Lit copies kept per picture.
const LIT_KEPT: usize = 4;

/// How far, in the picture's own pixels, the light's middle moves before a part is lit again,
/// as the overlay waits for a part to move well away.
const LIT_STEP_PX: f32 = 8.0;

/// Bent copies kept per picture: a whole wag, and a few more for parts turned another way.
const BENT_KEPT: usize = super::bend::WAG_STEPS as usize + 4;

/// A bent copy and where it is drawn, in picture units: left, top, width and height.
#[derive(Debug, Clone)]
pub struct Bent {
    pub handle: Handle,
    pub area: (f32, f32, f32, f32),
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

    /// The picture to draw for a part mirrored this way and multiplied by `tint`, as the
    /// overlay draws a part's tint.
    pub fn drawn_tinted(&self, flip_x: bool, flip_y: bool, tint: Option<[u8; 3]>) -> Handle {
        let plain = self.drawn(flip_x, flip_y);
        let Some(rgb) = tint.filter(|&c| c != [255, 255, 255]) else {
            return plain.clone();
        };
        let key = (flip_x, flip_y, rgb);
        let Ok(mut made) = self.tinted.lock() else {
            return plain.clone();
        };
        if let Some((_, handle)) = made.iter().find(|(k, _)| *k == key) {
            return handle.clone();
        }
        let handle = tinted(plain, rgb);
        made.push((key, handle.clone()));
        handle
    }

    /// The picture to draw for a part clipped to its parent's picture (`clip`): drawn only
    /// where `parent`, placed at `parent_at`, is not see-through.
    pub fn drawn_clipped(&self, at: &Placed, parent: &Picture, parent_at: &Placed) -> Handle {
        let own = self.drawn_tinted(at.flip_x, at.flip_y, at.tint);
        let under = parent.drawn(parent_at.flip_x, parent_at.flip_y);
        let (Some(own_px), Some(under_px)) = (pixel_size(&own), pixel_size(under)) else {
            return own;
        };
        let Some(map) = super::clip::child_to_parent(
            at,
            (self.width, self.height),
            own_px,
            parent_at,
            (parent.width, parent.height),
            under_px,
        ) else {
            return own;
        };
        let key = (
            at.flip_x,
            at.flip_y,
            at.tint,
            parent_at.image.clone(),
            parent_at.flip_x,
            parent_at.flip_y,
            map.key(),
        );
        let Ok(mut made) = self.clipped.lock() else {
            return own;
        };
        made.get_or_make(key, || super::clip::clipped(&own, under, &map))
    }

    /// The picture of a part lit by `light`, with its normal map if it has one, mirrored and
    /// tinted as it is drawn. As in the overlay, the light falls on the picture as it is shown:
    /// a mirrored part is lit on the side that faces the light once mirrored.
    pub fn drawn_lit(&self, at: &Placed, normals: Option<&Picture>, light: &Light) -> Handle {
        let Some((pw, ph)) = pixel_size(&self.handle) else {
            return self.drawn_tinted(at.flip_x, at.flip_y, at.tint);
        };
        // Canvas pixels per pixel of the decoded copy.
        let per_px = self.width / pw as f32;
        let scale = at.scale.abs().max(0.0001) * per_px;
        // The light's middle in the shown picture's own units, then in the copy's pixels.
        let rad = (-at.angle_deg).to_radians();
        let (dx, dy) = (
            (light.x - at.x) / at.scale.max(0.0001),
            (light.y - at.y) / at.scale.max(0.0001),
        );
        let mut u = at.pivot_x + dx * rad.cos() - dy * rad.sin();
        let mut v = at.pivot_y + dx * rad.sin() + dy * rad.cos();
        if at.flip_x {
            u = self.width - u;
        }
        if at.flip_y {
            v = self.height - v;
        }
        let (u, v) = (u / per_px, v / (self.height / ph as f32));
        let key = (
            at.flip_x,
            at.flip_y,
            at.tint,
            format!("{light:?}"),
            [
                (u / LIT_STEP_PX).round() as i32,
                (v / LIT_STEP_PX).round() as i32,
            ],
            (scale * 100.0).round() as i32,
        );
        let Ok(mut made) = self.lit.lock() else {
            return self.drawn_tinted(at.flip_x, at.flip_y, at.tint);
        };
        if let Some(i) = made.iter().position(|(k, _)| *k == key) {
            let found = made.remove(i);
            let copy = found.1.clone();
            made.push(found);
            return copy;
        }
        let snapped = (
            (u / LIT_STEP_PX).round() * LIT_STEP_PX,
            (v / LIT_STEP_PX).round() * LIT_STEP_PX,
        );
        let normal_px = normals.map(|n| &n.handle);
        let mut copy = super::light::lit(&self.handle, normal_px, light, snapped, scale);
        if let Some(rgb) = at.tint.filter(|&c| c != [255, 255, 255]) {
            copy = tinted(&copy, rgb);
        }
        let copy = mirror(&copy, at.flip_x, at.flip_y);
        if made.len() >= LIT_KEPT {
            made.remove(0);
        }
        made.push((key, copy.clone()));
        copy
    }

    /// The picture of a part that bends (`bend`), bent the way it rests or, in the live
    /// preview, at its step of its wag. The bend is worked out on the picture as drawn and then
    /// mirrored, as the overlay mirrors the bent canvas.
    pub fn drawn_bent(&self, at: &Placed) -> Option<Bent> {
        let bend = at.bend.clone()?;
        // "Down" in the picture's own pixels, as bend.js takes it from the part's angle.
        let down_deg = (90.0 - at.angle_deg).round() as i32;
        let key = (
            at.flip_x,
            at.flip_y,
            at.tint,
            [at.pivot_x.to_bits(), at.pivot_y.to_bits()],
            format!("{bend:?}"),
            down_deg,
            at.wag_step,
        );
        let mut made = self.bent.lock().ok()?;
        if let Some(i) = made.iter().position(|(k, _)| *k == key) {
            let found = made.remove(i);
            let copy = found.1.clone();
            made.push(found);
            return Some(copy);
        }
        let shape = super::bend::Shape::new(
            self.width,
            self.height,
            (at.pivot_x, at.pivot_y),
            bend.segments,
        );
        let down = (down_deg as f32).to_radians();
        let chains = super::bend::wagging(&shape, &bend, down);
        let chain = chains.get(usize::from(at.wag_step)).or(chains.first())?;
        let source = self.drawn_tinted(false, false, at.tint);
        let (handle, (left, top, w, h)) =
            super::bend::bent(&source, (self.width, self.height), &shape, chain)?;
        // Mirrored around the picture's own centre, the box lands on the other side of it.
        let area = (
            if at.flip_x {
                self.width - left - w
            } else {
                left
            },
            if at.flip_y {
                self.height - top - h
            } else {
                top
            },
            w,
            h,
        );
        let copy = Bent {
            handle: mirror(&handle, at.flip_x, at.flip_y),
            area,
        };
        if made.len() >= BENT_KEPT {
            made.remove(0);
        }
        made.push((key, copy.clone()));
        Some(copy)
    }

    /// The picture of a part that leans (`twist`) in the live preview, at its step of the
    /// swing; `None` standing straight. `lit` is the part's lit copy, as [`Picture::drawn_lit`]
    /// gives it, when the avatar has a light. As the overlay, the lean is worked out on the
    /// picture as drawn and then mirrored.
    pub fn drawn_twisted(&self, at: &Placed, lit: Option<&Handle>) -> Option<Bent> {
        let (twist, step) = at.twist?;
        let top_deg = super::twist::top_deg_at_step(&twist, step);
        if top_deg.abs() < 0.01 {
            return None;
        }
        let key = (
            at.flip_x,
            at.flip_y,
            at.tint,
            format!("{twist:?}"),
            step,
            lit.map(|h| format!("{:?}", h.id())),
        );
        let mut made = self.twisted.lock().ok()?;
        if let Some((_, copy)) = made.iter().find(|(k, _)| *k == key) {
            return Some(copy.clone());
        }
        // The lit copy is mirrored already: mirrored back, it leans as the picture does.
        let source = match lit {
            Some(handle) => mirror(handle, at.flip_x, at.flip_y),
            None => self.drawn_tinted(false, false, at.tint),
        };
        let (handle, (left, top, w, h)) =
            super::twist::twisted(&source, (self.width, self.height), &twist, top_deg)?;
        // The room is the same on every side, so mirroring leaves the box where it is.
        let copy = Bent {
            handle: mirror(&handle, at.flip_x, at.flip_y),
            area: (left, top, w, h),
        };
        if made.len() >= TWISTED_KEPT {
            made.remove(0);
        }
        made.push((key, copy.clone()));
        Some(copy)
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

/// The width, height and RGBA bytes of a picture made of plain pixels, as every decoded copy
/// here is.
pub fn rgba(handle: &Handle) -> Option<(u32, u32, &[u8])> {
    match handle {
        Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } => Some((*width, *height, pixels)),
        _ => None,
    }
}

/// The size in pixels of a decoded copy.
pub fn pixel_size(handle: &Handle) -> Option<(u32, u32)> {
    rgba(handle).map(|(w, h, _)| (w, h))
}

/// The first frame of a picture, shrunk to [`DECODE_SIDE`], with its size in the file.
#[cfg(test)]
pub fn decode(bytes: &[u8]) -> Option<Picture> {
    decode_frame(bytes, None)
}

/// The same for a part's picture: of a sprite sheet only the frame the part shows at rest
/// (the first, or the one it stands still on), with that frame's size, as the overlay draws it.
pub fn decode_frame(bytes: &[u8], sheet: Option<Sheet>) -> Option<Picture> {
    let picture = image::load_from_memory(bytes).ok()?;
    let whole = (picture.width(), picture.height());
    let sheet = sheet.filter(Sheet::is_valid);
    let frame = match sheet {
        Some(s) => cut(&picture, s, if s.fps > 0.0 { 0 } else { s.frame }),
        None => picture,
    };
    Some(prepare(frame, whole, sheet))
}

/// Every frame of a sprite sheet in playing order, for the live preview.
pub fn decode_frames(bytes: &[u8], sheet: Sheet) -> Vec<Picture> {
    let Ok(picture) = image::load_from_memory(bytes) else {
        return Vec::new();
    };
    if !sheet.is_valid() {
        return Vec::new();
    }
    let whole = (picture.width(), picture.height());
    (0..sheet.frames())
        .map(|i| prepare(cut(&picture, sheet, i), whole, Some(sheet)))
        .collect()
}

/// Frame `index` of a sprite sheet.
fn cut(picture: &DynamicImage, sheet: Sheet, index: u32) -> DynamicImage {
    let (w, h) = sheet.frame_size(picture.width() as f32, picture.height() as f32);
    let (column, row) = (index % sheet.columns, index / sheet.columns);
    picture.crop_imm(
        (column as f32 * w).round() as u32,
        (row as f32 * h).round() as u32,
        (w.round() as u32).max(1),
        (h.round() as u32).max(1),
    )
}

/// One picture or frame, shrunk to [`DECODE_SIDE`], ready to draw. `whole` is the size of the
/// file it came from.
fn prepare(frame: DynamicImage, whole: (u32, u32), sheet: Option<Sheet>) -> Picture {
    let (width, height) = (frame.width() as f32, frame.height() as f32);
    let small = if frame.width() > DECODE_SIDE || frame.height() > DECODE_SIDE {
        frame.thumbnail(DECODE_SIDE, DECODE_SIDE)
    } else {
        frame
    };
    let coarse = small.thumbnail(MASK_SIDE, MASK_SIDE).into_rgba8();
    let mask = Mask {
        width: coarse.width(),
        height: coarse.height(),
        solid: coarse.pixels().map(|p| p.0[3] > SOLID).collect(),
    };
    let rgba = small.into_rgba8();
    Picture {
        handle: Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()),
        width,
        height,
        mask,
        mirrored: Default::default(),
        tinted: Default::default(),
        clipped: Default::default(),
        bent: Default::default(),
        lit: Default::default(),
        twisted: Default::default(),
        sheet,
        whole,
    }
}

/// The sprite sheet of each picture path that a part shows as one, so it is decoded as a frame.
pub fn sheets(manifest: &Manifest) -> std::collections::HashMap<String, Sheet> {
    let AvatarBody::Rig(rig) = &manifest.avatar else {
        return Default::default();
    };
    rig.parts
        .iter()
        .filter_map(|p| Some((p.image.clone()?, p.sheet?)))
        .collect()
}

/// A copy of the picture with red, green and blue multiplied by the colour; see-through stays.
fn tinted(handle: &Handle, rgb: [u8; 3]) -> Handle {
    let Some((width, height, pixels)) = rgba(handle) else {
        return handle.clone();
    };
    let mut out = pixels.to_vec();
    for pixel in out.chunks_exact_mut(4) {
        for (channel, tint) in pixel.iter_mut().zip(rgb) {
            *channel = ((u16::from(*channel) * u16::from(tint) + 127) / 255) as u8;
        }
    }
    Handle::from_rgba(width, height, out)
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
    fn a_sprite_sheet_part_shows_one_frame_at_its_size() {
        // Four 10 × 8 frames side by side: red, green, blue, white.
        let colours = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255; 4],
        ];
        let sheet_png = {
            let img =
                image::RgbaImage::from_fn(40, 8, |x, _| image::Rgba(colours[(x / 10) as usize]));
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Png)
                .expect("png");
            out.into_inner()
        };
        let sheet = |fps, frame| Sheet {
            columns: 4,
            rows: 1,
            fps,
            once: false,
            restart: false,
            frame,
        };
        let playing = decode_frame(&sheet_png, Some(sheet(8.0, 2))).expect("decodes");
        assert_eq!((playing.width, playing.height), (10.0, 8.0));
        assert_eq!(
            &pixels(&playing.handle)[..4],
            &[255, 0, 0, 255],
            "a playing sheet starts at 0"
        );
        let still = decode_frame(&sheet_png, Some(sheet(0.0, 2))).expect("decodes");
        assert_eq!(
            &pixels(&still.handle)[..4],
            &[0, 0, 255, 255],
            "a still sheet shows its frame"
        );
        let whole = decode_frame(&sheet_png, None).expect("decodes");
        assert_eq!(whole.width, 40.0);
    }

    #[test]
    fn a_tint_multiplies_the_colours_and_keeps_see_through() {
        let white_and_clear = Handle::from_rgba(2, 1, vec![255, 255, 255, 255, 200, 200, 200, 0]);
        let red = pixels(&tinted(&white_and_clear, [255, 128, 0]));
        assert_eq!(red, [255, 128, 0, 255, 200, 100, 0, 0]);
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
            tinted: Default::default(),
            lit: Default::default(),
            clipped: Default::default(),
            bent: Default::default(),
            twisted: Default::default(),
            sheet: None,
            whole: (10, 10),
        };
        assert!(picture.solid_at_mirrored(2.0, 5.0, false, false));
        assert!(!picture.solid_at_mirrored(2.0, 5.0, true, false));
        assert!(picture.solid_at_mirrored(8.0, 5.0, true, false));
    }
}
