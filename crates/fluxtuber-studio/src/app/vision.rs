//! How the avatar looks to people who see colours differently: the placing page can show its
//! pictures as someone with no red, green or blue cones, or with no colour at all, would see
//! them, so an artist can check that a mouth or a blush still stands out. Only the window shows
//! this; the avatar file and the overlay stay as they are.
//!
//! Red, green and blue use Brettel, Viénot & Mollon (1997) with the numbers worked out by
//! libDaltonLens (public domain): two flat planes in linear RGB, picked by which side of a
//! dividing plane a colour falls on. No colour at all is the colour's brightness.

use std::sync::Mutex;

use iced::widget::image::Handle;

/// Which way of seeing the placing page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vision {
    #[default]
    Usual,
    /// No red cones (protanopia).
    NoRed,
    /// No green cones (deuteranopia).
    NoGreen,
    /// No blue cones (tritanopia).
    NoBlue,
    /// No colour at all (achromatopsia).
    NoColour,
}

impl Vision {
    pub const ALL: [Vision; 5] = [
        Vision::Usual,
        Vision::NoRed,
        Vision::NoGreen,
        Vision::NoBlue,
        Vision::NoColour,
    ];

    /// The picture as it is seen this way.
    pub fn apply(self, handle: &Handle) -> Handle {
        seen(handle, self)
    }
}

/// One of Brettel's ways: the matrix for each side of the dividing plane, and the plane.
struct Planes {
    first: [f32; 9],
    second: [f32; 9],
    normal: [f32; 3],
}

const NO_RED: Planes = Planes {
    first: [
        0.14980, 1.19548, -0.34528, 0.10764, 0.84864, 0.04372, 0.00384, -0.00540, 1.00156,
    ],
    second: [
        0.14570, 1.16172, -0.30742, 0.10816, 0.85291, 0.03892, 0.00386, -0.00524, 1.00139,
    ],
    normal: [0.00048, 0.00393, -0.00441],
};

const NO_GREEN: Planes = Planes {
    first: [
        0.36477, 0.86381, -0.22858, 0.26294, 0.64245, 0.09462, -0.02006, 0.02728, 0.99278,
    ],
    second: [
        0.37298, 0.88166, -0.25464, 0.25954, 0.63506, 0.10540, -0.01980, 0.02784, 0.99196,
    ],
    normal: [-0.00281, -0.00611, 0.00892],
};

const NO_BLUE: Planes = Planes {
    first: [
        1.01277, 0.13548, -0.14826, -0.01243, 0.86812, 0.14431, 0.07589, 0.80500, 0.11911,
    ],
    second: [
        0.93678, 0.18979, -0.12657, 0.06154, 0.81526, 0.12320, -0.37562, 1.12767, 0.24796,
    ],
    normal: [0.03901, -0.02788, -0.01113],
};

/// sRGB byte to linear light, through a table.
fn linear(v: u8) -> f32 {
    static TABLE: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [0.0; 256];
        for (i, out) in t.iter_mut().enumerate() {
            let v = i as f32 / 255.0;
            *out = if v < 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            };
        }
        t
    })[usize::from(v)]
}

/// Linear light back to an sRGB byte.
fn encoded(v: f32) -> u8 {
    if v <= 0.0 {
        return 0;
    }
    if v >= 1.0 {
        return 255;
    }
    let e = if v < 0.003_130_8 {
        v * 12.92
    } else {
        v.powf(1.0 / 2.4) * 1.055 - 0.055
    };
    (e * 255.0).round().clamp(0.0, 255.0) as u8
}

/// One colour as it is seen this way.
pub fn seen_colour(vision: Vision, rgb: [u8; 3]) -> [u8; 3] {
    let l = rgb.map(linear);
    let planes = match vision {
        Vision::Usual => return rgb,
        Vision::NoColour => {
            let y = encoded(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
            return [y, y, y];
        }
        Vision::NoRed => &NO_RED,
        Vision::NoGreen => &NO_GREEN,
        Vision::NoBlue => &NO_BLUE,
    };
    let n = planes.normal;
    let m = if l[0] * n[0] + l[1] * n[1] + l[2] * n[2] >= 0.0 {
        &planes.first
    } else {
        &planes.second
    };
    [
        encoded(m[0] * l[0] + m[1] * l[1] + m[2] * l[2]),
        encoded(m[3] * l[0] + m[4] * l[1] + m[5] * l[2]),
        encoded(m[6] * l[0] + m[7] * l[1] + m[8] * l[2]),
    ]
}

/// Copies kept, newest last: every picture of a big avatar, in a few of its mirrorings and
/// tints.
const KEPT: usize = 256;

/// Copies made so far: the picture they were made from, which way of seeing, and the copy.
static MADE: Mutex<Vec<(Handle, Vision, Handle)>> = Mutex::new(Vec::new());

/// The picture as it is seen this way, made the first time it is drawn so. A picture that is
/// not plain pixels is drawn as it is.
pub fn seen(handle: &Handle, vision: Vision) -> Handle {
    if vision == Vision::Usual {
        return handle.clone();
    }
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = handle
    else {
        return handle.clone();
    };
    let id = handle.id();
    let Ok(mut made) = MADE.lock() else {
        return handle.clone();
    };
    if let Some(i) = made
        .iter()
        .position(|(k, v, _)| k.id() == id && *v == vision)
    {
        let found = made.remove(i);
        let copy = found.2.clone();
        made.push(found);
        return copy;
    }
    let mut out = pixels.to_vec();
    // Pictures repeat colours a lot, so the last one worked out is kept.
    let mut last: Option<([u8; 3], [u8; 3])> = None;
    for px in out.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        let rgb = [px[0], px[1], px[2]];
        let to = match last {
            Some((from, to)) if from == rgb => to,
            _ => {
                let to = seen_colour(vision, rgb);
                last = Some((rgb, to));
                to
            }
        };
        px[..3].copy_from_slice(&to);
    }
    let copy = Handle::from_rgba(*width, *height, out);
    if made.len() >= KEPT {
        made.remove(0);
    }
    made.push((handle.clone(), vision, copy.clone()));
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greys_stay_grey() {
        for v in [0u8, 40, 128, 200, 255] {
            for vision in Vision::ALL {
                let [r, g, b] = seen_colour(vision, [v, v, v]);
                for c in [r, g, b] {
                    assert!(c.abs_diff(v) <= 2, "{vision:?} {v} -> {r} {g} {b}");
                }
            }
        }
    }

    #[test]
    fn red_and_green_lose_their_difference_without_red_or_green_cones() {
        // Seen without red or green cones, colours lie between yellow and blue: red and
        // green both come out with about as much red as green.
        for vision in [Vision::NoRed, Vision::NoGreen] {
            for colour in [[220, 40, 40], [40, 200, 40]] {
                let [r, g, _] = seen_colour(vision, colour);
                assert!(r.abs_diff(g) < 40, "{vision:?} {colour:?} -> {r} {g}");
            }
        }
        // Without blue cones they stay apart.
        let [r, g, _] = seen_colour(Vision::NoBlue, [220, 40, 40]);
        assert!(r.abs_diff(g) > 100, "no blue: {r} {g}");
    }

    #[test]
    fn seeing_twice_changes_nothing_more() {
        for vision in [Vision::NoRed, Vision::NoGreen, Vision::NoBlue] {
            // Colours that stay inside what a screen can show once seen; a strong blue does not.
            for colour in [[220, 40, 40], [40, 200, 40], [200, 180, 30]] {
                let once = seen_colour(vision, colour);
                let twice = seen_colour(vision, once);
                for (a, b) in once.iter().zip(twice) {
                    assert!(
                        a.abs_diff(b) <= 3,
                        "{vision:?} {colour:?}: {once:?} {twice:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_colour_is_grey() {
        let [r, g, b] = seen_colour(Vision::NoColour, [220, 30, 90]);
        assert!(r == g && g == b);
    }

    #[test]
    fn copies_keep_see_through_pixels_and_are_kept() {
        let handle = Handle::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 0]);
        let a = seen(&handle, Vision::NoRed);
        let b = seen(&handle, Vision::NoRed);
        assert_eq!(a.id(), b.id());
        let Handle::Rgba { pixels, .. } = &a else {
            panic!("not pixels");
        };
        assert_eq!(pixels[3], 255);
        assert_eq!(&pixels[4..8], &[0, 255, 0, 0]);
        assert_ne!(&pixels[..3], &[255, 0, 0]);
        assert_eq!(seen(&handle, Vision::Usual).id(), handle.id());
    }
}
