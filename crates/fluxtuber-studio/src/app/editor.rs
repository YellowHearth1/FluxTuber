//! The native avatar editor: pictures in, a `.fluxtuber` file out, saved to the library or to a
//! file for friends. The file itself is made by `fluxtuber_format::builder`, the same rules as
//! the web editor.

use std::path::PathBuf;

use fluxtuber_format::archive::MAX_IMAGE_BYTES;
use fluxtuber_format::builder::{
    self, Draft, FrameSlot, Layer, LayerRole, MAX_LAYERS, Picture, Problem,
};
use iced::Task;
use iced::widget::image::Handle;

use super::preview::Look;
use super::thumbs::{self, Cache, Key};
use super::{App, Message};
use crate::api::ApiError;
use crate::i18n::t;
use crate::picker::Picker;

/// Where chosen pictures go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// One whole picture.
    Frame(FrameSlot),
    /// New layers on top.
    Layers,
    /// Dropped on the window: the next empty frame, or new layers.
    Dropped,
}

/// A file that could not be used, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skipped {
    /// Not a PNG, GIF or WebP picture.
    NotPicture(String),
    /// Larger than a picture may be.
    TooBig(String),
    /// Could not be read.
    Unreadable(String),
    /// The layer list is full.
    Full(String),
}

/// What the editor tells the person under its buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Files that were left out.
    Skipped(Vec<Skipped>),
    /// The avatar file was written here.
    Written(String),
    /// Saving failed: the reason in words.
    Failed(String),
    /// Escape was pressed once with pictures added.
    ConfirmClose,
}

/// The editor's state. `None` in [`App::editor`] means it is closed.
#[derive(Debug, Default)]
pub struct Form {
    /// Everything chosen so far.
    pub draft: Draft,
    /// Path typed in "Вручну".
    pub path: String,
    /// Reading files or saving.
    pub busy: bool,
    /// The latest note.
    pub note: Option<Note>,
    /// The desktop's file window, when one is installed.
    pub picker: Option<Picker>,
    /// Small copies of the pictures, for showing them.
    pub thumbs: Cache,
    /// How the preview avatar is shown.
    pub look: Look,
}

/// Editor messages.
#[derive(Debug, Clone)]
pub enum EditorMsg {
    /// Open an empty editor.
    Open,
    /// Close without saving.
    Close,
    /// Fields.
    Name(String),
    /// Who drew it.
    Author(String),
    /// Canvas size.
    Canvas(u32),
    /// Whole frames or layers.
    Layered(bool),
    /// Jump when speech starts.
    Bounce(bool),
    /// Darker while silent.
    Dim(bool),
    /// Blink interval.
    Blink(u32),
    /// Ask the desktop for pictures.
    Choose(Slot),
    /// Read these files into a slot.
    Add(Slot, Vec<PathBuf>),
    /// Files were read, with small copies of the pictures that could be decoded.
    Read(Slot, Vec<Result<Picture, Skipped>>, Vec<(Key, Handle)>),
    /// Show the preview avatar like this.
    Look(Look),
    /// Take a frame out.
    ClearFrame(FrameSlot),
    /// Layer fields, by position from the bottom.
    LayerName(usize, String),
    /// When a layer is drawn.
    LayerRole(usize, LayerRole),
    /// A layer sways.
    LayerSway(usize, bool),
    /// Whether layer `i` stays put while the avatar jumps.
    LayerStays(usize, bool),
    /// Move a layer up (towards the top of the drawing).
    LayerUp(usize),
    /// Move a layer down.
    LayerDown(usize),
    /// Take a layer out.
    LayerRemove(usize),
    /// Path field ("Вручну").
    Path(String),
    /// Add the typed path to the next empty place.
    AddPath,
    /// Build the avatar and put it in the library.
    Save,
    /// Build the avatar and write it to a file chosen in the desktop's window.
    SaveFile,
    /// The library save finished.
    /// Saved into the library, with the new avatar's ID.
    Saved(Result<String, ApiError>),
    /// The file save finished: where, or why not. `None` means the window was closed.
    WroteFile(Option<Result<String, String>>),
}

fn edit(m: EditorMsg) -> Message {
    Message::Editor(m)
}

/// Reads picture files off the window's thread.
pub(super) fn read_pictures(paths: Vec<PathBuf>) -> Vec<Result<Picture, Skipped>> {
    let limit = u64::try_from(MAX_IMAGE_BYTES).unwrap_or(u64::MAX);
    paths
        .into_iter()
        .map(|path| {
            let file_name = path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            match super::roster::read_limited(&path, limit) {
                Ok(bytes) if fluxtuber_format::ImageKind::sniff(&bytes).is_some() => {
                    Ok(Picture { file_name, bytes })
                }
                Ok(_) => Err(Skipped::NotPicture(file_name)),
                Err(e) if e.code == "too_big" => Err(Skipped::TooBig(file_name)),
                Err(_) => Err(Skipped::Unreadable(file_name)),
            }
        })
        .collect()
}

fn layer_from(picture: Picture) -> Layer {
    let stem = picture
        .file_name
        .rsplit_once('.')
        .map_or(picture.file_name.as_str(), |(s, _)| s)
        .to_owned();
    Layer {
        role: LayerRole::guess(&picture.file_name),
        wobble: builder::guess_sway(&picture.file_name),
        stays: false,
        name: stem,
        picture,
    }
}

/// Puts read pictures where they belong and returns what was left out.
pub fn place(draft: &mut Draft, slot: Slot, read: Vec<Result<Picture, Skipped>>) -> Vec<Skipped> {
    let mut skipped = Vec::new();
    for item in read {
        let picture = match item {
            Ok(p) => p,
            Err(s) => {
                skipped.push(s);
                continue;
            }
        };
        let target = match slot {
            Slot::Dropped if !draft.layered => {
                FrameSlot::for_dropped(&picture.file_name, |s| draft.frames[s.index()].is_some())
                    .map_or(Slot::Layers, Slot::Frame)
            }
            Slot::Dropped => Slot::Layers,
            other => other,
        };
        match target {
            Slot::Frame(s) => draft.frames[s.index()] = Some(picture),
            _ if draft.layers.len() >= MAX_LAYERS => {
                skipped.push(Skipped::Full(picture.file_name));
            }
            _ => {
                // Dropped on a full set of frames: the person probably means layers.
                draft.layered = true;
                draft.layers.push(layer_from(picture));
            }
        }
    }
    skipped
}

/// The words for a problem that stops the save.
pub fn problem_text(problem: &Problem) -> String {
    match problem {
        Problem::Name => t!("ed-err-name"),
        Problem::Canvas => t!("ed-err-canvas"),
        Problem::MissingFrame(FrameSlot::Talk) => t!("ed-err-talk"),
        Problem::MissingFrame(_) => t!("ed-err-idle"),
        Problem::NoLayers => t!("ed-err-no-layers"),
        Problem::TooManyLayers => t!("ed-err-too-many", max = MAX_LAYERS),
        Problem::NotPicture(name) => t!("ed-err-not-picture", name = name.clone()),
        Problem::Format(detail) => t!("ed-err-format", detail = detail.clone()),
    }
}

/// A file-friendly name: letters and digits kept, anything else becomes a dash.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let stem = stem.trim_matches('-');
    if stem.is_empty() {
        "avatar".to_owned()
    } else {
        fluxtuber_format::names::usable_stem(stem.chars().take(60).collect(), "avatar")
    }
}

impl App {
    pub(super) fn update_editor(&mut self, message: EditorMsg) -> Task<Message> {
        if let EditorMsg::Open = message {
            // The editor lives on the Avatars page; the guide opens it from its own page.
            self.page = crate::pages::Page::Avatars;
            self.notice = None;
            self.error = None;
            // An editor already open keeps its pictures.
            if self.editor.is_none() {
                self.editor = Some(Form {
                    picker: Picker::installed(),
                    ..Form::default()
                });
            }
            return Task::none();
        }
        let Some(form) = self.editor.as_mut() else {
            return Task::none();
        };
        if !matches!(message, EditorMsg::Saved(_) | EditorMsg::WroteFile(_)) {
            form.note = None;
        }
        let d = &mut form.draft;
        match message {
            EditorMsg::Open => {}
            EditorMsg::Close => self.editor = None,
            EditorMsg::Name(v) => d.name = v,
            EditorMsg::Author(v) => d.author = v,
            EditorMsg::Canvas(v) => d.canvas = v,
            EditorMsg::Layered(v) => d.layered = v,
            EditorMsg::Bounce(v) => d.bounce = v,
            EditorMsg::Dim(v) => d.dim = v,
            EditorMsg::Blink(v) => d.blink_interval_ms = v,
            EditorMsg::ClearFrame(s) => {
                d.frames[s.index()] = None;
                form.thumbs.keep_only(d);
            }
            EditorMsg::Look(look) => form.look = look,
            EditorMsg::LayerName(i, v) => {
                if let Some(l) = d.layers.get_mut(i) {
                    l.name = v.chars().take(64).collect();
                }
            }
            EditorMsg::LayerRole(i, v) => {
                if let Some(l) = d.layers.get_mut(i) {
                    l.role = v;
                }
            }
            EditorMsg::LayerSway(i, v) => {
                if let Some(l) = d.layers.get_mut(i) {
                    l.wobble = v;
                }
            }
            EditorMsg::LayerStays(i, v) => {
                if let Some(l) = d.layers.get_mut(i) {
                    l.stays = v;
                }
            }
            EditorMsg::LayerUp(i) if i + 1 < d.layers.len() => d.layers.swap(i, i + 1),
            EditorMsg::LayerDown(i) if i > 0 && i < d.layers.len() => d.layers.swap(i, i - 1),
            EditorMsg::LayerUp(_) | EditorMsg::LayerDown(_) => {}
            EditorMsg::LayerRemove(i) if i < d.layers.len() => {
                d.layers.remove(i);
                form.thumbs.keep_only(d);
            }
            EditorMsg::LayerRemove(_) => {}
            EditorMsg::Path(v) => form.path = v,
            EditorMsg::AddPath => {
                let path = PathBuf::from(form.path.trim());
                form.path.clear();
                return Task::done(edit(EditorMsg::Add(Slot::Dropped, vec![path])));
            }
            EditorMsg::Choose(slot) => {
                let Some(picker) = form.picker else {
                    return Task::none();
                };
                let title = t!("ed-choose-title");
                let many = slot == Slot::Layers;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || picker.open_pictures(&title, many))
                            .await
                            .unwrap_or_default()
                    },
                    move |paths| edit(EditorMsg::Add(slot, paths)),
                );
            }
            EditorMsg::Add(slot, paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                form.busy = true;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let read = read_pictures(paths);
                            let small = thumbs::make(&read);
                            (read, small)
                        })
                        .await
                        .unwrap_or_default()
                    },
                    move |(read, small)| edit(EditorMsg::Read(slot, read, small)),
                );
            }
            EditorMsg::Read(slot, read, small) => {
                form.busy = false;
                form.thumbs.add(small);
                let skipped = place(d, slot, read);
                form.thumbs.keep_only(d);
                if !skipped.is_empty() {
                    form.note = Some(Note::Skipped(skipped));
                }
            }
            EditorMsg::Save => return self.save_to_library(),
            EditorMsg::SaveFile => return self.save_to_file(),
            EditorMsg::Saved(Ok(id)) => {
                self.editor = None;
                self.notice = Some(t!("ed-saved"));
                return self.wear_new(&id);
            }
            EditorMsg::Saved(Err(e)) => {
                form.busy = false;
                let why = if e.code == "build_failed" {
                    e.detail
                } else {
                    crate::pages::error_text(&e)
                };
                form.note = Some(Note::Failed(why));
            }
            EditorMsg::WroteFile(result) => {
                form.busy = false;
                form.note = match result {
                    None => None,
                    Some(Ok(path)) => Some(Note::Written(path)),
                    Some(Err(why)) => Some(Note::Failed(why)),
                };
            }
        }
        Task::none()
    }

    /// Escape: closes an empty editor at once, one with pictures after a second press.
    /// Where the page scrolls when the editor opens or closes: an opened editor and the "saved"
    /// notice start at the top; a cancelled editor goes back to the library card at the end.
    pub(super) fn editor_scroll(&self, was_open: bool) -> Task<Message> {
        match (was_open, self.editor.is_some()) {
            (false, true) => super::to_top(),
            (true, false) if self.notice.is_some() => super::to_top(),
            (true, false) => super::to_end(),
            _ => Task::none(),
        }
    }

    pub(super) fn editor_escape(&mut self) -> bool {
        let Some(form) = self.editor.as_mut() else {
            return false;
        };
        if form.draft.has_pictures() && form.note != Some(Note::ConfirmClose) {
            form.note = Some(Note::ConfirmClose);
        } else {
            self.editor = None;
        }
        true
    }

    fn save_to_library(&mut self) -> Task<Message> {
        let Some(form) = self.editor.as_mut() else {
            return Task::none();
        };
        form.busy = true;
        let draft = form.draft.clone();
        let client = self.client.clone();
        Task::perform(
            async move {
                let bytes = tokio::task::spawn_blocking(move || write(&draft))
                    .await
                    .map_err(|e| ApiError {
                        code: "build_failed".into(),
                        detail: e.to_string(),
                    })?
                    .map_err(|detail| ApiError {
                        code: "build_failed".into(),
                        detail,
                    })?;
                client.import(bytes, String::new()).await.map(|i| i.id)
            },
            |r| edit(EditorMsg::Saved(r)),
        )
    }

    fn save_to_file(&mut self) -> Task<Message> {
        let Some(form) = self.editor.as_mut() else {
            return Task::none();
        };
        let Some(picker) = form.picker else {
            return Task::none();
        };
        form.busy = true;
        let draft = form.draft.clone();
        let title = t!("ed-save-file-title");
        let suggested = format!("{}.fluxtuber", file_stem(&draft.name));
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let path = picker.save_as(&title, &suggested)?;
                    let result = write(&draft)
                        .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()));
                    Some(result.map(|()| path.display().to_string()))
                })
                .await
                .unwrap_or(None)
            },
            |r| edit(EditorMsg::WroteFile(r)),
        )
    }
}

/// Makes the file's bytes, or says why not in words.
fn write(draft: &Draft) -> Result<Vec<u8>, String> {
    let built = builder::build(draft).map_err(|p| problem_text(&p))?;
    built.archive.write().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(name: &str) -> Result<Picture, Skipped> {
        Ok(Picture {
            file_name: name.into(),
            bytes: b"\x89PNG\r\n\x1a\n".to_vec(),
        })
    }

    #[test]
    fn dropped_pictures_fill_frames_then_become_layers() {
        let mut d = Draft::default();
        let read = vec![png("a.png"), png("b.png"), png("c.png"), png("d.png")];
        assert!(place(&mut d, Slot::Dropped, read).is_empty());
        assert!(d.frames[..4].iter().all(Option::is_some) && !d.layered);
        assert!(
            d.frames[FrameSlot::Muted.index()].is_none(),
            "only named pictures go there"
        );
        assert!(place(&mut d, Slot::Dropped, vec![png("muted.png")]).is_empty());
        assert!(d.frames[FrameSlot::Muted.index()].is_some() && !d.layered);
        let skipped = place(
            &mut d,
            Slot::Dropped,
            vec![png("hair.png"), Err(Skipped::NotPicture("x.txt".into()))],
        );
        assert_eq!(skipped, [Skipped::NotPicture("x.txt".into())]);
        assert!(d.layered);
        assert_eq!(d.layers[0].name, "hair");
        assert!(d.layers[0].wobble);
    }

    #[test]
    fn layers_stop_at_the_limit() {
        let mut d = Draft {
            layered: true,
            ..Draft::default()
        };
        let read = (0..=MAX_LAYERS).map(|i| png(&format!("{i}.png"))).collect();
        let skipped = place(&mut d, Slot::Layers, read);
        assert_eq!(d.layers.len(), MAX_LAYERS);
        assert_eq!(skipped, [Skipped::Full(format!("{MAX_LAYERS}.png"))]);
    }

    #[test]
    fn file_names_stay_simple() {
        assert_eq!(file_stem("  Котик Мурчик! "), "Котик-Мурчик");
        assert_eq!(file_stem("///"), "avatar");
        assert_eq!(file_stem("NUL"), "NUL-avatar");
    }
}
