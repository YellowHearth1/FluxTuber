//! A layer's drawn pixels: the whole layer as straight RGBA, trimmed to the smallest box around
//! what is drawn, and written as PNG. Shared by the Krita and PSD readers.

use crate::error::ImportError;
use crate::layered::bad;

/// Bytes per pixel of 8-bit RGBA.
pub(crate) const PIXEL: usize = 4;
/// Most pixels one layer may hold, so a small file cannot ask for a huge picture.
pub(crate) const MAX_LAYER_PIXELS: u64 = fluxtuber_format::manifest::MAX_CANVAS_SIDE as u64
    * fluxtuber_format::manifest::MAX_CANVAS_SIDE as u64;
/// Alpha below which a pixel counts as empty when trimming.
const EMPTY: u8 = 1;

/// The drawn part of a layer, as straight RGBA, with its place in the layer.
pub(crate) struct Drawn {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    rgba: Vec<u8>,
}

impl Drawn {
    /// The picture as a PNG file.
    pub(crate) fn png(self) -> Result<Vec<u8>, ImportError> {
        let image = image::RgbaImage::from_raw(self.width, self.height, self.rgba)
            .ok_or_else(|| bad("a layer has the wrong number of pixels"))?;
        let mut out = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| bad(e.to_string()))?;
        Ok(out.into_inner())
    }
}

/// The smallest box around the drawn pixels.
pub(crate) fn trim(rgba: Vec<u8>, w: usize, h: usize, left: i64, top: i64) -> Option<Drawn> {
    let alpha = |x: usize, y: usize| rgba[(y * w + x) * PIXEL + 3];
    let rows: Vec<usize> = (0..h)
        .filter(|&y| (0..w).any(|x| alpha(x, y) >= EMPTY))
        .collect();
    let (&y0, &y1) = (rows.first()?, rows.last()?);
    let cols: Vec<usize> = (0..w)
        .filter(|&x| (y0..=y1).any(|y| alpha(x, y) >= EMPTY))
        .collect();
    let (&x0, &x1) = (cols.first()?, cols.last()?);
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut out = Vec::with_capacity(cw * ch * PIXEL);
    for y in y0..=y1 {
        let start = (y * w + x0) * PIXEL;
        out.extend_from_slice(&rgba[start..start + cw * PIXEL]);
    }
    Some(Drawn {
        left: i32::try_from(left + x0 as i64).ok()?,
        top: i32::try_from(top + y0 as i64).ok()?,
        width: u32::try_from(cw).ok()?,
        height: u32::try_from(ch).ok()?,
        rgba: out,
    })
}
