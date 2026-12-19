//! Reads a `.fluxtuber` file with the real reader and prints one line about it, for scripts.
//!
//! ```text
//! cargo run -p fluxtuber-format --example describe -- avatar.fluxtuber
//! ```

use std::process::ExitCode;

use fluxtuber_format::archive::AvatarArchive;
use fluxtuber_format::manifest::AvatarBody;

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: describe <avatar.fluxtuber>");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    match AvatarArchive::read(&bytes) {
        Ok(archive) => {
            let m = &archive.manifest;
            let kind = match &m.avatar {
                AvatarBody::Frames(_) => "frames".to_owned(),
                AvatarBody::Rig(rig) => format!("rig with {} parts", rig.parts.len()),
            };
            println!(
                "OK {}: {}x{}, {kind}, {} pictures",
                m.name,
                m.canvas.width,
                m.canvas.height,
                archive.images.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{path}: {e}");
            ExitCode::FAILURE
        }
    }
}
