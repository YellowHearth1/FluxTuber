//! Size and frame count of a PNG, APNG, GIF or WebP picture, read from its headers only, so an
//! effect's weight (SPEC §7) can be told without decoding a single pixel.

/// What a picture costs once a browser decodes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureSize {
    pub width: u32,
    pub height: u32,
    /// 1 for a still picture.
    pub frames: u32,
}

impl PictureSize {
    /// Pixels a browser keeps for every frame, in millions.
    pub fn decoded_megapixels(&self) -> f64 {
        f64::from(self.width) * f64::from(self.height) * f64::from(self.frames) / 1_000_000.0
    }
}

/// Reads the size and frame count, or `None` when the picture is not one of the three kinds
/// or its header is cut short.
pub fn picture_size(bytes: &[u8]) -> Option<PictureSize> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        gif(bytes)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        webp(bytes)
    } else {
        None
    }
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 3)?;
    Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
}

fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// PNG: the size is in `IHDR`; an APNG says its frame count in `acTL`, before the pixels.
fn png(bytes: &[u8]) -> Option<PictureSize> {
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let (width, height) = (be32(bytes, 16)?, be32(bytes, 20)?);
    let mut frames = 1;
    let mut at = 8;
    while let (Some(len), Some(kind)) = (be32(bytes, at), bytes.get(at + 4..at + 8)) {
        match kind {
            b"acTL" => {
                frames = be32(bytes, at + 8)?.max(1);
                break;
            }
            b"IDAT" | b"IEND" => break,
            _ => at = at.checked_add(12 + len as usize)?,
        }
    }
    Some(PictureSize {
        width,
        height,
        frames,
    })
}

/// Skips GIF data sub-blocks (a size byte, then that many bytes, until a zero size) and returns
/// where the next block starts.
fn skip_sub_blocks(bytes: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let size = *bytes.get(at)? as usize;
        at += 1;
        if size == 0 {
            return Some(at);
        }
        at += size;
    }
}

/// Bytes of a GIF colour table announced by a packed flags byte, 0 when there is none.
fn colour_table(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        3 << ((flags & 0x07) + 1)
    }
}

/// GIF: the screen size is in the header; every image descriptor is one frame. A file cut
/// short counts the frames seen so far.
fn gif(bytes: &[u8]) -> Option<PictureSize> {
    let (width, height) = (le16(bytes, 6)?, le16(bytes, 8)?);
    let mut at = 13 + colour_table(*bytes.get(10)?);
    let mut frames = 0u32;
    loop {
        match bytes.get(at) {
            Some(0x21) => match skip_sub_blocks(bytes, at + 2) {
                Some(next) => at = next,
                None => break,
            },
            Some(0x2C) => {
                frames += 1;
                let Some(&flags) = bytes.get(at + 9) else {
                    break;
                };
                // Descriptor (10 bytes), local colour table, the LZW code size byte, the pixels.
                match skip_sub_blocks(bytes, at + 10 + colour_table(flags) + 1) {
                    Some(next) => at = next,
                    None => break,
                }
            }
            _ => break,
        }
    }
    Some(PictureSize {
        width,
        height,
        frames: frames.max(1),
    })
}

/// WebP: a `VP8X` chunk gives the canvas, and every `ANMF` chunk is one frame; a plain file has
/// one `VP8 ` (lossy) or `VP8L` (lossless) chunk with the size inside.
fn webp(bytes: &[u8]) -> Option<PictureSize> {
    let mut size: Option<(u32, u32)> = None;
    let mut frames = 0u32;
    let mut at = 12;
    while let (Some(kind), Some(len)) = (bytes.get(at..at + 4), le32(bytes, at + 4)) {
        let data = at + 8;
        match kind {
            b"VP8X" => size = Some((le24(bytes, data + 4)? + 1, le24(bytes, data + 7)? + 1)),
            b"ANMF" => frames += 1,
            b"VP8 " if size.is_none() => {
                size = Some((
                    le16(bytes, data + 6)? & 0x3fff,
                    le16(bytes, data + 8)? & 0x3fff,
                ));
            }
            b"VP8L" if size.is_none() => {
                let bits = le32(bytes, data + 1)?;
                size = Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1));
            }
            _ => {}
        }
        // Chunks are padded to an even length.
        at = data.checked_add(len as usize + (len as usize & 1))?;
    }
    let (width, height) = size?;
    Some(PictureSize {
        width,
        height,
        frames: frames.max(1),
    })
}
