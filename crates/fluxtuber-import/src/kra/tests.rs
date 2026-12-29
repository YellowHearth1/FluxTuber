use std::io::Write;

use super::*;
use crate::bundle::{Source, import_any};

const TILE: usize = 64;

/// One tile, stored uncompressed (flag 0), filled with one colour inside a box.
fn tile(color: [u8; 4], inside: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let n = TILE * TILE;
    let mut planar = vec![0u8; n * 4];
    for y in 0..TILE {
        for x in 0..TILE {
            if inside(x, y) {
                let p = y * TILE + x;
                // Blue, green, red, alpha planes.
                planar[p] = color[2];
                planar[n + p] = color[1];
                planar[2 * n + p] = color[0];
                planar[3 * n + p] = color[3];
            }
        }
    }
    let mut body = vec![0u8];
    body.extend_from_slice(&planar);
    body
}

fn layer_file(tiles: &[(i32, i32, Vec<u8>)]) -> Vec<u8> {
    let mut out = format!(
        "VERSION 2\nTILEWIDTH 64\nTILEHEIGHT 64\nPIXELSIZE 4\nDATA {}\n",
        tiles.len()
    )
    .into_bytes();
    for (x, y, body) in tiles {
        out.extend_from_slice(format!("{x},{y},LZF,{}\n", body.len()).as_bytes());
        out.extend_from_slice(body);
    }
    out
}

fn kra(maindoc: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).expect("mimetype");
        zip.write_all(MIMETYPE.as_bytes()).expect("write");
        zip.start_file("maindoc.xml", stored).expect("maindoc");
        zip.write_all(maindoc.as_bytes()).expect("write");
        for (name, bytes) in files {
            zip.start_file(*name, stored).expect("layer");
            zip.write_all(bytes).expect("write");
        }
        zip.finish().expect("finish");
    }
    out
}

const MAINDOC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE DOC PUBLIC '-//KDE//DTD krita 2.0//EN' 'http://www.calligra.org/DTD/krita-2.0.dtd'>
<DOC xmlns="http://www.calligra.org/DTD/krita" syntaxVersion="2.0">
 <IMAGE width="400" height="300" name="Кіт" colorspacename="RGBA">
  <layers>
   <layer name="рот відкритий" nodetype="paintlayer" filename="layer3" x="100" y="200"
          visible="1" opacity="255" compositeop="color_dodge" colorspacename="RGBA"/>
   <layer name="голова" nodetype="grouplayer" x="0" y="0" visible="1" opacity="200">
    <layers>
     <layer name="ескіз" nodetype="paintlayer" filename="layer5" x="0" y="0" visible="0"
            colorspacename="RGBA"/>
     <layer name="очі заплющені" nodetype="paintlayer" filename="layer4" x="0" y="0"
            visible="1" opacity="128" compositeop="multiply" colorspacename="RGBA"/>
    </layers>
   </layer>
   <layer name="тло" nodetype="filllayer" x="0" y="0" visible="1"/>
   <layer name="тіло" nodetype="paintlayer" filename="layer2" x="0" y="0" visible="1"
          colorspacename="RGBA"/>
  </layers>
 </IMAGE>
</DOC>"#;

fn files() -> Vec<(&'static str, Vec<u8>)> {
    // The body: a red box from (10, 20) to (29, 39) inside the first tile, and a second tile
    // to its right that is empty.
    let body = layer_file(&[
        (
            0,
            0,
            tile([200, 30, 30, 255], |x, y| {
                (10..30).contains(&x) && (20..40).contains(&y)
            }),
        ),
        (64, 0, tile([0, 0, 0, 0], |_, _| false)),
    ]);
    let mouth = layer_file(&[(0, 0, tile([90, 20, 20, 255], |_, y| y < 8))]);
    let eyes = layer_file(&[(64, 64, tile([0, 0, 0, 255], |x, _| x < 4))]);
    vec![
        ("Кіт/layers/layer2", body),
        ("Кіт/layers/layer3", mouth),
        ("Кіт/layers/layer4", eyes),
    ]
}

#[test]
fn a_krita_drawing_becomes_parts_where_they_were_drawn() {
    let bytes = kra(MAINDOC, &files());
    let (source, imported) = import_any(&bytes, "Кіт").expect("imports");
    assert_eq!(source, Source::Krita);
    let m = &imported.archive.manifest;
    assert_eq!((m.canvas.width, m.canvas.height), (400, 300));
    let fluxtuber_format::AvatarBody::Rig(rig) = &m.avatar else {
        panic!("a rig");
    };
    let names: Vec<&str> = rig.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["тіло", "голова", "очі заплющені", "рот відкритий"],
        "bottom first"
    );
    let body = &rig.parts[0];
    // Trimmed to the 20 × 20 box; its middle is the pivot and the part's place.
    assert_eq!((body.pivot_x, body.pivot_y), (10.0, 10.0));
    assert_eq!((body.x, body.y), (20.0, 30.0));
    let mouth = &rig.parts[3];
    assert_eq!(mouth.mouth, fluxtuber_format::Visibility::Open);
    assert_eq!(
        mouth.blend,
        fluxtuber_format::Blend::Normal,
        "an unknown mode is normal"
    );
    assert_eq!((mouth.x, mouth.y), (132.0, 204.0));
    let eyes = &rig.parts[2];
    assert_eq!(eyes.blend, fluxtuber_format::Blend::Multiply);
    assert!(
        (eyes.opacity - 128.0 / 255.0).abs() < 1e-6,
        "{}",
        eyes.opacity
    );
    assert_eq!(eyes.parent.as_deref(), Some(rig.parts[1].id.as_str()));
    assert_eq!((eyes.x, eyes.y), (66.0, 96.0));
    let png = &imported.archive.images[body.image.as_deref().expect("picture")];
    let picture = image::load_from_memory(png).expect("png").into_rgba8();
    assert_eq!(picture.dimensions(), (20, 20));
    assert_eq!(picture.get_pixel(0, 0).0, [200, 30, 30, 255]);
    let codes: Vec<WarningCode> = imported.warnings.iter().map(|w| w.code.clone()).collect();
    for code in [
        WarningCode::HiddenLayersSkipped,
        WarningCode::OpacityIgnored,
        WarningCode::BlendModeIgnored,
        WarningCode::UnsupportedLayersSkipped,
    ] {
        assert!(codes.contains(&code), "{code:?} in {codes:?}");
    }
}

#[test]
fn a_layer_that_inherits_alpha_is_clipped_to_the_layer_under_it() {
    // Krita saves «Inherit Alpha» as the alpha channel switched off: channelflags 1110.
    let maindoc = MAINDOC
        .replace(
            r#"name="рот відкритий" nodetype="paintlayer""#,
            r#"name="рот відкритий" channelflags="1110" nodetype="paintlayer""#,
        )
        .replace(r#"compositeop="color_dodge""#, r#"compositeop="normal""#);
    let bytes = kra(&maindoc, &files());
    let (_, imported) = import_any(&bytes, "Кіт").expect("imports");
    let fluxtuber_format::AvatarBody::Rig(rig) = &imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    let named = |n: &str| rig.parts.iter().find(|p| p.name == n).expect(n);
    let mouth = named("рот відкритий");
    let body = named("тіло");
    assert!(mouth.clip, "{mouth:?}");
    // Clipped as a clipping layer is: to the nearest picture under it, past the group.
    assert_eq!(mouth.parent.as_deref(), Some(body.id.as_str()));
    assert!(!body.clip && !named("голова").clip);
    // Other switched-off channels are not «Inherit Alpha».
    let red_off = MAINDOC.replace(
        r#"name="рот відкритий" nodetype="paintlayer""#,
        r#"name="рот відкритий" channelflags="0111" nodetype="paintlayer""#,
    );
    let (_, imported) = import_any(&kra(&red_off, &files()), "Кіт").expect("imports");
    let fluxtuber_format::AvatarBody::Rig(rig) = &imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    assert!(rig.parts.iter().all(|p| !p.clip));
}

#[test]
fn lzf_copies_literals_and_overlapping_back_references() {
    // "ab" as a literal run, then a back reference of length 4 one byte back: "abbbbb".
    let packed = [1, b'a', b'b', 0b0100_0000, 0];
    assert_eq!(tiles::lzf(&packed, 6).expect("unpacks"), b"abbbbb");
    assert!(
        tiles::lzf(&[0b0010_0000, 5], 8).is_err(),
        "reference before the start"
    );
    assert!(tiles::lzf(&[3, b'a'], 8).is_err(), "literal past the end");
}

#[test]
fn unsafe_layer_paths_are_refused() {
    let doc = MAINDOC.replace("filename=\"layer2\"", "filename=\"../../etc\"");
    let bytes = kra(&doc, &files());
    assert!(import_any(&bytes, "Кіт").is_err());
}

#[test]
fn a_damaged_krita_drawing_never_crashes_the_import() {
    let mut dice = crate::damaged::Dice(0x006b_7261);
    let base = files();
    for round in 0..crate::damaged::rounds() {
        let mut files = base.clone();
        let mut maindoc = MAINDOC.as_bytes().to_vec();
        match dice.below(3) {
            0 => dice.damage(&mut maindoc),
            1 => {
                // A tile that says it is compressed, which sends its bytes through LZF.
                let pick = dice.below(files.len());
                let layer = &mut files[pick].1;
                if let Some(at) = layer.windows(4).position(|w| w == b"LZF,")
                    && let Some(nl) = layer[at..].iter().position(|b| *b == b'\n')
                {
                    layer[at + nl + 1] = 1;
                }
                dice.damage(layer);
            }
            _ => {
                let pick = dice.below(files.len());
                dice.damage(&mut files[pick].1);
            }
        }
        let bytes = kra(&String::from_utf8_lossy(&maindoc), &files);
        crate::damaged::survives(&bytes, &format!("Krita round {round}"));
    }
}
