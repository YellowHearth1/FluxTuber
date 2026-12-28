//! Scene layouts (`/api/layouts`, server library/scenes.rs): where each person stands on an OBS
//! scene whose overlay link has `?layout=name`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ApiError, Client};

/// Where one person stands: the middle of their avatar's bottom edge, as a share of the
/// scene's width and height, and how big against the link's size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    #[serde(default = "one")]
    pub size: f32,
}

fn one() -> f32 {
    1.0
}

/// One layout: a place per person by Fluxer ID.
pub type Layout = BTreeMap<String, Place>;

/// Smallest and biggest size against the link's size, as the server allows.
pub const SIZES: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// Whether a layout name goes into an address as it is, as the server asks.
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
}

/// A name for the address from what was typed: small letters, digits and dashes.
pub fn name_from(typed: &str) -> String {
    let mut out = String::new();
    for c in typed.trim().chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(32).collect()
}

impl Client {
    /// Saves a layout under `name`.
    pub async fn put_layout(self, name: String, places: Layout) -> Result<(), ApiError> {
        self.put::<Value>(&format!("/api/layouts/{name}"), json!({ "places": places }))
            .await
            .map(|_| ())
    }

    /// Deletes a layout.
    pub async fn delete_layout(self, name: String) -> Result<(), ApiError> {
        let url = format!("{}/api/layouts/{name}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_names_become_address_names() {
        assert_eq!(name_from("Duo"), "duo");
        assert_eq!(name_from("  Game  scene 2 "), "game-scene-2");
        assert_eq!(name_from("Сцена"), "");
        assert_eq!(name_from("x--y"), "x-y");
        assert!(valid_name(&name_from("Game scene 2")));
        assert_eq!(name_from(&"a".repeat(40)).len(), 32);
    }
}
