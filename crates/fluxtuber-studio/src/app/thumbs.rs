//! Small copies of the editor's pictures, so the editor can show them. Pictures are decoded and
//! shrunk once, off the window's thread, when they are read; the window then only draws the
//! small copies, which keeps memory and drawing cheap even with 64 full-size layers.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use fluxtuber_format::builder::{Draft, Picture};
use iced::widget::image::Handle;

use super::editor::Skipped;

/// Longest side of a small copy, in pixels. The editor shows them at this size or smaller.
pub const SIDE: u32 = 192;

/// Bytes sampled from a picture to tell it apart from others.
const SAMPLES: usize = 256;

/// Tells pictures apart without hashing every byte: the length and a spread of samples. Two
/// different compressed pictures that match on both are next to impossible, and a mix-up
/// would only show the wrong small copy, never change the saved avatar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key(usize, u64);

impl Key {
    pub fn of(bytes: &[u8]) -> Self {
        let mut h = DefaultHasher::new();
        let step = (bytes.len() / SAMPLES).max(1);
        for b in bytes.iter().step_by(step) {
            b.hash(&mut h);
        }
        // The end of a picture file carries its checksum, so it differs between pictures.
        bytes[bytes.len().saturating_sub(64)..].hash(&mut h);
        Self(bytes.len(), h.finish())
    }
}

/// Small copies made from freshly read pictures. Pictures that cannot be decoded get none.
pub fn make(read: &[Result<Picture, Skipped>]) -> Vec<(Key, Handle)> {
    read.iter()
        .filter_map(|r| r.as_ref().ok())
        .filter_map(|p| shrink(&p.bytes).map(|h| (Key::of(&p.bytes), h)))
        .collect()
}

/// Decodes a picture (its first frame for a GIF) and shrinks it to fit [`SIDE`].
fn shrink(bytes: &[u8]) -> Option<Handle> {
    let picture = image::load_from_memory(bytes).ok()?;
    let small = if picture.width() > SIDE || picture.height() > SIDE {
        picture.thumbnail(SIDE, SIDE)
    } else {
        picture
    };
    let rgba = small.into_rgba8();
    Some(Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

/// The small copies the editor holds.
#[derive(Debug, Default)]
pub struct Cache(HashMap<Key, Handle>);

impl Cache {
    pub fn add(&mut self, made: Vec<(Key, Handle)>) {
        self.0.extend(made);
    }

    /// The small copy of a picture, if one could be made.
    pub fn get(&self, picture: &Picture) -> Option<&Handle> {
        self.0.get(&Key::of(&picture.bytes))
    }

    /// Drops the copies of pictures that are no longer in the draft.
    pub fn keep_only(&mut self, draft: &Draft) {
        let used: Vec<Key> = draft
            .frames
            .iter()
            .flatten()
            .chain(draft.layers.iter().map(|l| &l.picture))
            .map(|p| Key::of(&p.bytes))
            .collect();
        self.0.retain(|k, _| used.contains(k));
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_format::builder::FrameSlot;

    fn png(side: u32, shade: u8) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, side, side);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let pixels = vec![shade; (side * side * 4) as usize];
        e.write_header()
            .and_then(|mut w| w.write_image_data(&pixels))
            .expect("png");
        out
    }

    fn picture(name: &str, bytes: Vec<u8>) -> Picture {
        Picture {
            file_name: name.into(),
            bytes,
        }
    }

    #[test]
    fn big_pictures_shrink_and_broken_ones_are_left_out() {
        let read = vec![
            Ok(picture("big.png", png(1080, 200))),
            Ok(picture("small.png", png(64, 100))),
            Ok(picture(
                "broken.png",
                b"\x89PNG\r\n\x1a\nnot really".to_vec(),
            )),
            Err(Skipped::NotPicture("a.txt".into())),
        ];
        let made = make(&read);
        assert_eq!(made.len(), 2);
        let sizes: Vec<_> = made
            .iter()
            .map(|(_, h)| match h {
                Handle::Rgba { width, height, .. } => (*width, *height),
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(sizes, [(SIDE, SIDE), (64, 64)]);
    }

    #[test]
    fn keys_tell_pictures_apart_and_unused_copies_go() {
        let (a, b) = (png(300, 10), png(300, 20));
        assert_ne!(Key::of(&a), Key::of(&b));
        assert_eq!(Key::of(&a), Key::of(&a.clone()));
        let mut cache = Cache::default();
        cache.add(make(&[
            Ok(picture("a.png", a.clone())),
            Ok(picture("b.png", b)),
        ]));
        let mut draft = Draft::default();
        draft.frames[FrameSlot::Idle.index()] = Some(picture("a.png", a));
        cache.keep_only(&draft);
        assert_eq!(cache.len(), 1);
        assert!(cache.get(draft.frames[0].as_ref().expect("idle")).is_some());
    }
}
