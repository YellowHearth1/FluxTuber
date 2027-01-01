//! The avatar's outline (`effects.outline`) in the window, and the soft shapes of its shadow and
//! aura (`soft`). The overlay grows the shape of the
//! whole avatar and fills it with the colour; growing every picture's own shape and drawing all
//! of them under the avatar gives the same line, since the grown whole is the grown parts
//! together. Each grown shape is made once and kept.

use std::sync::Mutex;

use iced::widget::image::Handle;

/// The thickest line made, in picture pixels: the window shows the avatar small, so a thicker
/// one would only cost time.
const MAX_GROW: u32 = 64;

/// Grown shapes kept, newest last.
const KEPT: usize = 256;

/// Shapes made so far: the picture, how far it was grown, the colour, and the shape.
type Grown = (Handle, u32, [u8; 3], Handle);
static MADE: Mutex<Vec<Grown>> = Mutex::new(Vec::new());

/// `handle`'s shape grown by `by` pixels every way and filled with `rgb`, on a picture `by`
/// pixels bigger on each side. `None` for a picture that is not plain pixels.
pub fn grown(handle: &Handle, by: u32, rgb: [u8; 3]) -> Option<Handle> {
    let by = by.clamp(1, MAX_GROW);
    let id = handle.id();
    let mut made = MADE.lock().ok()?;
    if let Some(i) = made
        .iter()
        .position(|(k, b, c, _)| k.id() == id && *b == by && *c == rgb)
    {
        let found = made.remove(i);
        let copy = found.3.clone();
        made.push(found);
        return Some(copy);
    }
    let (width, height, pixels) = super::picture::rgba(handle)?;
    let alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
    let (w, h) = (width as usize, height as usize);
    let grown = grow(&alpha, w, h, by as usize);
    let (gw, gh) = (w + 2 * by as usize, h + 2 * by as usize);
    let mut out = Vec::with_capacity(gw * gh * 4);
    for a in grown {
        out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
    }
    let copy = Handle::from_rgba(gw as u32, gh as u32, out);
    if made.len() >= KEPT {
        made.remove(0);
    }
    made.push((handle.clone(), by, rgb, copy.clone()));
    Some(copy)
}

/// Soft shapes made so far: the picture, how far grown, how far blurred, colour and strength
/// (in hundredths), and the shape.
type Soft = (Handle, u32, u32, [u8; 3], u8, Handle);
static SOFT: Mutex<Vec<Soft>> = Mutex::new(Vec::new());

/// `handle`'s shape grown by `grow` pixels, blurred over about `blur` pixels, filled with `rgb`
/// and as strong as `strength` (0 to 1), on a picture `grow + blur` pixels bigger on each side:
/// the window's picture of a drop shadow or a glow. `None` for a picture that is not plain
/// pixels.
pub fn soft(
    handle: &Handle,
    grow_by: u32,
    blur: u32,
    rgb: [u8; 3],
    strength: f32,
) -> Option<Handle> {
    let (grow_by, blur) = (grow_by.min(MAX_GROW), blur.min(MAX_GROW));
    let strength = (strength.clamp(0.0, 1.0) * 100.0).round() as u8;
    let id = handle.id();
    let mut made = SOFT.lock().ok()?;
    if let Some(i) = made.iter().position(|(k, g, b, c, s, _)| {
        k.id() == id && *g == grow_by && *b == blur && *c == rgb && *s == strength
    }) {
        let found = made.remove(i);
        let copy = found.5.clone();
        made.push(found);
        return Some(copy);
    }
    let (width, height, pixels) = super::picture::rgba(handle)?;
    let alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
    let (w, h) = (width as usize, height as usize);
    let (g, b) = (grow_by as usize, blur as usize);
    let grown = if g == 0 { alpha } else { grow(&alpha, w, h, g) };
    let (gw, gh) = (w + 2 * g, h + 2 * g);
    let (sw, sh) = (gw + 2 * b, gh + 2 * b);
    let mut field = vec![0.0f32; sw * sh];
    for y in 0..gh {
        for x in 0..gw {
            field[(y + b) * sw + x + b] = f32::from(grown[y * gw + x]);
        }
    }
    // Two box blurs each way, half as wide each, come close to the browser's soft edge.
    let r = b.div_ceil(2);
    for _ in 0..2 {
        box_blur(&mut field, sw, sh, r);
    }
    let share = f32::from(strength) / 100.0;
    let mut out = Vec::with_capacity(sw * sh * 4);
    for a in field {
        out.extend_from_slice(&[
            rgb[0],
            rgb[1],
            rgb[2],
            (a * share).round().clamp(0.0, 255.0) as u8,
        ]);
    }
    let copy = Handle::from_rgba(sw as u32, sh as u32, out);
    if made.len() >= KEPT {
        made.remove(0);
    }
    made.push((handle.clone(), grow_by, blur, rgb, strength, copy.clone()));
    Some(copy)
}

/// Each value becomes the mean of those within `r` across, then within `r` down.
fn box_blur(field: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let mean = |line: &[f32], out: &mut Vec<f32>| {
        out.clear();
        let n = line.len();
        let mut sum: f32 = line[..r.min(n)].iter().sum();
        for i in 0..n {
            if i + r < n {
                sum += line[i + r];
            }
            if i > r {
                sum -= line[i - r - 1];
            }
            out.push(sum / (2 * r + 1) as f32);
        }
    };
    let mut row = Vec::with_capacity(w.max(h));
    let mut done = Vec::with_capacity(w.max(h));
    for y in 0..h {
        row.clear();
        row.extend_from_slice(&field[y * w..(y + 1) * w]);
        mean(&row, &mut done);
        field[y * w..(y + 1) * w].copy_from_slice(&done);
    }
    for x in 0..w {
        row.clear();
        row.extend((0..h).map(|y| field[y * w + x]));
        mean(&row, &mut done);
        for (y, v) in done.iter().enumerate() {
            field[y * w + x] = *v;
        }
    }
}

/// The most see-through-free alpha within `by` pixels across and down, as the overlay's square
/// grow does, on a picture `by` bigger on every side.
fn grow(alpha: &[u8], w: usize, h: usize, by: usize) -> Vec<u8> {
    let (gw, gh) = (w + 2 * by, h + 2 * by);
    // Across first: each row's highest alpha within `by` either way.
    let mut across = vec![0u8; gw * h];
    for y in 0..h {
        let row = &alpha[y * w..(y + 1) * w];
        for gx in 0..gw {
            // Picture columns gx - 2*by ..= gx, inside the picture.
            let from = gx.saturating_sub(2 * by);
            let to = gx.min(w.saturating_sub(1));
            if from > to || from >= w {
                continue;
            }
            across[y * gw + gx] = row[from..=to].iter().copied().max().unwrap_or(0);
        }
    }
    let mut out = vec![0u8; gw * gh];
    for gx in 0..gw {
        for gy in 0..gh {
            let from = gy.saturating_sub(2 * by);
            let to = gy.min(h.saturating_sub(1));
            if from > to || from >= h {
                continue;
            }
            out[gy * gw + gx] = (from..=to).map(|y| across[y * gw + gx]).max().unwrap_or(0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_dot_grows_into_a_square() {
        // A 3 × 1 picture with its middle pixel drawn.
        let grown = grow(&[0, 255, 0], 3, 1, 2);
        let (gw, gh) = (7, 5);
        assert_eq!(grown.len(), gw * gh);
        for gy in 0..gh {
            for gx in 0..gw {
                // The dot sits at (1 + 2, 0 + 2); everything within 2 of it is drawn.
                let near = gx.abs_diff(3) <= 2 && gy.abs_diff(2) <= 2;
                assert_eq!(grown[gy * gw + gx] == 255, near, "{gx} {gy}");
            }
        }
    }

    #[test]
    fn a_soft_shape_fades_out_from_the_middle() {
        // A 21 × 21 solid square, not grown, blurred over 4 pixels.
        let handle = Handle::from_rgba(21, 21, vec![255; 21 * 21 * 4]);
        let Some(Handle::Rgba {
            width,
            height,
            pixels,
            ..
        }) = soft(&handle, 0, 4, [0, 0, 0], 1.0)
        else {
            panic!("not pixels");
        };
        assert_eq!((width, height), (29, 29));
        let a = |x: usize, y: usize| pixels[(y * 29 + x) * 4 + 3];
        assert!(a(14, 14) > 240, "solid in the middle: {}", a(14, 14));
        assert!(
            a(3, 14) > 0 && a(3, 14) < a(14, 14),
            "softer towards the edge: {}",
            a(3, 14)
        );
        assert_eq!(a(0, 0), 0, "nothing in the far corner");
        let half = soft(&handle, 0, 4, [0, 0, 0], 0.5).expect("half");
        let Handle::Rgba { pixels: weak, .. } = &half else {
            panic!("not pixels");
        };
        assert!(weak[(14 * 29 + 14) * 4 + 3] < a(14, 14), "half as strong");
    }

    #[test]
    fn the_shape_is_filled_with_the_colour_and_kept() {
        let handle = Handle::from_rgba(1, 1, vec![10, 20, 30, 200]);
        let a = grown(&handle, 1, [255, 0, 255]).expect("grown");
        let b = grown(&handle, 1, [255, 0, 255]).expect("grown");
        assert_eq!(a.id(), b.id());
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = &a
        else {
            panic!("not pixels");
        };
        assert_eq!((*width, *height), (3, 3));
        assert!(pixels.chunks_exact(4).all(|p| p == [255, 0, 255, 200]));
    }
}
