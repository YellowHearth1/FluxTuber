//! A QR code of an invite link, so a friend can open it on a phone by pointing the camera.

use iced::widget::image::Handle;

/// Light squares around the code, as the QR standard asks, in modules.
const QUIET: usize = 4;
/// Pixels per module: big enough for a phone camera across a desk.
const SCALE: usize = 6;

/// Black and white modules, light first; `None` for text too long for a QR code.
pub fn modules(text: &str) -> Option<(usize, Vec<bool>)> {
    let code =
        qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M).ok()?;
    let dark = code
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Some((code.width(), dark))
}

/// The code as RGBA pixels with its quiet zone: the side in pixels and the bytes.
pub fn pixels(text: &str) -> Option<(usize, Vec<u8>)> {
    let (width, dark) = modules(text)?;
    let side = (width + 2 * QUIET) * SCALE;
    let mut rgba = vec![255u8; side * side * 4];
    for (i, _) in dark.iter().enumerate().filter(|(_, d)| **d) {
        let (mx, my) = (i % width + QUIET, i / width + QUIET);
        for y in my * SCALE..(my + 1) * SCALE {
            let row = y * side * 4;
            for x in mx * SCALE..(mx + 1) * SCALE {
                rgba[row + x * 4..row + x * 4 + 3].fill(0);
            }
        }
    }
    Some((side, rgba))
}

/// The code as a picture for the window.
pub fn picture(text: &str) -> Option<Handle> {
    let (side, rgba) = pixels(text)?;
    let side = u32::try_from(side).ok()?;
    Some(Handle::from_rgba(side, side, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invite_link_fits_with_its_quiet_zone() {
        let link = "https://tuber.example/join/aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789_-abcdefg";
        let (width, dark) = modules(link).expect("code");
        assert_eq!(dark.len(), width * width);
        assert!(
            width >= 21 && (width - 21) % 4 == 0,
            "a QR code size: {width}"
        );
        let (side, rgba) = pixels(link).expect("pixels");
        assert_eq!(side, (width + 8) * SCALE);
        assert_eq!(rgba.len(), side * side * 4);
        assert!(
            rgba[..side * 4 * SCALE * QUIET].iter().all(|b| *b == 255),
            "light border"
        );
        // The finder square's corner, just inside the quiet zone, is dark.
        let corner = (QUIET * SCALE * side + QUIET * SCALE) * 4;
        assert_eq!(&rgba[corner..corner + 4], &[0, 0, 0, 255]);
        assert!(modules(&"x".repeat(5000)).is_none());
    }

    /// Writes the code of the link in `FLUXTUBER_QR_TEXT` to `FLUXTUBER_QR_OUT` as a PPM
    /// picture, to check it with a QR reader (`zbarimg`).
    #[test]
    fn writes_a_code_to_check_when_asked() {
        let (Ok(text), Ok(out)) = (
            std::env::var("FLUXTUBER_QR_TEXT"),
            std::env::var("FLUXTUBER_QR_OUT"),
        ) else {
            return;
        };
        let (side, rgba) = pixels(&text).expect("pixels");
        let mut ppm = format!("P6 {side} {side} 255\n").into_bytes();
        for px in rgba.chunks(4) {
            ppm.extend_from_slice(&px[..3]);
        }
        std::fs::write(out, ppm).expect("write");
    }
}
