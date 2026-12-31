//! The avatar's light (`effects.light`, or the shown expression's) in the window, worked out as
//! the overlay does it in `assets/shade.js`: a part's pixels get the light's colour times its
//! strength times their own colour, as far as the light reaches and, with a normal map, as far
//! as their surface faces it.

use fluxtuber_format::manifest::{Light, LightBlend};
use iced::widget::image::Handle;

/// The plain pixels of a picture.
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

/// `plain` lit by `light`, whose middle is at `at` in `plain`'s own pixels; `scale` is how
/// many canvas pixels one of them is. `normals` must be the same size as `plain` to count.
pub fn lit(
    plain: &Handle,
    normals: Option<&Handle>,
    light: &Light,
    at: (f32, f32),
    scale: f32,
) -> Handle {
    let Some((w, h, px)) = rgba(plain) else {
        return plain.clone();
    };
    let normals = normals
        .and_then(rgba)
        .filter(|(nw, nh, _)| (*nw, *nh) == (w, h))
        .map(|(_, _, n)| n);
    let colour = fluxtuber_format::manifest::parse_tint(&light.color)
        .map_or([1.0; 3], |c| c.map(|v| f32::from(v) / 255.0));
    let mut out = px.to_vec();
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if out[i + 3] == 0 {
                continue;
            }
            let (dx, dy) = (at.0 - (x as f32 + 0.5), at.1 - (y as f32 + 0.5));
            let far = dx.hypot(dy);
            let reach = light.reach_at(far * scale);
            if reach <= 0.0 {
                continue;
            }
            let face = match normals {
                None => 1.0,
                Some(n) => {
                    // Red is right and green is up, as in OpenGL; the picture's y grows down.
                    let nx = f32::from(n[i]) / 127.5 - 1.0;
                    let ny = -(f32::from(n[i + 1]) / 127.5 - 1.0);
                    let nz = f32::from(n[i + 2]) / 127.5 - 1.0;
                    let len = (nx * nx + ny * ny + nz * nz).sqrt();
                    if len > 0.0 && far > 0.0 {
                        ((nx * dx + ny * dy) / (len * far)).max(0.0)
                    } else {
                        0.0
                    }
                }
            };
            for c in 0..3 {
                let own = f32::from(out[i + c]) / 255.0;
                let light_c = colour[c] * light.energy * own * face;
                let v = match light.blend {
                    LightBlend::Add => own + light_c * reach,
                    LightBlend::Subtract => own - light_c * reach,
                    LightBlend::Mix => own * (1.0 - reach) + light_c * reach,
                };
                out[i + c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    Handle::from_rgba(w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> Light {
        Light {
            x: 0.0,
            y: 0.0,
            radius_px: 400.0,
            color: "#ffffff".into(),
            energy: 1.0,
            blend: LightBlend::Add,
        }
    }

    fn pixels(h: &Handle) -> Vec<u8> {
        rgba(h).map(|(_, _, p)| p.to_vec()).unwrap_or_default()
    }

    #[test]
    fn near_the_light_a_part_is_twice_as_bright() {
        let grey = Handle::from_rgba(2, 1, vec![100, 100, 100, 255, 100, 100, 100, 0]);
        let out = pixels(&lit(&grey, None, &light(), (0.0, 0.0), 1.0));
        assert_eq!(&out[..4], &[200, 200, 200, 255]);
        // See-through pixels stay as they are.
        assert_eq!(&out[4..], &[100, 100, 100, 0]);
    }

    #[test]
    fn a_normal_map_lights_only_what_faces_the_light() {
        let grey = Handle::from_rgba(2, 1, vec![100, 100, 100, 255, 100, 100, 100, 255]);
        // The left pixel faces left, towards the light; the right one faces the viewer.
        let normals = Handle::from_rgba(2, 1, vec![0, 128, 128, 255, 128, 128, 255, 255]);
        let out = pixels(&lit(&grey, Some(&normals), &light(), (-10.0, 0.5), 1.0));
        assert!(out[0] > 180, "facing the light: {}", out[0]);
        assert_eq!(&out[4..7], &[100, 100, 100]);
    }

    #[test]
    fn far_away_there_is_no_light() {
        let grey = Handle::from_rgba(1, 1, vec![100, 100, 100, 255]);
        let out = pixels(&lit(&grey, None, &light(), (0.0, 0.0), 1000.0));
        assert_eq!(out, vec![100, 100, 100, 255]);
    }
}
