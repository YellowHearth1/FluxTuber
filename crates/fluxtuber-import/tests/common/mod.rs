//! What the importer tests share: the fixtures folder, the centres the independent Python
//! writer worked out, and FluxTuber's own centres for an imported rig.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fluxtuber_format::{AvatarArchive, AvatarBody, Part};
use fluxtuber_import::png;

pub const TOLERANCE_PX: f64 = 0.05;

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

pub fn expected(program: &str) -> HashMap<String, (f64, f64)> {
    let text = std::fs::read_to_string(fixtures().join("import_expected.json"))
        .expect("fixture should load");
    let all: serde_json::Value = serde_json::from_str(&text).expect("fixture should load");
    all[program]
        .as_object()
        .expect("fixture should load")
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                (
                    v[0].as_f64().expect("fixture should load"),
                    v[1].as_f64().expect("fixture should load"),
                ),
            )
        })
        .collect()
}

pub fn parts(archive: &AvatarArchive) -> &[Part] {
    match &archive.manifest.avatar {
        AvatarBody::Rig(rig) => &rig.parts,
        AvatarBody::Frames(_) => panic!("expected a rig"),
    }
}

/// Resting centre of each part's picture, by FluxTuber's rules (as the overlay draws it).
/// Parts with the same name get " 2", " 3" in file order, like the Python writer.
pub fn centres(archive: &AvatarArchive) -> HashMap<String, (f64, f64)> {
    let parts = parts(archive);
    let by_id: HashMap<&str, &Part> = parts.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut out = HashMap::new();
    for part in parts {
        let Some(image) = &part.image else { continue };
        let mut chain = vec![part];
        while let Some(parent) = chain.last().and_then(|p| p.parent.as_deref()) {
            chain.push(by_id[parent]);
        }
        let (mut x, mut y, mut angle, mut scale) = (0.0f64, 0.0f64, 0.0f64, 1.0f64);
        for p in chain.iter().rev() {
            let (s, c) = angle.sin_cos();
            let (lx, ly) = (f64::from(p.x), f64::from(p.y));
            x += scale * (lx * c - ly * s);
            y += scale * (lx * s + ly * c);
            angle += f64::from(p.rotation_deg).to_radians();
            scale *= f64::from(p.scale);
        }
        let (w, h) = png::size(&archive.images[image]).expect("fixture should load");
        // A sprite sheet is placed by one frame.
        let (w, h) = part.sheet.map_or((w, h), |s| (w / s.columns, h / s.rows));
        let dx = (f64::from(w) / 2.0 - f64::from(part.pivot_x)) * scale;
        let dy = (f64::from(h) / 2.0 - f64::from(part.pivot_y)) * scale;
        let (s, c) = angle.sin_cos();
        let mut name = part.name.clone();
        let mut n = 1;
        while out.contains_key(&name) {
            n += 1;
            name = format!("{} {n}", part.name);
        }
        out.insert(name, (x + dx * c - dy * s, y + dx * s + dy * c));
    }
    out
}

/// Compares centres relative to one reference part, since the canvas move shifts everything.
pub fn assert_same_layout(
    got: &HashMap<String, (f64, f64)>,
    want: &HashMap<String, (f64, f64)>,
    reference: &str,
) {
    let mut names: Vec<_> = got.keys().collect();
    names.sort();
    let mut want_names: Vec<_> = want.keys().collect();
    want_names.sort();
    assert_eq!(names, want_names, "different set of shown pictures");
    let (gx, gy) = got[reference];
    let (wx, wy) = want[reference];
    for (name, (x, y)) in got {
        let (ex, ey) = want[name];
        let (dx, dy) = ((x - gx) - (ex - wx), (y - gy) - (ey - wy));
        assert!(
            dx.abs() < TOLERANCE_PX && dy.abs() < TOLERANCE_PX,
            "{name}: off by {dx:.3}, {dy:.3}"
        );
    }
}
