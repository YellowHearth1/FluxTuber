//! A ready drawing to start from: an empty OpenRaster file with one layer per part, named so
//! that FluxTuber knows what each part does. Krita, GIMP and MyPaint open it; the artist draws
//! on the layers and brings the saved file back in.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::MIMETYPE;
use crate::error::ImportError;
use crate::layered::bad;

/// The canvas the guide suggests when none is picked: square, big enough for a sharp stream
/// overlay.
pub const TEMPLATE_SIDE: u32 = 1080;

/// The canvases an artist can pick, by the stream they draw for: 720p, 1080p, 2K, 4K and 8K.
pub const TEMPLATE_SIDES: [u32; 5] = [720, 1080, 1440, 2160, 4320];

/// Layer names from the top down, in Ukrainian and English. The importer guesses each part's
/// role from these words, so they must stay recognisable to `LayerRole::guess`.
const UK: [&str; 7] = [
    "рот відкритий",
    "рот закритий",
    "очі заплющені",
    "очі відкриті",
    "волосся",
    "тіло",
    "хвіст",
];
const EN: [&str; 7] = [
    "mouth open",
    "mouth closed",
    "eyes closed",
    "eyes open",
    "hair",
    "body",
    "tail",
];

/// The simple template's layers: the whole character on one layer, and the two mouths.
const UK_SIMPLE: [&str; 3] = ["рот відкритий", "рот закритий", "тіло"];
const EN_SIMPLE: [&str; 3] = ["mouth open", "mouth closed", "body"];

/// An empty, see-through picture of the canvas size.
fn empty_png(side: u32) -> Result<Vec<u8>, ImportError> {
    let picture = image::RgbaImage::new(side, side);
    let mut out = Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| bad(e.to_string()))?;
    Ok(out.into_inner())
}

/// Escapes text for an XML attribute.
fn attr(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The template's layer names from the top down, by language code ("uk" or anything else for
/// English). `simple` gives the short one: the body and two mouths, for a first avatar.
pub fn template_layers(lang: &str, simple: bool) -> &'static [&'static str] {
    match (lang.starts_with("uk"), simple) {
        (true, false) => &UK,
        (false, false) => &EN,
        (true, true) => &UK_SIMPLE,
        (false, true) => &EN_SIMPLE,
    }
}

/// The template as `.ora` bytes, `side` pixels square. A side that is not one of
/// [`TEMPLATE_SIDES`] gives the usual [`TEMPLATE_SIDE`].
pub fn template(lang: &str, side: u32, simple: bool) -> Result<Vec<u8>, ImportError> {
    let side = if TEMPLATE_SIDES.contains(&side) {
        side
    } else {
        TEMPLATE_SIDE
    };
    let names = template_layers(lang, simple);
    let mut stack = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <image w=\"{side}\" h=\"{side}\" version=\"0.0.5\">\n  <stack>\n"
    );
    for (i, name) in names.iter().enumerate() {
        stack.push_str(&format!(
            "    <layer name=\"{}\" src=\"data/layer{i}.png\" x=\"0\" y=\"0\" opacity=\"1.0\" visibility=\"visible\"/>\n",
            attr(name)
        ));
    }
    stack.push_str("  </stack>\n</image>\n");
    let empty = empty_png(side)?;
    let broken = |e: zip::result::ZipError| bad(e.to_string());
    let io = |e: std::io::Error| bad(e.to_string());
    let mut out = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut out);
        // The mimetype comes first and uncompressed, as the format asks.
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).map_err(broken)?;
        zip.write_all(MIMETYPE.as_bytes()).map_err(io)?;
        zip.start_file("stack.xml", packed).map_err(broken)?;
        zip.write_all(stack.as_bytes()).map_err(io)?;
        for i in 0..names.len() {
            zip.start_file(format!("data/layer{i}.png"), packed)
                .map_err(broken)?;
            zip.write_all(&empty).map_err(io)?;
        }
        zip.start_file("mergedimage.png", packed).map_err(broken)?;
        zip.write_all(&empty).map_err(io)?;
        zip.finish().map_err(broken)?;
    }
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use fluxtuber_format::builder::LayerRole;

    use super::*;

    #[test]
    fn the_simple_template_has_a_body_and_two_mouths() {
        for lang in ["uk", "en"] {
            let roles: Vec<LayerRole> = template_layers(lang, true)
                .iter()
                .map(|n| LayerRole::guess(n))
                .collect();
            assert_eq!(
                roles,
                [
                    LayerRole::MouthOpen,
                    LayerRole::MouthClosed,
                    LayerRole::Always
                ],
                "{lang}"
            );
        }
    }

    #[test]
    fn the_template_names_guess_every_role_it_promises() {
        for lang in ["uk", "en"] {
            let names = template_layers(lang, false);
            let roles: Vec<LayerRole> = names.iter().map(|n| LayerRole::guess(n)).collect();
            assert_eq!(
                roles,
                [
                    LayerRole::MouthOpen,
                    LayerRole::MouthClosed,
                    LayerRole::EyesClosed,
                    LayerRole::EyesOpen,
                    LayerRole::Always,
                    LayerRole::Always,
                    LayerRole::Always,
                ],
                "{lang}"
            );
            assert!(fluxtuber_format::builder::guess_sway(names[4]), "{lang}");
            // The tail at the bottom, behind the body, bends once something is drawn on it.
            assert!(fluxtuber_format::builder::guess_tail(names[6]), "{lang}");
        }
    }

    #[test]
    fn the_template_is_an_openraster_file_with_nothing_drawn_yet() {
        for simple in [false, true] {
            let Ok(bytes) = template("uk", 1080, simple) else {
                panic!("the template is written");
            };
            let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes.as_slice())) else {
                panic!("a zip");
            };
            assert!(super::super::looks_like_ora(&mut zip));
            assert_eq!(zip.len(), 3 + template_layers("uk", simple).len());
            // Nothing is drawn, so importing it says so instead of making an empty avatar.
            assert!(matches!(
                crate::import_any(&bytes, "Test"),
                Err(ImportError::NothingToShow)
            ));
        }
    }

    #[test]
    fn the_template_has_the_picked_size() {
        for (asked, want) in [(720, 720), (4320, 4320), (999, TEMPLATE_SIDE)] {
            let Ok(bytes) = template("en", asked, false) else {
                panic!("the template is written");
            };
            let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes.as_slice())) else {
                panic!("a zip");
            };
            let mut stack = String::new();
            let Ok(mut entry) = zip.by_name("stack.xml") else {
                panic!("a stack");
            };
            std::io::Read::read_to_string(&mut entry, &mut stack).ok();
            assert!(
                stack.contains(&format!("w=\"{want}\" h=\"{want}\"")),
                "{asked}: {stack}"
            );
        }
    }
}
