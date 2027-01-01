//! A part's picture leaning from side to side (`twist`) in the window's live preview, as the
//! overlay draws it (shade.js): the picture is cut into bands of rows, and each band is drawn
//! turned round the twist's point by the top row's angle times how far up the picture the band's
//! middle is. The preview shows a few steps of the swing, each worked out once.

use fluxtuber_format::manifest::Twist;
use iced::widget::image::Handle;

/// Steps of one swing the preview shows.
pub const TWIST_STEPS: u8 = 16;
/// As shade.js: rows of about this many picture pixels turn as one band, up to this many bands,
/// and no more than it takes for neighbours to differ by half a degree at the widest swing.
const BAND_PX: f32 = 4.0;
const MAX_BANDS: f32 = 64.0;
const BANDS_PER_DEG: f32 = 2.0;
/// Longest side of a leaning copy, in pixels.
const MOST_SIDE: f32 = 1024.0;

/// How far the top row is turned at a step of the swing, in degrees.
pub fn top_deg_at_step(twist: &Twist, step: u8) -> f32 {
    let share = f32::from(step) / f32::from(TWIST_STEPS);
    twist.deg * (std::f32::consts::TAU * share).sin()
}

/// How far past the picture's edges a leaning picture can reach, in picture units.
fn room(size: (f32, f32), twist: &Twist) -> f32 {
    let turn = twist
        .deg
        .abs()
        .to_radians()
        .min(std::f32::consts::FRAC_PI_2);
    (size.0.max(size.1) * turn.sin()).ceil() + 1.0
}

/// The turn of each band as an affine map from the picture to the copy, `[a, b, c, d, e, f]`
/// as a canvas takes it: `x' = a x + c y + e`, `y' = b x + d y + f`.
fn bands(size: (f32, f32), twist: &Twist, angle: f32) -> Vec<[f32; 6]> {
    let (w, h) = size;
    let fine = (twist.deg.abs() * BANDS_PER_DEG).ceil() + 1.0;
    let n = MAX_BANDS.min(fine).min((h / BAND_PX).ceil().max(1.0)) as usize;
    let (ox, oy) = (twist.x * w, twist.y * h);
    (0..n)
        .map(|i| {
            let middle = (i as f32 + 0.5) / n as f32;
            let a = angle * (1.0 - middle);
            let (s, c) = a.sin_cos();
            let (b, k) = (s * h / w, -s * w / h);
            [c, b, k, c, ox - (c * ox + k * oy), oy - (b * ox + c * oy)]
        })
        .collect()
}

/// The part's picture leaning by `top_deg` at its top row, and the box it fills, in picture
/// units: left, top, width and height. `source` is the picture's drawn copy, `size` its size in
/// the avatar file.
pub fn twisted(
    source: &Handle,
    size: (f32, f32),
    twist: &Twist,
    top_deg: f32,
) -> Option<(Handle, (f32, f32, f32, f32))> {
    let (sw, sh, pixels) = super::picture::rgba(source)?;
    let (w, h) = size;
    if sw == 0 || sh == 0 || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let pad = room(size, twist);
    let (aw, ah) = (w + 2.0 * pad, h + 2.0 * pad);
    let density = (sw as f32 / w).min(MOST_SIDE / aw.max(ah));
    let (ow, oh) = (
        (aw * density).round().max(1.0) as u32,
        (ah * density).round().max(1.0) as u32,
    );
    let (kx, ky) = (sw as f32 / w, sh as f32 / h);
    let turns = bands(size, twist, top_deg.to_radians());
    let band_h = h / turns.len() as f32;
    // Each map turned the other way, to find which picture pixel lands on a pixel of the copy.
    let backs: Vec<[f32; 6]> = turns
        .iter()
        .map(|&[a, b, c, d, e, f]| {
            let det = a * d - b * c;
            let (ia, ib, ic, id) = (d / det, -b / det, -c / det, a / det);
            [ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)]
        })
        .collect();
    let mut out = vec![0u8; ow as usize * oh as usize * 4];
    for j in 0..oh {
        let y = -pad + (j as f32 + 0.5) / density;
        // The band is chosen by the copy's row, as the overlay clips each band to its rows; the
        // top and bottom bands also take the room above and below.
        let band = ((y / band_h).floor().max(0.0) as usize).min(backs.len() - 1);
        let [a, b, c, d, e, f] = backs[band];
        for i in 0..ow {
            let x = -pad + (i as f32 + 0.5) / density;
            let (u, v) = (a * x + c * y + e, b * x + d * y + f);
            let (px, py) = ((u * kx).floor(), (v * ky).floor());
            if px < 0.0 || py < 0.0 || px >= sw as f32 || py >= sh as f32 {
                continue;
            }
            let from = ((py as u32 * sw + px as u32) * 4) as usize;
            let to = ((j * ow + i) * 4) as usize;
            out[to..to + 4].copy_from_slice(&pixels[from..from + 4]);
        }
    }
    Some((Handle::from_rgba(ow, oh, out), (-pad, -pad, aw, ah)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `w` × `h` picture, solid where `solid` says.
    fn picture(w: u32, h: u32, solid: impl Fn(u32, u32) -> bool) -> Handle {
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(if solid(x, y) {
                    &[255, 0, 0, 255]
                } else {
                    &[0; 4]
                });
            }
        }
        Handle::from_rgba(w, h, px)
    }

    /// Where the solid pixels of a row of the copy are, as a range of columns.
    fn row(handle: &Handle, j: u32) -> Option<(u32, u32)> {
        let (w, _, px) = super::super::picture::rgba(handle)?;
        let solid: Vec<u32> = (0..w)
            .filter(|&i| px[((j * w + i) * 4 + 3) as usize] > 0)
            .collect();
        Some((*solid.first()?, *solid.last()?))
    }

    #[test]
    fn standing_straight_the_copy_is_the_picture_with_room_round_it() {
        let twist = Twist::default();
        let source = picture(20, 40, |_, _| true);
        let (copy, area) = twisted(&source, (20.0, 40.0), &twist, 0.0).expect("twisted");
        let pad = -area.0;
        assert_eq!(area, (-pad, -pad, 20.0 + 2.0 * pad, 40.0 + 2.0 * pad));
        let mid = (pad + 20.0) as u32;
        assert_eq!(row(&copy, mid), Some((pad as u32, pad as u32 + 19)));
    }

    #[test]
    fn the_top_swings_and_the_bottom_stays() {
        // Turned round the bottom middle, so the bottom row stays where it was.
        let twist = Twist {
            deg: 20.0,
            x: 0.5,
            y: 1.0,
            ..Twist::default()
        };
        let source = picture(20, 80, |_, _| true);
        let (copy, area) = twisted(&source, (20.0, 80.0), &twist, 20.0).expect("twisted");
        let pad = -area.0;
        let top = row(&copy, pad as u32 + 1).expect("top row");
        let bottom = row(&copy, pad as u32 + 78).expect("bottom row");
        assert_eq!(
            bottom,
            (pad as u32, pad as u32 + 19),
            "the bottom stays put"
        );
        // Turned clockwise, the top moves to the right.
        assert!(
            top.0 > bottom.0 + 5,
            "the top leans: {top:?} over {bottom:?}"
        );
        // The other way, the other side.
        let (back, _) = twisted(&source, (20.0, 80.0), &twist, -20.0).expect("twisted");
        let top_back = row(&back, pad as u32 + 1).expect("top row");
        assert!(top_back.1 + 5 < bottom.1, "leans left: {top_back:?}");
    }

    #[test]
    fn steps_go_round_one_swing() {
        let twist = Twist::default();
        assert!(top_deg_at_step(&twist, 0).abs() < 1e-6);
        let quarter = top_deg_at_step(&twist, TWIST_STEPS / 4);
        assert!((quarter - twist.deg).abs() < 1e-4);
        assert!(top_deg_at_step(&twist, TWIST_STEPS * 3 / 4) < 0.0);
    }
}
