//! The note shown right after an import: how many parts came in, which roles FluxTuber guessed
//! from the layer names, which parts sway, what is still missing, and what the import changed.

use fluxtuber_format::builder::LayerRole;

use crate::api::{FoundPart, Imported};
use crate::i18n::{self, t};
use crate::pages::role_name;

/// How many part names one line lists before it says how many more there are.
const NAMES_PER_LINE: usize = 4;

/// Canvases with a longer side than this get a line that offers shrinking.
const BIG: u32 = 2160;

/// «Аватар додано», what was found in the drawing, then one line for each change the import
/// made, with the names it concerns.
pub(super) fn notice(imported: &Imported) -> String {
    let mut lines = vec![t!("import-done")];
    lines.extend(found(&imported.parts));
    // A very big drawing is heavy on stream; say so and where to make it smaller.
    if let Some(c) = imported.canvas.filter(|c| c.width.max(c.height) > BIG) {
        lines.push(format!(
            "• {}",
            t!(
                "import-big",
                width = c.width.to_string(),
                height = c.height.to_string()
            )
        ));
    }
    for w in &imported.warnings {
        let id = format!("import-warn-{}", w.code.replace('_', "-"));
        if !i18n::LOADER.has(&id) {
            continue;
        }
        let what = i18n::LOADER.get(&id);
        lines.push(if w.detail.is_empty() {
            format!("• {what}")
        } else {
            format!("• {what}: {}", w.detail)
        });
    }
    lines.join("\n")
}

/// The lines about the drawn parts. Whole-picture avatars have none and get no lines.
fn found(parts: &[FoundPart]) -> Vec<String> {
    if parts.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![t!("import-parts", count = parts.len())];
    let role_of = |p: &FoundPart| p.role.as_deref().and_then(LayerRole::from_key);
    for role in LayerRole::ALL {
        if role == LayerRole::Always {
            continue;
        }
        let names: Vec<&str> = parts
            .iter()
            .filter(|p| role_of(p) == Some(role))
            .map(|p| p.name.as_str())
            .collect();
        if !names.is_empty() {
            lines.push(format!("• {}: {}", role_name(role), listed(&names)));
        }
    }
    let swaying: Vec<&str> = parts
        .iter()
        .filter(|p| p.sways)
        .map(|p| p.name.as_str())
        .collect();
    if !swaying.is_empty() {
        lines.push(format!(
            "• {}",
            t!("import-sways", names = listed(&swaying))
        ));
    }
    let has = |role| parts.iter().any(|p| role_of(p) == Some(role));
    if !has(LayerRole::MouthOpen) {
        lines.push(format!("• {}", t!("arrange-check-no-mouth")));
    }
    if !has(LayerRole::EyesClosed) {
        lines.push(format!("• {}", t!("arrange-check-no-blink")));
    }
    lines.push(t!("import-fix-hint"));
    lines
}

/// "a, b, c, d і ще 3": the first few names and how many more.
fn listed(names: &[&str]) -> String {
    let shown = names
        .iter()
        .take(NAMES_PER_LINE)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    match names.len().saturating_sub(NAMES_PER_LINE) {
        0 => shown,
        more => t!("import-and-more", names = shown, count = more),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, role: &str, sways: bool) -> FoundPart {
        FoundPart {
            name: name.into(),
            role: Some(role.into()),
            sways,
        }
    }

    #[test]
    fn the_report_names_guessed_roles_and_what_is_missing() {
        let imported = Imported {
            parts: vec![
                part("body", "always", false),
                part("mouth open", "mouth_open", false),
                part("hair", "always", true),
            ],
            ..Imported::default()
        };
        let text = notice(&imported);
        assert!(text.contains("mouth open"), "{text}");
        assert!(text.contains("hair"), "{text}");
        assert!(text.contains(&t!("arrange-check-no-blink")), "{text}");
        assert!(!text.contains(&t!("arrange-check-no-mouth")), "{text}");
    }

    #[test]
    fn a_whole_picture_avatar_gets_only_the_done_line() {
        assert_eq!(notice(&Imported::default()), t!("import-done"));
    }

    #[test]
    fn a_big_canvas_gets_a_line_about_shrinking() {
        let canvas = |width, height| Imported {
            canvas: Some(fluxtuber_format::manifest::Canvas { width, height }),
            ..Imported::default()
        };
        let text = notice(&canvas(4531, 5965));
        assert!(text.contains("4531") && text.contains("5965"), "{text}");
        assert_eq!(notice(&canvas(1080, 1080)), t!("import-done"));
    }

    #[test]
    fn long_lists_are_cut_with_a_count() {
        let names = ["a", "b", "c", "d", "e", "f"];
        let text = listed(&names);
        assert!(text.contains("a, b, c, d"), "{text}");
        assert!(!text.contains(", e"), "{text}");
        assert!(text.contains('2'), "{text}");
    }
}
