//! Scene layouts (`scenes.json`): where each person stands on one OBS scene, for an overlay
//! link with `?layout=name`. People without a place stand in the usual row.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Library, LibraryError, io_err, write_atomically};

/// Most layouts kept.
pub const MAX_LAYOUTS: usize = 20;
/// Most people placed on one layout.
pub const MAX_PLACES: usize = 64;
/// Smallest and biggest size of one avatar, against the link's `?size`.
pub const SIZES: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// Where one person stands: the middle of their avatar's bottom edge, as a share of the
/// scene's width and height, and how big against the link's `?size`.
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

/// One layout: a place per person, by the id the stream list writes them with.
pub type Layout = BTreeMap<String, Place>;

/// Every layout by name.
pub type Scenes = BTreeMap<String, Layout>;

/// A name that goes into an address as it is: 1 to 32 small letters, digits and dashes.
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
}

/// A person's id as the stream list writes it: a Fluxer ID, or a linked room's person.
fn valid_person(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@.:_-".contains(&b))
}

/// Checks one layout, and rounds its numbers so the file stays small.
pub fn check(layout: &mut Layout) -> Result<(), LibraryError> {
    if layout.len() > MAX_PLACES {
        return Err(LibraryError::Invalid(format!(
            "at most {MAX_PLACES} people on one layout"
        )));
    }
    for (id, place) in layout.iter_mut() {
        if !valid_person(id) {
            return Err(LibraryError::Invalid(format!("bad person id {id:?}")));
        }
        let ok = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        if !ok(place.x) || !ok(place.y) || !place.size.is_finite() || !SIZES.contains(&place.size) {
            return Err(LibraryError::Invalid(format!(
                "a place is 0 to 1 across and down, size {} to {}",
                SIZES.start(),
                SIZES.end()
            )));
        }
        let round = |v: f32| (v * 10_000.0).round() / 10_000.0;
        *place = Place {
            x: round(place.x),
            y: round(place.y),
            size: (place.size * 100.0).round() / 100.0,
        };
    }
    Ok(())
}

/// Reads `scenes.json`; a missing file is no layouts, a broken one is said and left alone.
pub(super) fn load(dir: &std::path::Path) -> Scenes {
    let path = dir.join("scenes.json");
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            tracing::warn!("scenes.json is damaged, layouts start empty: {e}");
            Scenes::new()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Scenes::new(),
        Err(e) => {
            tracing::warn!("{}", io_err(&path)(e));
            Scenes::new()
        }
    }
}

impl Library {
    /// Every scene layout.
    pub fn scenes(&self) -> &Scenes {
        &self.scenes
    }

    /// Saves a layout under `name`, replacing one of the same name.
    pub fn set_layout(&mut self, name: &str, mut layout: Layout) -> Result<(), LibraryError> {
        if !valid_name(name) {
            return Err(LibraryError::Invalid(
                "a layout name is 1 to 32 small letters, digits and dashes".into(),
            ));
        }
        check(&mut layout)?;
        if !self.scenes.contains_key(name) && self.scenes.len() >= MAX_LAYOUTS {
            return Err(LibraryError::Invalid(format!(
                "at most {MAX_LAYOUTS} layouts"
            )));
        }
        let before = self.scenes.insert(name.to_owned(), layout);
        self.save_scenes().inspect_err(|_| {
            match before {
                Some(old) => self.scenes.insert(name.to_owned(), old),
                None => self.scenes.remove(name),
            };
        })
    }

    /// Deletes a layout; `false` when there was none.
    pub fn remove_layout(&mut self, name: &str) -> Result<bool, LibraryError> {
        let Some(old) = self.scenes.remove(name) else {
            return Ok(false);
        };
        self.save_scenes()
            .inspect_err(|_| {
                self.scenes.insert(name.to_owned(), old);
            })
            .map(|()| true)
    }

    fn save_scenes(&self) -> Result<(), LibraryError> {
        let bytes = serde_json::to_vec_pretty(&self.scenes)
            .map_err(|e| LibraryError::Invalid(e.to_string()))?;
        write_atomically(&self.dir.join("scenes.json"), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: f32, y: f32, size: f32) -> Place {
        Place { x, y, size }
    }

    #[test]
    fn names_go_into_an_address_as_they_are() {
        assert!(valid_name("duo"));
        assert!(valid_name("game-2"));
        assert!(!valid_name(""));
        assert!(!valid_name("-x"));
        assert!(!valid_name("Duo"));
        assert!(!valid_name("a b"));
        assert!(!valid_name("../x"));
        assert!(!valid_name(&"a".repeat(33)));
    }

    #[test]
    fn layouts_are_checked_and_rounded() {
        let mut ok = Layout::from([("123".into(), place(0.123_456, 1.0, 1.234_5))]);
        check(&mut ok).expect("fine");
        assert_eq!(ok["123"], place(0.1235, 1.0, 1.23));
        for bad in [
            place(-0.1, 0.5, 1.0),
            place(0.5, 1.5, 1.0),
            place(0.5, 0.5, 0.1),
            place(0.5, 0.5, f32::NAN),
            place(f32::INFINITY, 0.5, 1.0),
        ] {
            let mut l = Layout::from([("1".into(), bad)]);
            assert!(check(&mut l).is_err(), "{bad:?}");
        }
        let mut odd = Layout::from([("1<script>".into(), place(0.5, 0.5, 1.0))]);
        assert!(check(&mut odd).is_err());
        let mut many: Layout = (0..=MAX_PLACES)
            .map(|i| (i.to_string(), place(0.5, 0.5, 1.0)))
            .collect();
        assert!(check(&mut many).is_err());
    }

    #[test]
    fn layouts_are_kept_in_the_data_folder() {
        let dir = tempfile::tempdir().expect("dir");
        let mut lib = Library::open(dir.path()).expect("library");
        let layout = Layout::from([("123".into(), place(0.25, 0.9, 1.5))]);
        lib.set_layout("duo", layout.clone()).expect("saved");
        assert!(lib.set_layout("Duo", layout.clone()).is_err());
        let again = Library::open(dir.path()).expect("library");
        assert_eq!(again.scenes()["duo"], layout);
        assert!(lib.remove_layout("duo").expect("removed"));
        assert!(!lib.remove_layout("duo").expect("nothing"));
        assert!(
            Library::open(dir.path())
                .expect("library")
                .scenes()
                .is_empty()
        );
        for n in 0..MAX_LAYOUTS {
            lib.set_layout(&format!("s{n}"), Layout::new())
                .expect("room");
        }
        assert!(lib.set_layout("one-more", Layout::new()).is_err());
        lib.set_layout("s0", layout)
            .expect("an existing one may change");
    }
}
