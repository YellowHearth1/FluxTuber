//! The avatar's outline (`effects.outline`) in the window. The overlay grows the shape of the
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
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return None;
    };
    let alpha: Vec<u8> = pixels.chunks_exact(4).map(|p| p[3]).collect();
    let (w, h) = (*width as usize, *height as usize);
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
