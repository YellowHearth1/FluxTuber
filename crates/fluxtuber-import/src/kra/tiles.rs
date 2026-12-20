//! One Krita paint layer: its tile header, LZF tiles stored channel by channel, put together
//! into one picture and trimmed to what is drawn.

use std::collections::BTreeMap;

use crate::error::ImportError;
use crate::layered::bad;

/// Bytes per pixel of 8-bit RGBA.
const PIXEL: usize = 4;
/// Alpha below which a pixel counts as empty when trimming.
const EMPTY: u8 = 1;

/// The drawn part of a layer, as straight RGBA, with its place in the layer.
pub(super) struct Drawn {
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: u32,
    pub(super) height: u32,
    rgba: Vec<u8>,
}

impl Drawn {
    /// The picture as a PNG file.
    pub(super) fn png(self) -> Result<Vec<u8>, ImportError> {
        let image = image::RgbaImage::from_raw(self.width, self.height, self.rgba)
            .ok_or_else(|| bad("a layer has the wrong number of pixels"))?;
        let mut out = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| bad(e.to_string()))?;
        Ok(out.into_inner())
    }
}

/// The header lines of a layer file, as `KEY value`.
struct Header {
    tile_w: usize,
    tile_h: usize,
    pixel: usize,
    count: usize,
}

/// Reads one text line, without its newline.
fn line<'a>(data: &'a [u8], pos: &mut usize) -> Result<&'a str, ImportError> {
    let rest = data.get(*pos..).ok_or_else(|| bad("a layer ends early"))?;
    let end = rest
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| bad("a layer ends early"))?;
    *pos += end + 1;
    std::str::from_utf8(&rest[..end]).map_err(|_| bad("a layer header is not text"))
}

fn header(data: &[u8], pos: &mut usize) -> Result<Header, ImportError> {
    let mut values = BTreeMap::new();
    loop {
        let text = line(data, pos)?;
        let (key, value) = text.split_once(' ').unwrap_or((text, ""));
        values.insert(key.to_owned(), value.trim().to_owned());
        if key == "DATA" {
            break;
        }
        if values.len() > 16 {
            return Err(bad("a layer header is too long"));
        }
    }
    let get = |key: &str| -> Result<usize, ImportError> {
        values
            .get(key)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| bad(format!("a layer header has no {key}")))
    };
    if values.get("VERSION").map(String::as_str) != Some("2") {
        return Err(bad("a layer is not in Krita's tile format 2"));
    }
    let h = Header {
        tile_w: get("TILEWIDTH")?,
        tile_h: get("TILEHEIGHT")?,
        pixel: get("PIXELSIZE")?,
        count: get("DATA")?,
    };
    if !(1..=512).contains(&h.tile_w) || !(1..=512).contains(&h.tile_h) || h.pixel != PIXEL {
        return Err(bad("a layer has tiles FluxTuber does not read"));
    }
    Ok(h)
}

/// LZF, as Krita compresses tiles: literal runs and back references.
pub(super) fn lzf(input: &[u8], size: usize) -> Result<Vec<u8>, ImportError> {
    let broken = || bad("a tile is damaged");
    let mut out = Vec::with_capacity(size);
    let mut i = 0;
    while i < input.len() {
        let ctrl = usize::from(input[i]);
        i += 1;
        if ctrl < 32 {
            let run = ctrl + 1;
            let bytes = input.get(i..i + run).ok_or_else(broken)?;
            out.extend_from_slice(bytes);
            i += run;
        } else {
            let mut len = ctrl >> 5;
            if len == 7 {
                len += usize::from(*input.get(i).ok_or_else(broken)?);
                i += 1;
            }
            let low = usize::from(*input.get(i).ok_or_else(broken)?);
            i += 1;
            let back = ((ctrl & 0x1f) << 8) + low + 1;
            let from = out.len().checked_sub(back).ok_or_else(broken)?;
            // Byte by byte: the copy may overlap what it writes.
            for k in 0..len + 2 {
                let b = out[from + k];
                out.push(b);
            }
        }
        if out.len() > size {
            return Err(broken());
        }
    }
    Ok(out)
}

/// One tile's pixels as straight RGBA, from its blue, green, red and alpha planes.
fn tile_pixels(planar: &[u8], count: usize) -> Vec<u8> {
    let mut rgba = vec![0; count * PIXEL];
    for p in 0..count {
        rgba[p * PIXEL] = planar[2 * count + p];
        rgba[p * PIXEL + 1] = planar[count + p];
        rgba[p * PIXEL + 2] = planar[p];
        rgba[p * PIXEL + 3] = planar[3 * count + p];
    }
    rgba
}

/// Puts a layer file's tiles together and trims empty space; `None` when nothing is drawn.
pub(super) fn decode(data: &[u8], max_side: u32) -> Result<Option<Drawn>, ImportError> {
    let mut pos = 0;
    let h = header(data, &mut pos)?;
    let tile_bytes = h.tile_w * h.tile_h * PIXEL;
    let mut tiles: Vec<(i64, i64, Vec<u8>)> = Vec::new();
    for _ in 0..h.count {
        let text = line(data, &mut pos)?;
        let mut fields = text.split(',');
        let (Some(x), Some(y), Some(kind), Some(len)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(bad("a tile line is not x,y,LZF,size"));
        };
        let x: i64 = x.trim().parse().map_err(|_| bad("a tile has no place"))?;
        let y: i64 = y.trim().parse().map_err(|_| bad("a tile has no place"))?;
        let len: usize = len.trim().parse().map_err(|_| bad("a tile has no size"))?;
        if kind != "LZF" {
            return Err(bad("a tile is not compressed with LZF"));
        }
        let body = data
            .get(pos..pos + len)
            .ok_or_else(|| bad("a layer ends early"))?;
        pos += len;
        let (&flag, rest) = body.split_first().ok_or_else(|| bad("a tile is empty"))?;
        let planar = if flag == 1 {
            lzf(rest, tile_bytes)?
        } else {
            rest.to_vec()
        };
        if planar.len() != tile_bytes {
            return Err(bad("a tile has the wrong size"));
        }
        tiles.push((x, y, tile_pixels(&planar, h.tile_w * h.tile_h)));
    }
    if tiles.is_empty() {
        return Ok(None);
    }
    let (tw, th) = (h.tile_w as i64, h.tile_h as i64);
    let left = tiles.iter().map(|t| t.0).min().unwrap_or(0);
    let top = tiles.iter().map(|t| t.1).min().unwrap_or(0);
    let right = tiles.iter().map(|t| t.0 + tw).max().unwrap_or(0);
    let bottom = tiles.iter().map(|t| t.1 + th).max().unwrap_or(0);
    let (width, height) = (right - left, bottom - top);
    if width > i64::from(max_side) || height > i64::from(max_side) {
        return Err(ImportError::TooLarge(
            "a layer is bigger than the canvas allows".into(),
        ));
    }
    let (w, hgt) = (width as usize, height as usize);
    let mut rgba = vec![0u8; w * hgt * PIXEL];
    for (tx, ty, pixels) in &tiles {
        let (ox, oy) = ((tx - left) as usize, (ty - top) as usize);
        for row in 0..h.tile_h {
            let src = row * h.tile_w * PIXEL;
            let dst = ((oy + row) * w + ox) * PIXEL;
            rgba[dst..dst + h.tile_w * PIXEL].copy_from_slice(&pixels[src..src + h.tile_w * PIXEL]);
        }
    }
    Ok(trim(rgba, w, hgt, left, top))
}

/// The smallest box around the drawn pixels.
fn trim(rgba: Vec<u8>, w: usize, h: usize, left: i64, top: i64) -> Option<Drawn> {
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
