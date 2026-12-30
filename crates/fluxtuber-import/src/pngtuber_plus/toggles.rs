//! Sprites that a key shows and hides. In a save, a sprite's `toggle` holds the name of a key
//! (`"null"` for none); pressing it hides the sprite with everything under it, and pressing it
//! again brings them back. Each key becomes a FluxTuber toggle that starts on and lists the
//! sprite's part and every part under it. The keys themselves belong to the streamer's
//! settings, never to the avatar file, so they are set again in the program.

use fluxtuber_format::Toggle;
use fluxtuber_format::expression::{MAX_LISTED_PARTS, MAX_TOGGLES};

use crate::rig::Draft;

/// The key a sprite's toggle field names, when it names one.
pub(super) fn key_of(text: Option<&str>) -> Option<String> {
    let key = text?.trim();
    (!key.is_empty() && key != "null").then(|| key.chars().take(40).collect())
}

/// A toggle name from a key: `"F"` → `key-f`, `"Kp 1"` → `key-kp-1`.
fn name_for(key: &str) -> String {
    let mut name = String::from("key-");
    for c in key.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.trim_end_matches('-').chars().take(32).collect();
    name.trim_end_matches('-').to_owned()
}

/// Toggles for the parts that had a key, one per key, in the order the keys first appear.
/// `roots` holds each such part's id with its key. Returns the toggles and whether any had to
/// be left out because a limit was reached.
pub(super) fn toggles(roots: &[(String, String)], drafts: &[Draft]) -> (Vec<Toggle>, bool) {
    let mut out: Vec<Toggle> = Vec::new();
    let mut cut = false;
    for (root, key) in roots {
        let name = name_for(key);
        if name.len() <= "key-".len() {
            cut = true;
            continue;
        }
        let index = match out.iter().position(|t| t.name == name) {
            Some(i) => i,
            None if out.len() < MAX_TOGGLES => {
                out.push(Toggle {
                    name,
                    label: Some(key.clone()),
                    parts: Vec::new(),
                    on: true,
                    group: None,
                });
                out.len() - 1
            }
            None => {
                cut = true;
                continue;
            }
        };
        for id in subtree(root, drafts) {
            let parts = &mut out[index].parts;
            if parts.contains(&id) {
                continue;
            }
            if parts.len() == MAX_LISTED_PARTS {
                cut = true;
                break;
            }
            parts.push(id);
        }
    }
    (out, cut)
}

/// The part and every part under it, parents before children.
fn subtree(root: &str, drafts: &[Draft]) -> Vec<String> {
    let mut found = vec![root.to_owned()];
    let mut i = 0;
    while i < found.len() {
        let parent = found[i].clone();
        for d in drafts {
            if d.part.parent.as_deref() == Some(parent.as_str()) && !found.contains(&d.part.id) {
                found.push(d.part.id.clone());
            }
        }
        i += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_toggle_names() {
        assert_eq!(key_of(Some("null")), None);
        assert_eq!(key_of(Some("  ")), None);
        assert_eq!(key_of(None), None);
        assert_eq!(key_of(Some("F")).as_deref(), Some("F"));
        assert_eq!(name_for("F"), "key-f");
        assert_eq!(name_for("Kp 1"), "key-kp-1");
        assert_eq!(name_for("Shift+Ctrl"), "key-shift-ctrl");
        assert_eq!(name_for("Ж"), "key");
    }
}
