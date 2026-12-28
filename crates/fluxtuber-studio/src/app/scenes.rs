//! OBS page: scene layouts. The streamer drags each person to their place on a picture of the
//! scene and makes them bigger or smaller; an overlay link with the layout shows them there.

use iced::Task;

use super::{App, Message};
use crate::api::{Layout, PLACE_SIZES, Place, layout_name_from};

/// Where a person put on a layout stands first: in the middle, near the bottom.
const FIRST_PLACE: Place = Place {
    x: 0.5,
    y: 0.9,
    size: 1.0,
};

/// How much one wheel step makes an avatar bigger or smaller.
const GROW_STEP: f32 = 0.1;

/// The layout open on the OBS page.
#[derive(Debug, Default)]
pub struct Form {
    /// Its name, once one is picked or made.
    pub name: Option<String>,
    /// Its places as moved now, saved with «Зберегти».
    pub draft: Layout,
    /// The draft differs from what the server keeps.
    pub changed: bool,
    /// A new layout's name being typed.
    pub typed: String,
    /// The person being dragged, and where on their avatar they were caught, as a share of
    /// the scene.
    pub held: Option<(String, (f32, f32))>,
    /// The person picked last, drawn with a stronger edge.
    pub chosen: Option<String>,
}

/// Scene layout messages.
#[derive(Debug, Clone)]
pub enum ScenesMsg {
    /// The new layout's name changed.
    Typed(String),
    /// Make a layout with the typed name.
    Create,
    /// Open a layout.
    Pick(String),
    /// A person was caught: who, and how far the pointer is from their place.
    Grab(String, (f32, f32)),
    /// The pointer moved to this share of the scene.
    Move((f32, f32)),
    /// The pointer let go.
    Drop,
    /// The wheel turned over a person: up makes them bigger.
    Grow(String, f32),
    /// Put a person who has no place yet on the scene.
    Put(String),
    /// Take a person off the layout: they stand in the row again.
    Take(String),
    /// Save the layout.
    Save,
    /// Delete the layout.
    Delete,
    /// The copied OBS link uses the open layout, or none.
    InLink(bool),
}

/// A share of the scene kept on it.
fn on_scene(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

impl Form {
    /// Moves the held person so the point they were caught at is under the pointer.
    fn drag_to(&mut self, at: (f32, f32)) {
        let Some((id, (dx, dy))) = &self.held else {
            return;
        };
        if let Some(place) = self.draft.get_mut(id) {
            place.x = on_scene(at.0 - dx);
            place.y = on_scene(at.1 - dy);
            self.changed = true;
        }
    }

    /// Makes a person bigger (steps up) or smaller (down), within what the server keeps.
    fn grow(&mut self, id: &str, steps: f32) {
        if let Some(place) = self.draft.get_mut(id) {
            let size = place.size * (1.0 + GROW_STEP * steps.signum());
            place.size = size.clamp(*PLACE_SIZES.start(), *PLACE_SIZES.end());
            self.changed = true;
        }
    }
}

impl App {
    pub(super) fn update_scenes(&mut self, message: ScenesMsg) -> Task<Message> {
        let client = self.client.clone();
        let form = &mut self.scenes;
        match message {
            ScenesMsg::Typed(value) => {
                form.typed = value.chars().take(64).collect();
                Task::none()
            }
            ScenesMsg::Create => {
                let name = layout_name_from(&form.typed);
                if name.is_empty() {
                    return Task::none();
                }
                form.typed.clear();
                form.name = Some(name.clone());
                form.draft = Layout::new();
                form.changed = false;
                form.held = None;
                self.act(client.put_layout(name, Layout::new()))
            }
            ScenesMsg::Pick(name) => {
                form.draft = self
                    .data
                    .as_ref()
                    .and_then(|d| d.layouts.get(&name))
                    .cloned()
                    .unwrap_or_default();
                form.name = Some(name);
                form.changed = false;
                form.held = None;
                Task::none()
            }
            ScenesMsg::Grab(id, offset) => {
                form.chosen = Some(id.clone());
                form.held = Some((id, offset));
                Task::none()
            }
            ScenesMsg::Move(at) => {
                form.drag_to(at);
                Task::none()
            }
            ScenesMsg::Drop => {
                form.held = None;
                Task::none()
            }
            ScenesMsg::Grow(id, steps) => {
                form.grow(&id, steps);
                form.chosen = Some(id);
                Task::none()
            }
            ScenesMsg::Put(id) => {
                form.draft.entry(id.clone()).or_insert(FIRST_PLACE);
                form.chosen = Some(id);
                form.changed = true;
                Task::none()
            }
            ScenesMsg::Take(id) => {
                form.changed |= form.draft.remove(&id).is_some();
                Task::none()
            }
            ScenesMsg::Save => {
                let Some(name) = form.name.clone() else {
                    return Task::none();
                };
                form.changed = false;
                let places = form.draft.clone();
                self.act(client.put_layout(name, places))
            }
            ScenesMsg::Delete => {
                let Some(name) = form.name.take() else {
                    return Task::none();
                };
                form.draft.clear();
                form.changed = false;
                if self.prefs.obs_layout.as_deref() == Some(name.as_str()) {
                    self.prefs.obs_layout = None;
                    self.prefs.save();
                }
                self.act(client.delete_layout(name))
            }
            ScenesMsg::InLink(on) => {
                self.prefs.obs_layout = if on { form.name.clone() } else { None };
                self.prefs.save();
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_person_stays_on_the_scene_and_sizes_stay_allowed() {
        let mut form = Form::default();
        form.draft.insert("1".into(), FIRST_PLACE);
        form.held = Some(("1".into(), (0.05, -0.1)));
        form.drag_to((0.3, 0.6));
        let p = form.draft["1"];
        assert!((p.x - 0.25).abs() < 1e-6 && (p.y - 0.7).abs() < 1e-6);
        form.drag_to((-3.0, 9.0));
        assert_eq!((form.draft["1"].x, form.draft["1"].y), (0.0, 1.0));
        assert!(form.changed);
        for _ in 0..100 {
            form.grow("1", 1.0);
        }
        assert_eq!(form.draft["1"].size, 4.0);
        for _ in 0..100 {
            form.grow("1", -3.0);
        }
        assert_eq!(form.draft["1"].size, 0.25);
        form.grow("nobody", 1.0);
        assert_eq!(form.draft.len(), 1);
    }
}
