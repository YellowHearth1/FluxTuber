//! "Прибрати тло" on the Avatars page: the background colour and three sliders of one avatar.
//! Saving writes the settings into the avatar file; the overlay redraws it by itself.

use fluxtuber_format::ChromaKey;
use iced::Task;

use super::{App, Message};

/// Ready-made background colours: green and blue screens, magenta, white paper, black.
pub const SWATCHES: [&str; 5] = ["#00ff00", "#0000ff", "#ff00ff", "#ffffff", "#000000"];

/// The settings being changed for one avatar.
#[derive(Debug, Clone)]
pub struct Draft {
    /// Library id.
    pub avatar: String,
    /// The colour as typed, `#rrggbb` once it is complete.
    pub color: String,
    /// How many similar colours go, 0..1.
    pub similarity: f32,
    /// Soft edge width, 0..0.5.
    pub smoothness: f32,
    /// Background tint removal on the edges, 0..0.5.
    pub spill: f32,
    /// Removal is switched on in the file now.
    pub saved_on: bool,
}

impl Draft {
    /// Starts from the saved settings, or from a green screen.
    pub fn new(avatar: String, saved: Option<&ChromaKey>) -> Self {
        let key = saved.cloned().unwrap_or_else(ChromaKey::green);
        Self {
            avatar,
            color: key.color,
            similarity: key.similarity,
            smoothness: key.smoothness,
            spill: key.spill,
            saved_on: saved.is_some(),
        }
    }

    /// The settings to save, or `None` while the colour is not a full `#rrggbb`.
    pub fn key(&self) -> Option<ChromaKey> {
        let key = ChromaKey {
            color: self.color.to_ascii_lowercase(),
            similarity: self.similarity,
            smoothness: self.smoothness,
            spill: self.spill,
        };
        key.validate().ok().map(|()| key)
    }
}

/// Keeps a typed colour to `#` and up to six hex digits.
pub fn clean_color(typed: &str) -> String {
    let digits: String = typed
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(6)
        .collect();
    format!("#{digits}")
}

/// Slider values arrive as floats; keep them on the 0.01 grid and in range.
fn step(value: f32, max: f32) -> f32 {
    ((value.clamp(0.0, max)) * 100.0).round() / 100.0
}

/// "Прибрати тло" messages.
#[derive(Debug, Clone)]
pub enum ChromaMsg {
    /// Open the settings of this avatar; pressing it again closes them.
    Toggle(String),
    /// Colour typed or picked.
    Color(String),
    /// Similarity slider.
    Similarity(f32),
    /// Edge softness slider.
    Smoothness(f32),
    /// Tint removal slider.
    Spill(f32),
    /// Write the settings into the avatar file.
    Save,
    /// Switch background removal off for this avatar.
    Off,
}

impl App {
    pub(super) fn update_chroma(&mut self, message: ChromaMsg) -> Task<Message> {
        if let ChromaMsg::Toggle(id) = message {
            let already = self.chroma.as_ref().is_some_and(|d| d.avatar == id);
            self.points = None;
            self.arrange = None;
            self.costumes = None;
            self.chroma = if already {
                None
            } else {
                let saved = self.data.as_ref().and_then(|d| {
                    d.avatars
                        .iter()
                        .find(|a| a.id == id)
                        .and_then(|a| a.chroma_key.clone())
                });
                Some(Draft::new(id, saved.as_ref()))
            };
            return Task::none();
        }
        let Some(draft) = self.chroma.as_mut() else {
            return Task::none();
        };
        match message {
            ChromaMsg::Toggle(_) => Task::none(),
            ChromaMsg::Color(typed) => {
                draft.color = clean_color(&typed);
                Task::none()
            }
            ChromaMsg::Similarity(v) => {
                draft.similarity = step(v, 1.0);
                Task::none()
            }
            ChromaMsg::Smoothness(v) => {
                draft.smoothness = step(v, 0.5);
                Task::none()
            }
            ChromaMsg::Spill(v) => {
                draft.spill = step(v, 0.5);
                Task::none()
            }
            ChromaMsg::Save => match draft.key() {
                Some(key) => {
                    draft.saved_on = true;
                    let id = draft.avatar.clone();
                    self.act(self.client.clone().set_chroma_key(id, Some(key)))
                }
                None => Task::none(),
            },
            ChromaMsg::Off => {
                let id = draft.avatar.clone();
                self.chroma = None;
                self.act(self.client.clone().set_chroma_key(id, None))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_colours_are_cleaned() {
        assert_eq!(clean_color("00FF00"), "#00FF00");
        assert_eq!(clean_color("#12 34 zz 56 78"), "#123456");
        assert_eq!(clean_color(""), "#");
    }

    #[test]
    fn only_full_colours_can_be_saved() {
        let mut draft = Draft::new("a".into(), None);
        assert_eq!(draft.key(), Some(ChromaKey::green()));
        assert!(!draft.saved_on);
        draft.color = "#00F".into();
        assert_eq!(draft.key(), None);
        draft.color = "#FFFFFF".into();
        assert_eq!(draft.key().map(|k| k.color), Some("#ffffff".into()));
    }

    #[test]
    fn sliders_stay_on_their_grid() {
        assert!((step(0.123_4, 1.0) - 0.12).abs() < f32::EPSILON);
        assert!((step(0.9, 0.5) - 0.5).abs() < f32::EPSILON);
        assert!(step(-1.0, 1.0).abs() < f32::EPSILON);
    }
}
