//! Screenshot mode (`APP_SCREENSHOT=out.png`): saves the window as a PNG for checks.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Writes the window picture as an RGBA PNG.
pub fn save(path: &Path, shot: &iced::window::Screenshot) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&shot.rgba)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}
