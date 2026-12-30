//! Converts one avatar from another program into a `.fluxtuber` file.
//!
//! ```text
//! cargo run -p fluxtuber-import --example convert -- model.pngRemix model.fluxtuber
//! cargo run -p fluxtuber-import --example convert -- layers.xml out.fluxtuber pictures/
//! ```
//! For RahiTuber, the third argument is the folder with the layer pictures. Anything else the
//! studio imports (PNGTuber Plus, Krita, OpenRaster, Photoshop) goes through `import_any`. Empty
//! edges are cut as the program cuts them on import.

use std::collections::HashMap;
use std::path::Path;
use std::process::ExitCode;

use fluxtuber_import::{Imported, import_any, rahituber, remix, trim_rig};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: convert <input avatar or drawing> <output .fluxtuber> [pictures folder]");
        return ExitCode::from(2);
    }
    match run(&args) {
        Ok(imported) => {
            for w in &imported.warnings {
                eprintln!("note: {:?} {}", w.code, w.detail);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<Imported, Box<dyn std::error::Error>> {
    let input = Path::new(&args[0]);
    let bytes = std::fs::read(input)?;
    let name = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("avatar");
    let mut imported = if remix::looks_like_remix(&bytes) {
        remix::import(&bytes, name)?
    } else if rahituber::looks_like_rahituber(&bytes) {
        let folder = args
            .get(2)
            .map_or_else(|| input.with_file_name(""), |f| f.into());
        let mut pictures = HashMap::new();
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_file()
                && let Some(file) = path.file_name().and_then(|f| f.to_str())
            {
                pictures.insert(rahituber::picture_key(file), std::fs::read(&path)?);
            }
        }
        rahituber::import(&bytes, &pictures, name)?
    } else {
        import_any(&bytes, name)?.1
    };
    // The same as the program does on import: empty edges are cut, the look stays.
    let trimmed = trim_rig(&mut imported.archive);
    if trimmed.pictures > 0 {
        eprintln!(
            "trimmed {} pictures: {} pixels to {}",
            trimmed.pictures, trimmed.pixels_before, trimmed.pixels_after
        );
    }
    std::fs::write(&args[1], imported.archive.write()?)?;
    Ok(imported)
}
