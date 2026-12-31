//! Parts drawn only where their parent's picture is (`clip`), in the window as in the overlay:
//! the clipped picture is made once with the parent's see-through copied into it, for the way
//! the two sit on each other now, and kept while they sit that way.

use iced::widget::image::Handle;

use crate::avatar_pose::Placed;

/// Copies kept per clipped picture; a part that moves against its parent makes new ones.
const KEPT: usize = 8;

/// `x' = a·x + b·y + e`, `y' = c·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine {
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.b * y + self.e,
            self.c * x + self.d * y + self.f,
        )
    }

    /// First `self`, then `next`.
    fn then(&self, next: &Affine) -> Affine {
        Affine {
            a: next.a * self.a + next.b * self.c,
            b: next.a * self.b + next.b * self.d,
            c: next.c * self.a + next.d * self.c,
            d: next.c * self.b + next.d * self.d,
            e: next.a * self.e + next.b * self.f + next.e,
            f: next.c * self.e + next.d * self.f + next.f,
        }
    }

    fn inverse(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-9 || !det.is_finite() {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine {
            a,
            b,
            c,
            d,
            e: -(a * self.e + b * self.f),
            f: -(c * self.e + d * self.f),
        })
    }

    /// Where each pixel of a picture's drawn copy (`pixels` wide and high) lands on the canvas,
    /// placed as the window draws it: about the pivot, turned, scaled and squashed.
    pub fn of(p: &Placed, size: (f32, f32), pixels: (u32, u32)) -> Affine {
        let (sx, sy) = (
            size.0 / pixels.0.max(1) as f32,
            size.1 / pixels.1.max(1) as f32,
        );
        let (cos, sin) = (
            p.angle_deg.to_radians().cos(),
            p.angle_deg.to_radians().sin(),
        );
        let (kx, ky) = (p.scale * p.stretch.0, p.scale * p.stretch.1);
        // picture pixel → picture point → about the pivot → squashed and scaled → turned → canvas
        let local = Affine {
            a: sx * kx,
            b: 0.0,
            c: 0.0,
            d: sy * ky,
            e: -p.pivot_x * kx,
            f: -p.pivot_y * ky,
        };
        local.then(&Affine {
            a: cos,
            b: -sin,
            c: sin,
            d: cos,
            e: p.x,
            f: p.y,
        })
    }

    /// Rounded, to tell whether two parts still sit on each other the same way.
    pub fn key(&self) -> [i32; 6] {
        [
            (self.a * 1e4).round() as i32,
            (self.b * 1e4).round() as i32,
            (self.c * 1e4).round() as i32,
            (self.d * 1e4).round() as i32,
            (self.e * 10.0).round() as i32,
            (self.f * 10.0).round() as i32,
        ]
    }
}

/// Maps the child's drawn pixels onto the parent's drawn pixels, or `None` when either is
/// squashed flat.
pub fn child_to_parent(
    child: &Placed,
    child_size: (f32, f32),
    child_pixels: (u32, u32),
    parent: &Placed,
    parent_size: (f32, f32),
    parent_pixels: (u32, u32),
) -> Option<Affine> {
    let to_canvas = Affine::of(child, child_size, child_pixels);
    let from_canvas = Affine::of(parent, parent_size, parent_pixels).inverse()?;
    Some(to_canvas.then(&from_canvas))
}

fn rgba(handle: &Handle) -> Option<(u32, u32, &[u8])> {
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

/// The child's picture with each pixel as see-through as the parent's picture under it:
/// nothing where the parent has no picture.
pub fn clipped(child: &Handle, parent: &Handle, to_parent: &Affine) -> Handle {
    let (Some((cw, ch, cpx)), Some((pw, ph, ppx))) = (rgba(child), rgba(parent)) else {
        return child.clone();
    };
    let mut out = cpx.to_vec();
    for j in 0..ch {
        for i in 0..cw {
            let (u, v) = to_parent.apply(i as f32 + 0.5, j as f32 + 0.5);
            let alpha = if u >= 0.0 && v >= 0.0 && (u as u32) < pw && (v as u32) < ph {
                ppx[((v as u32 * pw + u as u32) * 4 + 3) as usize]
            } else {
                0
            };
            let at = ((j * cw + i) * 4 + 3) as usize;
            out[at] = ((u16::from(out[at]) * u16::from(alpha) + 127) / 255) as u8;
        }
    }
    Handle::from_rgba(cw, ch, out)
}

/// Clipped copies made so far for one picture, newest last.
#[derive(Debug, Default)]
pub struct Made(Vec<(ClipKey, Handle)>);

/// Which clipped copy: the child's mirroring and tint, the parent's picture and mirroring, and
/// how the two sit on each other.
pub type ClipKey = (bool, bool, Option<[u8; 3]>, String, bool, bool, [i32; 6]);

impl Made {
    /// The copy for `key`, made by `make` the first time.
    pub fn get_or_make(&mut self, key: ClipKey, make: impl FnOnce() -> Handle) -> Handle {
        if let Some(i) = self.0.iter().position(|(k, _)| *k == key) {
            let found = self.0.remove(i);
            let handle = found.1.clone();
            self.0.push(found);
            return handle;
        }
        let handle = make();
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push((key, handle.clone()));
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(x: f32, y: f32, angle_deg: f32, scale: f32) -> Placed {
        Placed {
            id: String::new(),
            image: String::new(),
            x,
            y,
            angle_deg,
            scale,
            pivot_x: 0.0,
            pivot_y: 0.0,
            flip_x: false,
            flip_y: false,
            stretch: (1.0, 1.0),
            opacity: 1.0,
            ignores_bounce: false,
            tint: None,
            clip_parent: None,
            bend: None,
            wag_step: 0,
            normal_map: None,
        }
    }

    fn alpha(handle: &Handle) -> Vec<u8> {
        rgba(handle)
            .map(|(_, _, p)| p.chunks_exact(4).map(|px| px[3]).collect())
            .unwrap_or_default()
    }

    /// A picture `w` wide and one high whose pixels are solid where `solid` says.
    fn strip(solid: &[bool]) -> Handle {
        let pixels: Vec<u8> = solid
            .iter()
            .flat_map(|&s| [200, 100, 50, if s { 255 } else { 0 }])
            .collect();
        Handle::from_rgba(solid.len() as u32, 1, pixels)
    }

    #[test]
    fn a_clipped_picture_shows_only_over_its_parent() {
        // The parent is drawn on its left half; the child lies right on top of it.
        let parent = strip(&[true, true, false, false]);
        let child = strip(&[true; 4]);
        let p = placed(10.0, 10.0, 0.0, 1.0);
        let map = child_to_parent(&p, (4.0, 1.0), (4, 1), &p, (4.0, 1.0), (4, 1)).expect("map");
        assert_eq!(alpha(&clipped(&child, &parent, &map)), [255, 255, 0, 0]);

        // Moved two pixels right, the child's first half lies over the parent's empty half and
        // its second half over nothing at all.
        let moved = placed(12.0, 10.0, 0.0, 1.0);
        let map = child_to_parent(&moved, (4.0, 1.0), (4, 1), &p, (4.0, 1.0), (4, 1)).expect("map");
        assert_eq!(alpha(&clipped(&child, &parent, &map)), [0, 0, 0, 0]);

        // Moved two pixels left, its second half lies over the parent's picture.
        let moved = placed(8.0, 10.0, 0.0, 1.0);
        let map = child_to_parent(&moved, (4.0, 1.0), (4, 1), &p, (4.0, 1.0), (4, 1)).expect("map");
        assert_eq!(alpha(&clipped(&child, &parent, &map)), [0, 0, 255, 255]);
    }

    #[test]
    fn turning_scaling_and_shrunk_copies_line_up() {
        // A parent turned half round about its corner, drawn from a copy at half size: its
        // picture now lies to the left of the pivot.
        let parent = strip(&[true, false]);
        let turned = placed(10.0, 1.0, 180.0, 1.0);
        let child = strip(&[true; 4]);
        let at = placed(6.0, 0.0, 0.0, 1.0);
        let map =
            child_to_parent(&at, (4.0, 1.0), (4, 1), &turned, (4.0, 1.0), (2, 1)).expect("map");
        // Canvas x 6 to 8 is the parent's far half (empty), 8 to 10 its near half (drawn).
        assert_eq!(alpha(&clipped(&child, &parent, &map)), [0, 0, 255, 255]);

        let doubled = placed(0.0, 0.0, 0.0, 2.0);
        let a = Affine::of(&doubled, (4.0, 1.0), (4, 1));
        assert_eq!(a.apply(1.0, 0.0), (2.0, 0.0));
        let back = a.inverse().expect("inverse");
        let (x, y) = back.apply(2.0, 0.0);
        assert!((x - 1.0).abs() < 1e-5 && y.abs() < 1e-5);
        assert!(
            Affine::of(&placed(0.0, 0.0, 0.0, 0.0), (1.0, 1.0), (1, 1))
                .inverse()
                .is_none()
        );
    }

    #[test]
    fn copies_are_kept_and_the_oldest_goes_first() {
        let mut made = Made::default();
        let key = |n: i32| (false, false, None, "p".to_owned(), false, false, [n; 6]);
        let mut calls = 0;
        for n in 0..KEPT as i32 {
            made.get_or_make(key(n), || {
                calls += 1;
                strip(&[true])
            });
        }
        made.get_or_make(key(0), || {
            calls += 1;
            strip(&[true])
        });
        assert_eq!(calls, KEPT, "a kept copy is not made again");
        made.get_or_make(key(99), || strip(&[true]));
        let mut again = 0;
        made.get_or_make(key(1), || {
            again += 1;
            strip(&[true])
        });
        assert_eq!(again, 1, "the least used copy went");
    }
}
