//! The manual effect editor (docs/effects/SPEC.md §9.4): layers, their fields and their JSON,
//! undo and redo, and saving back to the server. Built-in effects are copied first, so this
//! only opens the streamer's own effects.

use std::collections::BTreeMap;

use fluxtuber_format::effect::{self, EffectFile, read_manifest};
use iced::Task;
use iced::widget::text_editor;
use serde_json::Value;

use super::{App, Message};
use crate::api::ApiError;
use crate::fx_layers::{self, Branch, LayerPath};
use crate::i18n::t;
use crate::pages::Page;

/// Undo steps kept.
const UNDO_STEPS: usize = 100;

/// Fields the properties panel shows, per kind of layer, after the label and the start time.
pub fn fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "motion" => &["duration_ms", "easing", "part"],
        "sprite" => &["image", "duration_ms", "count", "every_ms"],
        "throw" => &[
            "image",
            "count",
            "every_ms",
            "flight_ms",
            "arc",
            "spin_deg",
            "hit_chance",
        ],
        "text" => &["text", "style", "duration_ms"],
        "sound" => &["file", "volume"],
        "costume" => &["duration_ms"],
        _ => &[],
    }
}

/// Fields that hold words, not numbers.
pub fn is_text_field(key: &str) -> bool {
    matches!(
        key,
        "label" | "image" | "file" | "text" | "style" | "easing" | "part"
    )
}

/// The open editor.
#[derive(Debug)]
pub struct FxEditor {
    pub id: String,
    pub manifest: Value,
    /// The manifest as last saved, to know whether anything changed.
    saved: Value,
    pub media: BTreeMap<String, Vec<u8>>,
    pub selected: Option<LayerPath>,
    undo: Vec<Value>,
    redo: Vec<Value>,
    /// Number fields as typed, so a half-typed number does not jump back.
    pub typed: BTreeMap<String, String>,
    /// The selected layer as JSON.
    pub json: text_editor::Content,
    pub json_error: Option<String>,
    /// Kind of layer "Додати шар" adds.
    pub add_kind: &'static str,
    /// Escape was pressed once with unsaved changes.
    pub confirm_close: bool,
    pub saving: bool,
    /// The field typed into last, so its letters make one undo step.
    typing: Option<(Option<LayerPath>, String)>,
}

impl FxEditor {
    fn new(id: String, file: EffectFile) -> Self {
        let mut editor = Self {
            id,
            manifest: file.manifest.json.clone(),
            saved: file.manifest.json,
            media: file.media,
            selected: None,
            undo: Vec::new(),
            redo: Vec::new(),
            typed: BTreeMap::new(),
            json: text_editor::Content::new(),
            json_error: None,
            add_kind: "motion",
            confirm_close: false,
            saving: false,
            typing: None,
        };
        editor.select(Some(LayerPath::top(0)));
        editor
    }

    pub fn changed(&self) -> bool {
        self.manifest != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What the checker finds wrong, in its own words, for people who edit by hand.
    pub fn problems(&self) -> Vec<String> {
        effect::check(&self.manifest)
            .problems
            .into_iter()
            .map(|p| {
                if p.at.is_empty() {
                    p.what
                } else {
                    format!("{}: {}", p.at, p.what)
                }
            })
            .collect()
    }

    /// How heavy the effect would be for OBS as it stands now, saved or not (SPEC §7).
    pub fn weight(&self) -> effect::WeightReport {
        let params: Vec<effect::Param> = self
            .manifest
            .get("params")
            .cloned()
            .and_then(|p| serde_json::from_value(p).ok())
            .unwrap_or_default();
        effect::weigh_json(&self.manifest, &params, &self.media)
    }

    /// Pictures the image field may pick: the overlay's shapes and the file's own.
    pub fn pictures(&self) -> Vec<String> {
        let mut out: Vec<String> = crate::effect_template::SHAPES
            .iter()
            .map(|s| format!("builtin:{s}"))
            .collect();
        out.extend(
            self.media
                .keys()
                .filter(|k| k.starts_with("images/"))
                .cloned(),
        );
        out
    }

    /// Sounds the file field may pick.
    pub fn sounds(&self) -> Vec<String> {
        self.media
            .keys()
            .filter(|k| k.starts_with("sounds/"))
            .cloned()
            .collect()
    }

    fn select(&mut self, path: Option<LayerPath>) {
        self.selected = path.filter(|p| fx_layers::get(&self.manifest, *p).is_some());
        self.refresh_fields();
    }

    /// Fills the number fields and the JSON box from the selected layer.
    fn refresh_fields(&mut self) {
        self.typed.clear();
        self.json_error = None;
        let layer = self
            .selected
            .and_then(|p| fx_layers::get(&self.manifest, p))
            .cloned();
        let text = layer
            .as_ref()
            .and_then(|l| serde_json::to_string_pretty(l).ok())
            .unwrap_or_default();
        self.json = text_editor::Content::with_text(&text);
        if let Some(layer) = layer {
            for key in ["at_ms"]
                .into_iter()
                .chain(fields(&kind(&layer)).iter().copied())
            {
                if !is_text_field(key) {
                    // A random range or a knob shows as its JSON; typing a number replaces it.
                    let shown = layer.get(key).map_or_else(String::new, |v| match v {
                        Value::String(knob) => knob.clone(),
                        other => other.to_string(),
                    });
                    self.typed.insert(key.to_owned(), shown);
                }
            }
        }
    }

    /// Keeps the old manifest for undo before a change. Typing into one field is one step:
    /// `field` names it, and the next letter in the same field adds no step.
    fn remember(&mut self, field: Option<(Option<LayerPath>, String)>) {
        let same = field.is_some() && field == self.typing;
        self.typing = field;
        self.redo.clear();
        self.confirm_close = false;
        if same {
            return;
        }
        self.undo.push(self.manifest.clone());
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Value) -> Option<LayerPath>) {
        let before = self.manifest.clone();
        let mut next = self.manifest.clone();
        let selected = change(&mut next);
        if next != before {
            self.remember(None);
            self.manifest = next;
        }
        self.select(selected.or(self.selected));
    }

    fn set_field(&mut self, key: &str, value: Value) {
        let Some(path) = self.selected else { return };
        let mut next = self.manifest.clone();
        if let Some(layer) = fx_layers::get_mut(&mut next, path).and_then(Value::as_object_mut) {
            if value.is_null() {
                layer.remove(key);
            } else {
                layer.insert(key.to_owned(), value);
            }
        }
        if next != self.manifest {
            self.remember(Some((Some(path), key.to_owned())));
            self.manifest = next;
            let typed = std::mem::take(&mut self.typed);
            self.refresh_fields();
            // Keep what is being typed in number fields exactly as typed.
            for (k, v) in typed {
                self.typed.insert(k, v);
            }
        }
    }

    /// A word field of the selected layer, in the window's language where it has several.
    pub fn word(&self, key: &str) -> String {
        let value = self
            .selected
            .and_then(|p| fx_layers::get(&self.manifest, p))
            .and_then(|l| l.get(key));
        local(value)
    }

    fn set_word(&mut self, key: &str, word: String) {
        let Some(path) = self.selected else { return };
        let current = fx_layers::get(&self.manifest, path).and_then(|l| l.get(key));
        let value = match current {
            Some(Value::Object(by)) => {
                let mut by = by.clone();
                by.insert(crate::i18n::current().to_owned(), Value::String(word));
                Value::Object(by)
            }
            // An empty name means "the whole avatar" for a motion and "no label" for a layer.
            _ if word.trim().is_empty() && matches!(key, "label" | "part") => Value::Null,
            _ => Value::String(word),
        };
        self.set_field(key, value);
    }

    fn undo(&mut self) {
        self.typing = None;
        if let Some(before) = self.undo.pop() {
            self.redo
                .push(std::mem::replace(&mut self.manifest, before));
            self.select(self.selected);
        }
    }

    fn redo(&mut self) {
        self.typing = None;
        if let Some(after) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.manifest, after));
            self.select(self.selected);
        }
    }

    /// The effect's name in the window's language.
    pub fn name(&self) -> String {
        local(self.manifest.get("name"))
    }

    fn set_name(&mut self, name: String) {
        let name: String = name.chars().take(60).collect();
        let mut next = self.manifest.clone();
        match next.get_mut("name") {
            Some(Value::Object(by)) => {
                by.insert(crate::i18n::current().to_owned(), Value::String(name));
            }
            _ => next["name"] = Value::String(name),
        }
        if next != self.manifest {
            self.remember(Some((None, "name".to_owned())));
            self.manifest = next;
        }
    }

    /// The whole file as it would be saved.
    fn file(&self) -> Result<Vec<u8>, ApiError> {
        let bad = |code: &str, detail: String| ApiError {
            code: code.into(),
            detail,
        };
        let manifest_bytes = serde_json::to_vec_pretty(&self.manifest)
            .map_err(|e| bad("bad_manifest", e.to_string()))?;
        let manifest =
            read_manifest(&manifest_bytes).map_err(|e| bad("bad_manifest", e.to_string()))?;
        EffectFile {
            manifest,
            manifest_bytes,
            media: self.media.clone(),
        }
        .write()
        .map_err(|e| bad(e.code(), e.to_string()))
    }
}

/// Words that may come in several languages, in the window's language.
fn local(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(by)) => by
            .get(crate::i18n::current())
            .or_else(|| by.get("en"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// A number field as typed: a number (a comma works as the point), a knob like `$count`, or a
/// random range written as JSON. `None` while it is none of these.
fn number_value(typed: &str) -> Option<Value> {
    let typed = typed.trim();
    if let Ok(n) = typed.replace(',', ".").parse::<f64>() {
        // Whole numbers stay whole, so 800 is not saved as 800.0.
        if n.fract() == 0.0 && n.abs() < 1e15 {
            return Some(Value::from(n as i64));
        }
        return serde_json::Number::from_f64(n).map(Value::Number);
    }
    if typed.len() > 1 && typed.starts_with('$') {
        return Some(Value::String(typed.to_owned()));
    }
    serde_json::from_str::<Value>(typed)
        .ok()
        .filter(Value::is_object)
}

fn kind(layer: &Value) -> String {
    layer
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Manual editor messages.
#[derive(Debug, Clone)]
pub enum FxMsg {
    /// Open an effect of the streamer's own.
    Open(String),
    Loaded(Result<(String, Vec<u8>), ApiError>),
    Close,
    Select(LayerPath),
    Up,
    Down,
    Toggle,
    Duplicate,
    Remove,
    AddKind(&'static str),
    /// Adds a layer of the chosen kind at the top level or into a throw's branch.
    Add(Option<(usize, Branch)>),
    Name(String),
    /// A word field of the selected layer.
    Text(&'static str, String),
    /// A number field of the selected layer, as typed.
    Number(&'static str, String),
    Json(text_editor::Action),
    ApplyJson,
    Undo,
    Redo,
    Save,
    Saved(Result<(), ApiError>),
}

impl App {
    pub(super) fn update_fx(&mut self, message: FxMsg) -> Task<Message> {
        match message {
            FxMsg::Open(id) => {
                let client = self.client.clone();
                self.error = None;
                self.notice = None;
                return Task::perform(
                    async move {
                        let bytes = client.export_effect(id.clone()).await?;
                        Ok((id, bytes))
                    },
                    |r| Message::Fx(FxMsg::Loaded(r)),
                );
            }
            FxMsg::Loaded(Ok((id, bytes))) => match EffectFile::read(&bytes) {
                Ok(file) => {
                    self.fx = Some(FxEditor::new(id, file));
                    self.page = Page::Effects;
                    return super::to_top();
                }
                Err(e) => {
                    self.error = Some(ApiError {
                        code: e.code().into(),
                        detail: e.to_string(),
                    });
                }
            },
            FxMsg::Loaded(Err(e)) => self.error = Some(e),
            FxMsg::Close => {
                self.fx = None;
                return super::to_top();
            }
            FxMsg::Saved(Ok(())) => {
                if let Some(fx) = self.fx.as_mut() {
                    fx.saving = false;
                    fx.saved = fx.manifest.clone();
                    fx.confirm_close = false;
                }
                self.notice = Some(t!("fx-saved"));
                return self.refresh();
            }
            FxMsg::Saved(Err(e)) => {
                if let Some(fx) = self.fx.as_mut() {
                    fx.saving = false;
                }
                self.error = Some(e);
            }
            other => return self.edit_fx(other),
        }
        Task::none()
    }

    /// Changes inside the open editor.
    fn edit_fx(&mut self, message: FxMsg) -> Task<Message> {
        let Some(fx) = self.fx.as_mut() else {
            return Task::none();
        };
        let selected = fx.selected;
        match message {
            FxMsg::Select(path) => fx.select(Some(path)),
            FxMsg::Up => fx.edit(|m| selected.and_then(|p| fx_layers::shift(m, p, true))),
            FxMsg::Down => fx.edit(|m| selected.and_then(|p| fx_layers::shift(m, p, false))),
            FxMsg::Toggle => fx.edit(|m| {
                if let Some(p) = selected {
                    fx_layers::toggle(m, p);
                }
                selected
            }),
            FxMsg::Duplicate => fx.edit(|m| selected.and_then(|p| fx_layers::duplicate(m, p))),
            FxMsg::Remove => fx.edit(|m| selected.and_then(|p| fx_layers::remove(m, p))),
            FxMsg::AddKind(kind) => fx.add_kind = kind,
            FxMsg::Add(inside) => {
                let kind = fx.add_kind;
                fx.edit(|m| fx_layers::add(m, kind, inside));
            }
            FxMsg::Name(name) => fx.set_name(name),
            FxMsg::Text(key, value) => fx.set_word(key, value),
            FxMsg::Number(key, typed) => {
                fx.typed.insert(key.to_owned(), typed.clone());
                if let Some(value) = number_value(&typed) {
                    fx.set_field(key, value);
                } else if typed.trim().is_empty() && key == "at_ms" {
                    fx.set_field(key, Value::Null);
                }
            }
            FxMsg::Json(action) => fx.json.perform(action),
            FxMsg::ApplyJson => match serde_json::from_str::<Value>(&fx.json.text()) {
                Ok(layer) if layer.is_object() => {
                    fx.edit(|m| {
                        let path = selected?;
                        *fx_layers::get_mut(m, path)? = layer;
                        Some(path)
                    });
                }
                Ok(_) => fx.json_error = Some(t!("fx-json-object")),
                Err(e) => fx.json_error = Some(e.to_string()),
            },
            FxMsg::Undo => fx.undo(),
            FxMsg::Redo => fx.redo(),
            FxMsg::Save => {
                let bytes = match fx.file() {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        self.error = Some(e);
                        return Task::none();
                    }
                };
                fx.saving = true;
                let id = fx.id.clone();
                let client = self.client.clone();
                self.error = None;
                return Task::perform(client.replace_effect(id, bytes), |r| {
                    Message::Fx(FxMsg::Saved(r))
                });
            }
            FxMsg::Open(_) | FxMsg::Loaded(_) | FxMsg::Close | FxMsg::Saved(_) => {}
        }
        Task::none()
    }

    /// Escape in the editor: asks once when something is unsaved, then closes.
    pub(super) fn fx_escape(&mut self) -> bool {
        let Some(fx) = self.fx.as_mut() else {
            return false;
        };
        if fx.changed() && !fx.confirm_close {
            fx.confirm_close = true;
        } else {
            self.fx = None;
        }
        true
    }
}

#[cfg(test)]
mod tests;
