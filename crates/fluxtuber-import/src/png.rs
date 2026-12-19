//! Reads a PNG picture's size without decoding the picture.
//!
//! A PNG starts with an 8-byte signature and then the IHDR chunk: 4 bytes of length, the text
//! `IHDR`, then width and height as big-endian 32-bit numbers.

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Width and height of a PNG, or `None` when the bytes are not a PNG with a sane size.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (width > 0 && height > 0).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_size_and_rejects_junk() {
        let mut png = SIGNATURE.to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&300u32.to_be_bytes());
        png.extend_from_slice(&200u32.to_be_bytes());
        assert_eq!(size(&png), Some((300, 200)));
        assert_eq!(size(&png[..20]), None);
        assert_eq!(size(b"GIF89a and some more bytes here"), None);
    }
}
