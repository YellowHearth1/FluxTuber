//! Draws a bent picture: the piece behind the pivot as it is, and each segment as a strip of
//! two triangles whose ends turn with the joints on either side, as bend.js's `pieces`.

use iced::widget::image::Handle;

use super::{Chain, Shape};

/// Longest side of a bent copy, in pixels.
const MOST_SIDE: f32 = 2048.0;
/// How far past its edges a triangle is drawn, in pixels, so neighbours meet with no seam.
const OVERLAP: f32 = 0.6;

type Point = (f32, f32);

/// One triangle of the bent picture: three points in the picture and where they are drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub from: [Point; 3],
    pub to: [Point; 3],
}

/// The triangles of the bent part, in picture units.
pub fn pieces(shape: &Shape, chain: &Chain) -> Vec<Piece> {
    let (ux, uy) = shape.along;
    let (vx, vy) = shape.across_dir;
    let (lo, hi) = shape.across;
    let seg = shape.length / shape.segments as f32;
    let at = |s: f32, t: f32| {
        (
            shape.pivot.0 + ux * s + vx * t,
            shape.pivot.1 + uy * s + vy * t,
        )
    };
    // Each end of a strip is square to the average of the segments that meet there.
    let normal = |j: usize| {
        let a = if j == 0 {
            chain.angles[0]
        } else if j == shape.segments {
            chain.angles[j - 1]
        } else {
            let (p, q) = (chain.angles[j - 1], chain.angles[j]);
            (p.sin() + q.sin()).atan2(p.cos() + q.cos())
        };
        (-a.sin(), a.cos())
    };
    let mut out = Vec::with_capacity(shape.segments * 2);
    for i in 0..shape.segments {
        let (a, b) = (chain.joints[i], chain.joints[i + 1]);
        let (na, nb) = (normal(i), normal(i + 1));
        let s0 = i as f32 * seg;
        let s1 = s0 + seg;
        let from = [at(s0, lo), at(s1, lo), at(s1, hi), at(s0, hi)];
        let to = [
            (a.0 + na.0 * lo, a.1 + na.1 * lo),
            (b.0 + nb.0 * lo, b.1 + nb.1 * lo),
            (b.0 + nb.0 * hi, b.1 + nb.1 * hi),
            (a.0 + na.0 * hi, a.1 + na.1 * hi),
        ];
        out.push(Piece {
            from: [from[0], from[1], from[2]],
            to: [to[0], to[1], to[2]],
        });
        out.push(Piece {
            from: [from[0], from[2], from[3]],
            to: [to[0], to[2], to[3]],
        });
    }
    out
}

/// Maps a point of `to` back into `from`, or `None` for a triangle squashed flat.
fn back(piece: &Piece) -> Option<impl Fn(Point) -> Point> {
    let [d0, d1, d2] = piece.to;
    let [s0, s1, s2] = piece.from;
    let (ax, ay, bx, by) = (d1.0 - d0.0, d1.1 - d0.1, d2.0 - d0.0, d2.1 - d0.1);
    let det = ax * by - bx * ay;
    if det.abs() < 1e-9 {
        return None;
    }
    Some(move |(x, y): Point| {
        let (px, py) = (x - d0.0, y - d0.1);
        let u = (px * by - bx * py) / det;
        let v = (ax * py - px * ay) / det;
        (
            s0.0 + u * (s1.0 - s0.0) + v * (s2.0 - s0.0),
            s0.1 + u * (s1.1 - s0.1) + v * (s2.1 - s0.1),
        )
    })
}

/// Whether `p` is inside the triangle, or within `grow` of its edges.
fn inside(t: &[Point; 3], p: Point, grow: f32) -> bool {
    let edge = |a: Point, b: Point| {
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let len = ex.hypot(ey).max(1e-6);
        ((p.0 - a.0) * ey - (p.1 - a.1) * ex) / len
    };
    let e = [edge(t[0], t[1]), edge(t[1], t[2]), edge(t[2], t[0])];
    e.iter().all(|&d| d <= grow) || e.iter().all(|&d| d >= -grow)
}

/// The part's picture bent along `chain`, and the box it fills, in picture units: left, top,
/// width and height. `source` is the picture's drawn copy, `size` its size in the avatar file.
pub fn bent(
    source: &Handle,
    size: (f32, f32),
    shape: &Shape,
    chain: &Chain,
) -> Option<(Handle, (f32, f32, f32, f32))> {
    let Handle::Rgba {
        width: sw,
        height: sh,
        pixels,
        ..
    } = source
    else {
        return None;
    };
    let (sw, sh) = (*sw, *sh);
    if sw == 0 || sh == 0 || size.0 <= 0.0 || size.1 <= 0.0 {
        return None;
    }
    let (left, top, aw, ah) = shape.area;
    // As many pixels per picture unit as the drawn copy, unless the box gets too big.
    let density = (sw as f32 / size.0).min(MOST_SIDE / aw.max(ah).max(1.0));
    let (ow, oh) = (
        (aw * density).round().max(1.0) as u32,
        (ah * density).round().max(1.0) as u32,
    );
    let (kx, ky) = (sw as f32 / size.0, sh as f32 / size.1);
    let mut out = vec![0u8; ow as usize * oh as usize * 4];
    let mut copy = |i: u32, j: u32, (u, v): Point| {
        let (x, y) = ((u * kx).floor(), (v * ky).floor());
        if x < 0.0 || y < 0.0 || x >= sw as f32 || y >= sh as f32 {
            return;
        }
        let from = ((y as u32 * sw + x as u32) * 4) as usize;
        let to = ((j * ow + i) * 4) as usize;
        if out[to + 3] < pixels[from + 3] {
            out[to..to + 4].copy_from_slice(&pixels[from..from + 4]);
        }
    };
    let unit = |i: u32, j: u32| {
        (
            left + (i as f32 + 0.5) / density,
            top + (j as f32 + 0.5) / density,
        )
    };
    // The piece behind the pivot does not bend.
    let behind = |(x, y): Point| {
        let (px, py) = shape.pivot;
        match shape.along {
            (ux, _) if ux > 0.0 => x < px,
            (ux, _) if ux < 0.0 => x >= px,
            (_, uy) if uy > 0.0 => y < py,
            _ => y >= py,
        }
    };
    for j in 0..oh {
        for i in 0..ow {
            let p = unit(i, j);
            if behind(p) {
                copy(i, j, p);
            }
        }
    }
    let grow = OVERLAP / density;
    for piece in pieces(shape, chain) {
        let Some(back) = back(&piece) else {
            continue;
        };
        let xs = piece.to.map(|p| p.0);
        let ys = piece.to.map(|p| p.1);
        let span = |lo: f32, hi: f32, start: f32, most: u32| {
            let a = (((lo - grow - start) * density).floor().max(0.0)) as u32;
            let b = (((hi + grow - start) * density).ceil().max(0.0) as u32).min(most);
            a..b
        };
        let min = |v: [f32; 3]| v.iter().copied().fold(f32::INFINITY, f32::min);
        let max = |v: [f32; 3]| v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for j in span(min(ys), max(ys), top, oh) {
            for i in span(min(xs), max(xs), left, ow) {
                let p = unit(i, j);
                if inside(&piece.to, p, grow) {
                    copy(i, j, back(p));
                }
            }
        }
    }
    Some((Handle::from_rgba(ow, oh, out), shape.area))
}
