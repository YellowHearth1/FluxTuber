use std::io::Write;

use super::*;
use crate::bundle::{Source, import_any};
use fluxtuber_format::{AvatarBody, Visibility};

/// A one-pixel PNG; `sized` writes another size into its header, which is all the importer
/// reads of a picture.
const PIXEL: [u8; 68] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1,
    122, 94, 171, 63, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn sized(w: u32, h: u32) -> Vec<u8> {
    let mut png = PIXEL.to_vec();
    png[16..20].copy_from_slice(&w.to_be_bytes());
    png[20..24].copy_from_slice(&h.to_be_bytes());
    png
}

fn ora(stack: &str, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("mimetype", stored).expect("mimetype");
        zip.write_all(MIMETYPE.as_bytes()).expect("write");
        zip.start_file("stack.xml", stored).expect("stack");
        zip.write_all(stack.as_bytes()).expect("write");
        for (name, bytes) in files {
            zip.start_file(*name, stored).expect("layer");
            zip.write_all(bytes).expect("write");
        }
        zip.finish().expect("finish");
    }
    out
}

const STACK: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<image w="1000" h="800" version="0.0.5">
  <stack>
    <layer name="Ескіз" src="data/sketch.png" visibility="hidden" x="0" y="0"/>
    <stack name="Рот" x="10" y="20">
      <layer name="Рот відкритий" src="data/open.png" x="400" y="500"/>
      <layer name="Рот закритий" src="data/shut.png" x="400" y="500" opacity="0.5"/>
    </stack>
    <layer name="Очі заплющені" src="data/blink.png" x="300" y="300" composite-op="svg:multiply"/>
    <layer name="Волосся" src="data/hair.png" x="100" y="50"/>
    <layer name="Тіло" src="data/body.png" x="0" y="0"/>
  </stack>
</image>"#;

fn drawing() -> Vec<u8> {
    ora(
        STACK,
        &[
            ("data/sketch.png", sized(1000, 800)),
            ("data/open.png", sized(100, 40)),
            ("data/shut.png", sized(100, 20)),
            ("data/blink.png", sized(200, 50)),
            ("data/hair.png", sized(800, 300)),
            ("data/body.png", sized(1000, 800)),
        ],
    )
}

#[test]
fn layers_keep_their_places_roles_and_order() {
    let (source, imported) = import_any(&drawing(), "Кіт").expect("imported");
    assert_eq!(source, Source::Openraster);
    let m = &imported.archive.manifest;
    assert_eq!((m.canvas.width, m.canvas.height), (1000, 800));
    let AvatarBody::Rig(rig) = &m.avatar else {
        panic!("a rig");
    };
    let names: Vec<&str> = rig.parts.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Тіло",
            "Волосся",
            "Очі заплющені",
            "Рот",
            "Рот закритий",
            "Рот відкритий"
        ],
        "bottom first, the hidden sketch left out"
    );
    let by = |n: &str| rig.parts.iter().find(|p| p.name == n).expect(n);
    let body = by("Тіло");
    assert_eq!(
        (body.x, body.y, body.pivot_x, body.pivot_y),
        (500.0, 400.0, 500.0, 400.0)
    );
    assert!(by("Волосся").wobble.is_some(), "hair sways");
    assert_eq!(by("Очі заплющені").eyes, Visibility::Closed);
    let open = by("Рот відкритий");
    assert_eq!(open.mouth, Visibility::Open);
    assert_eq!(open.parent.as_deref(), Some(by("Рот").id.as_str()));
    assert_eq!(
        (open.x, open.y),
        (460.0, 540.0),
        "the group's offset counts"
    );
    assert_eq!(by("Рот закритий").mouth, Visibility::Closed);
    assert!(by("Рот").image.is_none(), "groups are folders");
    let codes: Vec<&WarningCode> = imported.warnings.iter().map(|w| &w.code).collect();
    assert_eq!(codes.len(), 3, "{codes:?}");
    for code in [
        WarningCode::HiddenLayersSkipped,
        WarningCode::OpacityIgnored,
        WarningCode::BlendModeIgnored,
    ] {
        assert!(codes.contains(&&code), "{code:?}");
    }
}

#[test]
fn broken_drawings_say_what_is_wrong() {
    let missing = ora(STACK, &[("data/body.png", sized(10, 10))]);
    assert!(matches!(
        import_any(&missing, "x"),
        Err(ImportError::MissingPicture(_))
    ));
    let junk = ora("<image w=\"10\" h=\"10\"><stack>", &[]);
    assert!(matches!(
        import_any(&junk, "x"),
        Err(ImportError::BadDrawing(_))
    ));
    let huge = ora(r#"<image w="99999" h="10"><stack/></image>"#, &[]);
    assert!(matches!(
        import_any(&huge, "x"),
        Err(ImportError::TooLarge(_))
    ));
    let hidden_only = ora(
        r#"<image w="10" h="10"><stack><layer src="data/a.png" visibility="hidden"/></stack></image>"#,
        &[("data/a.png", sized(10, 10))],
    );
    assert!(matches!(
        import_any(&hidden_only, "x"),
        Err(ImportError::NothingToShow)
    ));
}

#[test]
fn the_import_report_names_the_roles_it_guessed() {
    let Ok((_, imported)) = import_any(&drawing(), "Test") else {
        panic!("the drawing imports");
    };
    let found = crate::found_parts(&imported.archive);
    let role = |name: &str| found.iter().find(|p| p.name == name).and_then(|p| p.role);
    assert_eq!(role("Рот відкритий"), Some("mouth_open"));
    assert_eq!(role("Очі заплющені"), Some("eyes_closed"));
    assert_eq!(role("Тіло"), Some("always"));
    assert!(found.iter().any(|p| p.name == "Волосся" && p.sways));
    // The group «Рот» has no picture of its own, so it is not a drawn part.
    assert!(found.iter().all(|p| p.name != "Рот"));
}
