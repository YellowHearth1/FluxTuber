use super::*;
use crate::bundle::{Source, import_any};
use fluxtuber_format::{AvatarBody, Part, Visibility};

/// One record for the test writer.
enum Layer {
    /// A solid rectangle of one colour, with a short and a Unicode name.
    Pixels {
        name: &'static str,
        at: (i32, i32),
        size: (i32, i32),
        colour: [u8; 4],
        hidden: bool,
        packed: bool,
    },
    Divider,
    Folder(&'static str),
    /// A small grey square with a blend mode and an opacity.
    Blended(&'static str, &'static [u8; 4], u8),
    /// A red rectangle clipped to the layer under it.
    Clipping(&'static str, (i32, i32), (i32, i32)),
}

fn pixels(name: &'static str, at: (i32, i32), size: (i32, i32), colour: [u8; 4]) -> Layer {
    Layer::Pixels {
        name,
        at,
        size,
        colour,
        hidden: false,
        packed: true,
    }
}

fn be16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn be32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// One channel of `w` × `h` bytes all `value`, raw or PackBits.
fn channel(value: u8, w: usize, h: usize, packed: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if !packed {
        be16(&mut out, 0);
        out.extend(std::iter::repeat_n(value, w * h));
        return out;
    }
    be16(&mut out, 1);
    // Each row: runs of at most 128 repeats.
    let mut row = Vec::new();
    let mut left = w;
    while left > 0 {
        let run = left.min(128);
        row.push((1 - run as i16) as u8);
        row.push(value);
        left -= run;
    }
    for _ in 0..h {
        be16(&mut out, row.len() as u16);
    }
    for _ in 0..h {
        out.extend_from_slice(&row);
    }
    out
}

/// The extra data of a record: no mask, a short name, a Unicode name and, for folders, the
/// section kind.
fn extra(name: &str, section: Option<u32>) -> Vec<u8> {
    let mut out = Vec::new();
    be32(&mut out, 0);
    be32(&mut out, 0);
    let short: Vec<u8> = name.bytes().filter(u8::is_ascii).collect();
    out.push(short.len() as u8);
    out.extend_from_slice(&short);
    while out.len() % 4 != 0 {
        out.push(0);
    }
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut luni = Vec::new();
    be32(&mut luni, units.len() as u32);
    for u in units {
        be16(&mut luni, u);
    }
    out.extend_from_slice(b"8BIMluni");
    be32(&mut out, luni.len() as u32);
    out.extend_from_slice(&luni);
    if let Some(kind) = section {
        out.extend_from_slice(b"8BIMlsct");
        be32(&mut out, 4);
        be32(&mut out, kind);
    }
    out
}

/// What one record holds, for the writer.
struct Written {
    name: &'static str,
    at: (i32, i32),
    size: (i32, i32),
    channels: Vec<(i16, Vec<u8>)>,
    hidden: bool,
    blend: &'static [u8; 4],
    opacity: u8,
    clipping: bool,
    section: Option<u32>,
}

fn written(layer: &Layer) -> Written {
    let empty = || vec![(-1, vec![0, 0]), (0, vec![0, 0])];
    match layer {
        Layer::Pixels {
            name,
            at,
            size,
            colour,
            hidden,
            packed,
        } => {
            let (w, h) = (size.0 as usize, size.1 as usize);
            let channels = [
                (-1, colour[3]),
                (0, colour[0]),
                (1, colour[1]),
                (2, colour[2]),
            ]
            .into_iter()
            .map(|(id, v)| (id, channel(v, w, h, *packed)))
            .collect();
            Written {
                name,
                at: *at,
                size: *size,
                channels,
                hidden: *hidden,
                blend: b"norm",
                opacity: 255,
                clipping: false,
                section: None,
            }
        }
        Layer::Blended(name, blend, opacity) => Written {
            name,
            at: (0, 0),
            size: (2, 2),
            channels: [-1, 0, 1, 2]
                .into_iter()
                .map(|id| (id, channel(if id < 0 { 255 } else { 128 }, 2, 2, false)))
                .collect(),
            hidden: false,
            blend,
            opacity: *opacity,
            clipping: false,
            section: None,
        },
        Layer::Clipping(name, at, size) => {
            let (w, h) = (size.0 as usize, size.1 as usize);
            Written {
                name,
                at: *at,
                size: *size,
                channels: [(-1, 255), (0, 255), (1, 0), (2, 0)]
                    .into_iter()
                    .map(|(id, v)| (id, channel(v, w, h, true)))
                    .collect(),
                hidden: false,
                blend: b"norm",
                opacity: 255,
                clipping: true,
                section: None,
            }
        }
        Layer::Divider => Written {
            name: "</Layer group>",
            at: (0, 0),
            size: (0, 0),
            channels: empty(),
            hidden: false,
            blend: b"norm",
            opacity: 255,
            clipping: false,
            section: Some(3),
        },
        Layer::Folder(name) => Written {
            name,
            at: (0, 0),
            size: (0, 0),
            channels: empty(),
            hidden: false,
            blend: b"pass",
            opacity: 255,
            clipping: false,
            section: Some(1),
        },
    }
}

fn psd(width: u32, height: u32, layers: &[Layer]) -> Vec<u8> {
    let mut records = Vec::new();
    let mut data = Vec::new();
    for layer in layers {
        let l = written(layer);
        let (x, y, w, h) = (l.at.0, l.at.1, l.size.0, l.size.1);
        for v in [y, x, y + h, x + w] {
            records.extend_from_slice(&v.to_be_bytes());
        }
        be16(&mut records, l.channels.len() as u16);
        for (id, bytes) in &l.channels {
            records.extend_from_slice(&id.to_be_bytes());
            be32(&mut records, bytes.len() as u32);
        }
        records.extend_from_slice(b"8BIM");
        records.extend_from_slice(l.blend);
        records.extend_from_slice(&[
            l.opacity,
            u8::from(l.clipping),
            if l.hidden { 2 } else { 0 },
            0,
        ]);
        let extra = extra(l.name, l.section);
        be32(&mut records, extra.len() as u32);
        records.extend_from_slice(&extra);
        for (_, bytes) in l.channels {
            data.extend_from_slice(&bytes);
        }
    }
    let mut info = Vec::new();
    info.extend_from_slice(&(layers.len() as i16).to_be_bytes());
    info.extend_from_slice(&records);
    info.extend_from_slice(&data);
    let mut out = Vec::new();
    out.extend_from_slice(b"8BPS");
    be16(&mut out, 1);
    out.extend_from_slice(&[0; 6]);
    be16(&mut out, 3);
    be32(&mut out, height);
    be32(&mut out, width);
    be16(&mut out, 8);
    be16(&mut out, 3);
    be32(&mut out, 0);
    be32(&mut out, 0);
    be32(&mut out, info.len() as u32 + 4);
    be32(&mut out, info.len() as u32);
    out.extend_from_slice(&info);
    // The merged picture, which the reader skips.
    be16(&mut out, 0);
    out
}

fn parts(bytes: &[u8]) -> Vec<Part> {
    let Ok((source, imported)) = import_any(bytes, "Test") else {
        panic!("the PSD imports");
    };
    assert_eq!(source, Source::Psd);
    let AvatarBody::Rig(rig) = imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    rig.parts
}

#[test]
fn layers_become_parts_at_their_places_with_guessed_roles() {
    let file = psd(
        200,
        100,
        &[
            pixels("Тіло", (10, 20), (50, 40), [200, 0, 0, 255]),
            pixels("Рот відкритий", (30, 30), (8, 4), [0, 0, 0, 255]),
            Layer::Pixels {
                name: "sketch",
                at: (0, 0),
                size: (200, 100),
                colour: [0, 0, 0, 255],
                hidden: true,
                packed: false,
            },
        ],
    );
    let parts = parts(&file);
    assert_eq!(parts.len(), 2);
    let body = &parts[0];
    assert_eq!(body.name, "Тіло");
    // The part's place is the middle of its picture on the canvas.
    assert_eq!((body.x, body.y), (35.0, 40.0));
    let mouth = &parts[1];
    assert_eq!(mouth.mouth, Visibility::Open);
    assert!(mouth.z > body.z, "later records draw on top");
}

#[test]
fn a_clipping_layer_hangs_from_the_layer_under_it_and_shows_only_on_it() {
    let file = psd(
        100,
        100,
        &[
            // Nothing under it: drawn whole, with a warning.
            Layer::Clipping("stray", (0, 0), (10, 10)),
            pixels("shirt", (10, 20), (40, 40), [0, 200, 0, 255]),
            Layer::Clipping("stripe", (0, 30), (60, 4)),
            Layer::Clipping("dots", (20, 40), (4, 4)),
            pixels("hat", (60, 0), (20, 10), [0, 0, 200, 255]),
        ],
    );
    let (_, imported) = import_any(&file, "Test").expect("imports");
    assert!(
        imported
            .warnings
            .iter()
            .any(|w| w.code == WarningCode::MasksIgnored && w.detail.contains("stray"))
    );
    let parts = parts(&file);
    let named = |n: &str| parts.iter().find(|p| p.name == n).expect(n);
    let shirt = named("shirt");
    assert_eq!((shirt.parent.as_deref(), shirt.clip), (None, false));
    // Both clipping layers above the shirt clip to it, placed from its middle (30, 40).
    for (name, at) in [("stripe", (0.0, -8.0)), ("dots", (-8.0, 2.0))] {
        let p = named(name);
        assert_eq!(p.parent.as_deref(), Some(shirt.id.as_str()), "{name}");
        assert!(p.clip, "{name}");
        assert_eq!((p.x, p.y), at, "{name}");
    }
    assert_eq!((named("stray").clip, named("hat").clip), (false, false));
    assert_eq!(named("hat").parent, None);
}

#[test]
fn folders_hold_the_layers_between_their_divider_and_their_record() {
    let file = psd(
        100,
        100,
        &[
            pixels("body", (0, 0), (10, 10), [1, 2, 3, 255]),
            Layer::Divider,
            pixels("eyes open", (5, 5), (2, 2), [4, 5, 6, 255]),
            pixels("eyes closed", (5, 5), (2, 2), [7, 8, 9, 255]),
            Layer::Folder("Eyes"),
            pixels("hair", (0, 0), (10, 3), [9, 9, 9, 255]),
        ],
    );
    let parts = parts(&file);
    let Some(folder) = parts.iter().find(|p| p.name == "Eyes") else {
        panic!("the folder is there");
    };
    assert!(folder.image.is_none());
    let inside: Vec<&str> = parts
        .iter()
        .filter(|p| p.parent.as_deref() == Some(folder.id.as_str()))
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(inside, ["eyes open", "eyes closed"]);
    let Some(hair) = parts.iter().find(|p| p.name == "hair") else {
        panic!("the hair is there");
    };
    assert!(hair.parent.is_none());
    assert!(hair.wobble.is_some());
}

#[test]
fn pixels_come_through_with_their_colours() {
    let file = psd(
        64,
        64,
        &[pixels("dot", (3, 4), (300, 2), [10, 20, 30, 200])],
    );
    let Ok((_, imported)) = import_any(&file, "Test") else {
        panic!("imports");
    };
    let Some(png) = imported.archive.images.values().next() else {
        panic!("a picture");
    };
    let Ok(picture) = image::load_from_memory(png) else {
        panic!("a PNG");
    };
    let picture = picture.into_rgba8();
    assert_eq!(picture.dimensions(), (300, 2));
    assert_eq!(picture.get_pixel(150, 1).0, [10, 20, 30, 200]);
}

#[test]
fn damaged_and_unsupported_files_get_clear_errors() {
    let file = psd(10, 10, &[pixels("a", (0, 0), (4, 4), [1, 1, 1, 255])]);
    // Cut short anywhere: an error, never a panic.
    for end in [4, 20, 40, 80, file.len() - 10] {
        assert!(import_any(&file[..end], "Test").is_err(), "cut at {end}");
    }
    // 16-bit colour is not read.
    let mut deep = file.clone();
    deep[22..24].copy_from_slice(&16u16.to_be_bytes());
    assert!(matches!(
        import_any(&deep, "Test"),
        Err(ImportError::BadDrawing(_))
    ));
    // A huge canvas is refused before anything else is read.
    let mut huge = file;
    huge[14..18].copy_from_slice(&100_000u32.to_be_bytes());
    assert!(matches!(
        import_any(&huge, "Test"),
        Err(ImportError::TooLarge(_))
    ));
}

#[test]
fn a_file_with_only_the_merged_picture_says_so() {
    let file = psd(10, 10, &[]);
    assert!(matches!(
        import_any(&file, "Test"),
        Err(ImportError::BadDrawing(_))
    ));
}

#[test]
fn blend_modes_and_opacity_come_along() {
    let file = psd(
        10,
        10,
        &[
            Layer::Blended("shade", b"mul ", 255),
            Layer::Blended("glow", b"lddg", 128),
            Layer::Blended("light", b"scrn", 255),
            Layer::Blended("odd", b"diff", 255),
        ],
    );
    let parts = parts(&file);
    let by = |name: &str| parts.iter().find(|p| p.name == name).expect(name);
    assert_eq!(by("shade").blend, fluxtuber_format::Blend::Multiply);
    assert_eq!(by("glow").blend, fluxtuber_format::Blend::Add);
    assert!((by("glow").opacity - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(by("light").blend, fluxtuber_format::Blend::Screen);
    assert_eq!(
        by("odd").blend,
        fluxtuber_format::Blend::Normal,
        "difference is not drawn"
    );
}

#[test]
fn a_damaged_psd_never_crashes_the_import() {
    let mut dice = crate::damaged::Dice(0x0070_7364);
    let base = psd(
        64,
        48,
        &[
            pixels("Тіло", (4, 6), (20, 10), [200, 0, 0, 255]),
            Layer::Pixels {
                name: "Рот",
                at: (8, 8),
                size: (12, 6),
                colour: [0, 0, 0, 255],
                hidden: false,
                packed: true,
            },
            Layer::Divider,
            pixels("Очі", (2, 2), (4, 4), [4, 5, 6, 255]),
            Layer::Folder("Голова"),
        ],
    );
    for round in 0..crate::damaged::rounds() * 4 {
        let mut bytes = base.clone();
        dice.damage(&mut bytes);
        crate::damaged::survives(&bytes, &format!("PSD round {round}"));
    }
}
