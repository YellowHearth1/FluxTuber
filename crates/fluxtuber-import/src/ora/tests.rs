use std::io::Write;

use super::*;
use crate::bundle::{Source, import_any};
use fluxtuber_format::{AvatarBody, Visibility};

/// A filled PNG of this size.
fn sized(w: u32, h: u32) -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(w, h, image::Rgba([90, 60, 30, 255]));
    let mut out = Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    out.into_inner()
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
    <stack name="Рот" x="10" y="20" opacity="0.8">
      <layer name="Рот відкритий" src="data/open.png" x="400" y="500"/>
      <layer name="Рот закритий" src="data/shut.png" x="400" y="500" opacity="0.5"/>
    </stack>
    <layer name="Очі заплющені" src="data/blink.png" x="300" y="300" composite-op="svg:multiply"/>
    <layer name="Волосся" src="data/hair.png" x="100" y="50" composite-op="svg:color-dodge"/>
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
    assert_eq!(by("Рот закритий").opacity, 0.5, "layer opacity is kept");
    assert_eq!(by("Очі заплющені").blend, fluxtuber_format::Blend::Multiply);
    assert_eq!(
        by("Волосся").blend,
        fluxtuber_format::Blend::Normal,
        "an unknown mode is normal"
    );
    assert_eq!(by("Тіло").opacity, 1.0);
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

#[test]
fn canvas_sized_layers_are_trimmed_to_what_is_drawn_and_empty_ones_dropped() {
    // A 100 × 80 layer with a 10 × 6 dot at 40, 30, as GIMP saves layers.
    let mut big = image::RgbaImage::new(100, 80);
    for y in 30..36 {
        for x in 40..50 {
            big.put_pixel(x, y, image::Rgba([1, 2, 3, 255]));
        }
    }
    let mut dot = Cursor::new(Vec::new());
    big.write_to(&mut dot, image::ImageFormat::Png)
        .expect("png");
    let mut empty = Cursor::new(Vec::new());
    image::RgbaImage::new(100, 80)
        .write_to(&mut empty, image::ImageFormat::Png)
        .expect("png");
    let stack = r#"<image w="100" h="80"><stack>
        <layer name="empty" src="data/e.png" x="0" y="0"/>
        <layer name="dot" src="data/d.png" x="5" y="0"/>
    </stack></image>"#;
    let file = ora(
        stack,
        &[
            ("data/e.png", empty.into_inner()),
            ("data/d.png", dot.into_inner()),
        ],
    );
    let Ok((_, imported)) = import_any(&file, "Test") else {
        panic!("imports");
    };
    let AvatarBody::Rig(rig) = imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    assert_eq!(rig.parts.len(), 1, "the empty layer adds no part");
    let dot = &rig.parts[0];
    assert_eq!((dot.pivot_x, dot.pivot_y), (5.0, 3.0));
    // Its middle on the canvas: layer offset 5 + dot left 40 + half width 5.
    assert_eq!((dot.x, dot.y), (50.0, 33.0));
}

#[test]
fn a_tail_drawn_on_its_own_layer_bends_from_the_side_of_the_body() {
    let stack = r#"<?xml version="1.0" encoding="UTF-8"?>
<image w="1000" h="800" version="0.0.5">
  <stack>
    <layer name="Тіло" src="data/body.png" x="300" y="200"/>
    <layer name="Хвіст" src="data/tail.png" x="700" y="500"/>
    <layer name="Tail on the left" src="data/left.png" x="50" y="350"/>
    <layer name="Details" src="data/details.png" x="400" y="100"/>
  </stack>
</image>"#;
    let bytes = ora(
        stack,
        &[
            ("data/body.png", sized(400, 400)),
            ("data/tail.png", sized(250, 60)),
            ("data/left.png", sized(200, 40)),
            ("data/details.png", sized(50, 50)),
        ],
    );
    let (_, imported) = import_any(&bytes, "Лис").expect("imported");
    let AvatarBody::Rig(rig) = &imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    let by = |n: &str| rig.parts.iter().find(|p| p.name == n).expect(n);
    let tail = by("Хвіст");
    assert!(tail.wobble.is_none(), "it bends, not sways");
    assert!(
        tail.bend
            .as_ref()
            .is_some_and(|b| b.is_valid() && b.wag.is_some()),
        "and wags softly"
    );
    // Its left edge is nearest the middle of the canvas: the root, half way down.
    assert_eq!(
        (tail.pivot_x, tail.pivot_y, tail.x, tail.y),
        (0.0, 30.0, 700.0, 530.0)
    );
    let left = by("Tail on the left");
    assert_eq!(
        (left.pivot_x, left.pivot_y),
        (200.0, 20.0),
        "the root on its right"
    );
    assert!(by("Details").bend.is_none(), "«details» is not a tail");
    assert!(by("Тіло").bend.is_none());
}

#[test]
fn a_damaged_openraster_drawing_never_crashes_the_import() {
    let mut dice = crate::damaged::Dice(0x006f_7261);
    let names = ["sketch", "open", "shut", "blink", "hair", "body"];
    let picture = sized(12, 8);
    for round in 0..crate::damaged::rounds() {
        let mut stack = STACK.as_bytes().to_vec();
        let mut pictures: Vec<Vec<u8>> = names.iter().map(|_| picture.clone()).collect();
        if dice.below(2) == 0 {
            dice.damage(&mut stack);
        } else {
            let pick = dice.below(pictures.len());
            dice.damage(&mut pictures[pick]);
        }
        let paths: Vec<String> = names.iter().map(|n| format!("data/{n}.png")).collect();
        let files: Vec<(&str, Vec<u8>)> = paths.iter().map(String::as_str).zip(pictures).collect();
        let bytes = ora(&String::from_utf8_lossy(&stack), &files);
        crate::damaged::survives(&bytes, &format!("OpenRaster round {round}"));
    }
}

#[test]
fn the_simple_template_drawn_on_makes_a_talking_avatar() {
    use std::io::Read as _;
    let Ok(template) = super::template("uk", 720, true) else {
        panic!("the template is written");
    };
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(template.as_slice())) else {
        panic!("a zip");
    };
    let mut stack = String::new();
    zip.by_name("stack.xml")
        .expect("a stack")
        .read_to_string(&mut stack)
        .expect("text");
    // Draw on each layer as an artist would: the body fills the middle, each mouth a strip.
    let drawn = |from: (u32, u32), to: (u32, u32)| {
        let mut picture = image::RgbaImage::new(720, 720);
        for y in from.1..to.1 {
            for x in from.0..to.0 {
                picture.put_pixel(x, y, image::Rgba([200, 120, 90, 255]));
            }
        }
        let mut out = Cursor::new(Vec::new());
        picture
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("png");
        out.into_inner()
    };
    let file = ora(
        &stack,
        &[
            ("data/layer0.png", drawn((330, 420), (390, 450))),
            ("data/layer1.png", drawn((330, 430), (390, 436))),
            ("data/layer2.png", drawn((200, 150), (520, 700))),
        ],
    );
    let Ok((_, imported)) = import_any(&file, "First") else {
        panic!("imports");
    };
    let AvatarBody::Rig(rig) = imported.archive.manifest.avatar else {
        panic!("a rig");
    };
    let mouths: Vec<Visibility> = rig.parts.iter().map(|p| p.mouth).collect();
    assert_eq!(rig.parts.len(), 3);
    assert!(mouths.contains(&Visibility::Open) && mouths.contains(&Visibility::Closed));
}
