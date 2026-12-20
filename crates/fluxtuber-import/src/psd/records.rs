//! PSD layer records and their channel pixels: the rectangle, blend mode, opacity, visibility
//! and name of each layer, and the red, green, blue and transparency channels put together.

use fluxtuber_format::manifest::{MAX_CANVAS_SIDE, MAX_PARTS};

use super::read::{Reader, packbits};
use crate::drawn::PIXEL;
use crate::error::ImportError;
use crate::layered::bad;

/// Most channels one layer may list: colour, transparency and masks with room to spare.
const MAX_CHANNELS: u16 = 56;
/// Most pixels one layer may hold, so a small file cannot ask for a huge picture.
const MAX_LAYER_PIXELS: u64 = MAX_CANVAS_SIDE as u64 * MAX_CANVAS_SIDE as u64;
/// The record's flag for a hidden layer.
const HIDDEN: u8 = 0x02;
/// Channel ids: red, green, blue, and the layer's transparency.
const RED: i16 = 0;
const GREEN: i16 = 1;
const BLUE: i16 = 2;
const ALPHA: i16 = -1;

/// What a record is in the layer list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// A layer with pixels.
    Layer,
    /// The record above a folder's layers: the folder's name and settings.
    Folder,
    /// The hidden marker below a folder's layers.
    Divider,
}

/// One layer record with its channel bytes.
pub(super) struct Record<'a> {
    pub(super) name: String,
    pub(super) top: i32,
    pub(super) left: i32,
    bottom: i32,
    right: i32,
    channels: Vec<(i16, &'a [u8])>,
    pub(super) blend: [u8; 4],
    pub(super) opacity: u8,
    /// The second, fill opacity, which Photoshop keeps apart from the layer opacity.
    pub(super) fill: u8,
    pub(super) hidden: bool,
    pub(super) section: Section,
    mask: bool,
}

impl Record<'_> {
    /// Width and height of the layer's rectangle.
    pub(super) fn size(&self) -> (usize, usize) {
        let w = i64::from(self.right) - i64::from(self.left);
        let h = i64::from(self.bottom) - i64::from(self.top);
        (
            usize::try_from(w).unwrap_or(0),
            usize::try_from(h).unwrap_or(0),
        )
    }

    /// Whether the layer has a mask, which FluxTuber does not apply.
    pub(super) fn masked(&self) -> bool {
        self.mask || self.channels.iter().any(|(id, _)| *id < ALPHA)
    }

    /// The layer as straight RGBA, or `None` when a colour channel is missing or compressed
    /// in a way FluxTuber does not read (zip).
    pub(super) fn rgba(&self) -> Result<Option<Vec<u8>>, ImportError> {
        let (w, h) = self.size();
        let mut rgba = vec![u8::MAX; w * h * PIXEL];
        for (offset, id) in [(0, RED), (1, GREEN), (2, BLUE), (3, ALPHA)] {
            let Some((_, data)) = self.channels.iter().find(|(c, _)| *c == id) else {
                if id == ALPHA {
                    // A background layer has no transparency: it is opaque everywhere.
                    continue;
                }
                return Ok(None);
            };
            let Some(plane) = plane(data, w, h)? else {
                return Ok(None);
            };
            for (pixel, value) in rgba.chunks_exact_mut(PIXEL).zip(plane) {
                if let Some(slot) = pixel.get_mut(offset) {
                    *slot = value;
                }
            }
        }
        Ok(Some(rgba))
    }
}

/// One channel's pixels, raw or PackBits; `None` for zip-compressed channels.
fn plane(data: &[u8], w: usize, h: usize) -> Result<Option<Vec<u8>>, ImportError> {
    let mut r = Reader::new(data);
    match r.u16()? {
        0 => Ok(Some(r.take(w * h)?.to_vec())),
        1 => {
            let mut counts = Vec::with_capacity(h);
            for _ in 0..h {
                counts.push(usize::from(r.u16()?));
            }
            let mut out = Vec::with_capacity(w * h);
            for count in counts {
                packbits(r.take(count)?, w, &mut out)?;
            }
            Ok(Some(out))
        }
        2 | 3 => Ok(None),
        _ => Err(bad("a PSD layer uses an unknown compression")),
    }
}

/// A Unicode layer name: a count and that many UTF-16 code units.
fn unicode_name(data: &[u8]) -> Option<String> {
    let mut r = Reader::new(data);
    let count = r.u32().ok()? as usize;
    let units = (0..count.min(r.left() / 2))
        .map(|_| r.u16())
        .collect::<Result<Vec<u16>, _>>()
        .ok()?;
    let name = String::from_utf16_lossy(&units);
    Some(name.trim_end_matches('\0').to_owned())
}

/// One record, without its channel bytes, which follow all the records.
fn record<'a>(r: &mut Reader<'a>, max_side: u32) -> Result<(Record<'a>, Vec<u32>), ImportError> {
    let (top, left, bottom, right) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
    let w = i64::from(right) - i64::from(left);
    let h = i64::from(bottom) - i64::from(top);
    if w < 0 || h < 0 {
        return Err(bad("a PSD layer has a broken rectangle"));
    }
    if w > i64::from(max_side) || h > i64::from(max_side) || (w * h) as u64 > MAX_LAYER_PIXELS {
        return Err(ImportError::TooLarge(
            "a layer is bigger than the canvas allows".into(),
        ));
    }
    let count = r.u16()?;
    if count > MAX_CHANNELS {
        return Err(bad("a PSD layer lists too many channels"));
    }
    let mut ids = Vec::with_capacity(usize::from(count));
    let mut lengths = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        ids.push(r.i16()?);
        lengths.push(r.u32()?);
    }
    if &r.four()? != b"8BIM" {
        return Err(bad("a PSD layer record is damaged"));
    }
    let blend = r.four()?;
    let opacity = r.u8()?;
    let _clipping = r.u8()?;
    let flags = r.u8()?;
    let _filler = r.u8()?;
    let extra_len = r.u32()?;
    let mut extra = r.sub(extra_len as usize)?;
    let mask_len = extra.u32()?;
    extra.take(mask_len as usize)?;
    let ranges_len = extra.u32()?;
    extra.take(ranges_len as usize)?;
    // The short name is padded so that it and its length byte fill whole groups of four.
    let name_len = usize::from(extra.u8()?);
    let mut name = String::from_utf8_lossy(extra.take(name_len)?).into_owned();
    let _ = extra.take((4 - (1 + name_len) % 4) % 4);
    let mut section = Section::Layer;
    let mut fill = u8::MAX;
    while extra.left() >= 12 {
        let sig = extra.four()?;
        if &sig != b"8BIM" && &sig != b"8B64" {
            break;
        }
        let key = extra.four()?;
        let len = extra.u32()? as usize;
        let data = extra.take(len)?;
        if len % 2 == 1 {
            let _ = extra.take(1);
        }
        match &key {
            b"luni" => {
                if let Some(unicode) = unicode_name(data).filter(|n| !n.is_empty()) {
                    name = unicode;
                }
            }
            b"lsct" | b"lsdk" => {
                section = match Reader::new(data).u32() {
                    Ok(1 | 2) => Section::Folder,
                    Ok(3) => Section::Divider,
                    _ => Section::Layer,
                };
            }
            b"iOpa" => fill = data.first().copied().unwrap_or(u8::MAX),
            _ => {}
        }
    }
    let record = Record {
        name,
        top,
        left,
        bottom,
        right,
        channels: ids.into_iter().map(|id| (id, &[][..])).collect(),
        blend,
        opacity,
        fill,
        hidden: flags & HIDDEN != 0,
        section,
        mask: mask_len > 0,
    };
    Ok((record, lengths))
}

/// All layer records, bottom layer first, each with its channel bytes.
pub(super) fn read<'a>(r: &mut Reader<'a>, max_side: u32) -> Result<Vec<Record<'a>>, ImportError> {
    // A negative count only says the merged picture's first alpha channel is its transparency.
    let count = usize::from(r.i16()?.unsigned_abs());
    if count > 2 * MAX_PARTS {
        return Err(ImportError::TooLarge(format!(
            "more than {MAX_PARTS} layers"
        )));
    }
    let mut heads = Vec::with_capacity(count);
    for _ in 0..count {
        heads.push(record(r, max_side)?);
    }
    let mut records = Vec::with_capacity(count);
    for (mut record, lengths) in heads {
        for (channel, len) in record.channels.iter_mut().zip(lengths) {
            channel.1 = r.take(len as usize)?;
        }
        records.push(record);
    }
    Ok(records)
}
