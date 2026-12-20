//! «Костюми» on the Avatars page: the avatar's own costumes, which effects put on by name
//! (docs/FORMAT.md `costumes`). The artist draws the costume pictures in their own drawing
//! program and adds them here; nothing is drawn in FluxTuber.

use std::collections::HashMap;
use std::path::PathBuf;

use fluxtuber_format::{AvatarArchive, AvatarBody};
use iced::Task;
use iced::widget::image::Handle;

use super::editor::{Skipped, read_pictures};
use super::{App, Message};
use crate::api::ApiError;
use crate::costume_edit::{self, NewCostume};
use crate::i18n::t;
use crate::picker::Picker;

/// Longest side of the small copies shown in the list.
const THUMB_SIDE: u32 = 96;

/// Which picture of the new costume a file goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// One of [`costume_edit::STATES`], by index.
    Frame(usize),
    /// The rig part chosen in the form.
    Part,
}

/// A picture read for the new costume: its file name and bytes, and a small copy.
#[derive(Debug, Clone)]
pub struct Chosen {
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub thumb: Option<Handle>,
}

/// The open «Костюми» of one avatar.
#[derive(Debug)]
pub struct Costumes {
    pub avatar: String,
    /// `None` while the file loads.
    pub archive: Option<AvatarArchive>,
    /// Small copies of the pictures in the file, by path.
    pub thumbs: HashMap<String, Handle>,
    /// The costume being made.
    pub label: String,
    pub frames: [Option<Chosen>; 4],
    /// Rig part picked in the form, and the part pictures added so far.
    pub part: Option<String>,
    pub parts: Vec<(String, Chosen)>,
    /// A file path typed by hand where no file window is installed.
    pub path: String,
    pub picker: Option<Picker>,
    /// A costume asked to be deleted once; the second press deletes it.
    pub confirm_delete: Option<String>,
    pub saving: bool,
    /// The save under way adds a costume (and empties the form when done).
    adding: bool,
}

impl Costumes {
    fn new(avatar: String) -> Self {
        Self {
            avatar,
            archive: None,
            thumbs: HashMap::new(),
            label: String::new(),
            frames: Default::default(),
            part: None,
            parts: Vec::new(),
            path: String::new(),
            picker: Picker::installed(),
            confirm_delete: None,
            saving: false,
            adding: false,
        }
    }

    /// The rig's parts with pictures, as (id, name shown); empty for frame avatars.
    pub fn rig_parts(&self) -> Vec<(String, String)> {
        match self.archive.as_ref().map(|a| &a.manifest.avatar) {
            Some(AvatarBody::Rig(rig)) => rig
                .parts
                .iter()
                .filter(|p| p.image.is_some())
                .map(|p| {
                    let shown = if p.name.is_empty() { &p.id } else { &p.name };
                    (p.id.clone(), shown.clone())
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The form has a name and the pictures it needs.
    pub fn ready(&self) -> bool {
        !self.label.trim().is_empty()
            && (self.frames[0].is_some() || !self.parts.is_empty())
            && !self.saving
    }

    fn new_costume(&self) -> NewCostume {
        NewCostume {
            label: self.label.clone(),
            frames: self.frames.clone().map(|f| f.map(|chosen| chosen.bytes)),
            parts: self
                .parts
                .iter()
                .map(|(part, chosen)| (part.clone(), chosen.bytes.clone()))
                .collect(),
        }
    }

    fn clear_form(&mut self) {
        self.label.clear();
        self.frames = Default::default();
        self.parts.clear();
        self.part = None;
        self.path.clear();
    }
}

/// «Костюми» messages.
#[derive(Debug, Clone)]
pub enum CostumesMsg {
    /// Open or close it for an avatar.
    Toggle(String),
    Loaded(Result<Box<Loaded>, ApiError>),
    Label(String),
    /// Ask the desktop for a picture.
    Choose(Target),
    /// A picture was read for this place in the form.
    Read(Target, Box<Result<Chosen, Skipped>>),
    /// The path field, and adding the file it names.
    Path(String),
    UsePath(Target),
    /// A file chosen in the file window for this place in the form.
    UsePathBuf(Target, PathBuf),
    /// Take a chosen picture back out of the form.
    Forget(Target, usize),
    Part(String),
    AskDelete(String),
    KeepIt,
    Delete(String),
    Add,
    Saved(Result<Box<Loaded>, ApiError>),
}

/// The avatar's file and small copies of its costume pictures.
pub type Loaded = (AvatarArchive, HashMap<String, Handle>);

fn thumb(bytes: &[u8]) -> Option<Handle> {
    let picture = image::load_from_memory(bytes).ok()?;
    let rgba = picture.thumbnail(THUMB_SIDE, THUMB_SIDE).into_rgba8();
    Some(Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

/// Small copies of the costume pictures: the silent one, or the first part picture.
fn thumbs_of(archive: &AvatarArchive) -> HashMap<String, Handle> {
    archive
        .manifest
        .costumes
        .iter()
        .filter_map(|c| {
            c.frames
                .as_ref()
                .map(|f| f.idle.clone())
                .or_else(|| c.parts.values().next().cloned())
        })
        .filter_map(|path| {
            let handle = thumb(archive.images.get(&path)?)?;
            Some((path, handle))
        })
        .collect()
}

async fn load(client: crate::api::Client, id: String) -> Result<Box<Loaded>, ApiError> {
    let bytes = client.export_avatar(id).await?;
    unpack(bytes).await
}

async fn unpack(bytes: Vec<u8>) -> Result<Box<Loaded>, ApiError> {
    tokio::task::spawn_blocking(move || {
        let archive = AvatarArchive::read(&bytes).map_err(|e| ApiError {
            code: "bad_avatar_file".into(),
            detail: e.to_string(),
        })?;
        let thumbs = thumbs_of(&archive);
        Ok(Box::new((archive, thumbs)))
    })
    .await
    .map_err(|e| ApiError {
        code: "server".into(),
        detail: e.to_string(),
    })?
}

/// Writes the changed file, sends it, and reads it back as the server now has it.
async fn save(
    client: crate::api::Client,
    id: String,
    archive: AvatarArchive,
) -> Result<Box<Loaded>, ApiError> {
    let bytes = archive.write().map_err(|e| ApiError {
        code: "bad_avatar_file".into(),
        detail: e.to_string(),
    })?;
    client.replace_avatar(id, bytes.clone()).await?;
    unpack(bytes).await
}

/// Reads one picture file off the window's thread.
fn read_one(path: PathBuf, target: Target) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                read_pictures(vec![path])
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| Err(Skipped::Unreadable(String::new())))
                    .map(|p| Chosen {
                        thumb: thumb(&p.bytes),
                        file_name: p.file_name,
                        bytes: p.bytes,
                    })
            })
            .await
            .unwrap_or_else(|e| Err(Skipped::Unreadable(e.to_string())))
        },
        move |r| Message::Costumes(CostumesMsg::Read(target, Box::new(r))),
    )
}

impl App {
    pub(super) fn update_costumes(&mut self, message: CostumesMsg) -> Task<Message> {
        match message {
            CostumesMsg::Toggle(id) => {
                if self.costumes.as_ref().is_some_and(|c| c.avatar == id) {
                    self.costumes = None;
                    return Task::none();
                }
                self.chroma = None;
                self.points = None;
                self.arrange = None;
                self.costumes = Some(Costumes::new(id.clone()));
                return Task::perform(load(self.client.clone(), id), |r| {
                    Message::Costumes(CostumesMsg::Loaded(r))
                });
            }
            CostumesMsg::Loaded(Ok(loaded)) | CostumesMsg::Saved(Ok(loaded)) => {
                let (archive, thumbs) = *loaded;
                if let Some(c) = self.costumes.as_mut() {
                    if c.saving {
                        self.notice = Some(if c.adding {
                            t!("costumes-saved")
                        } else {
                            t!("costumes-deleted")
                        });
                    }
                    if c.adding {
                        c.clear_form();
                    }
                    c.adding = false;
                    c.saving = false;
                    c.confirm_delete = None;
                    c.archive = Some(archive);
                    c.thumbs = thumbs;
                }
            }
            CostumesMsg::Loaded(Err(e)) => {
                self.costumes = None;
                self.error = Some(e);
            }
            CostumesMsg::Saved(Err(e)) => {
                if let Some(c) = self.costumes.as_mut() {
                    c.saving = false;
                    c.adding = false;
                }
                self.error = Some(e);
            }
            other => return self.edit_costumes(other),
        }
        Task::none()
    }

    fn edit_costumes(&mut self, message: CostumesMsg) -> Task<Message> {
        let Some(c) = self.costumes.as_mut() else {
            return Task::none();
        };
        match message {
            CostumesMsg::Label(label) => c.label = label.chars().take(60).collect(),
            CostumesMsg::Choose(target) => {
                let Some(picker) = c.picker else {
                    return Task::none();
                };
                let title = t!("costumes-choose-title");
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || picker.open_pictures(&title, false))
                            .await
                            .unwrap_or_default()
                    },
                    move |paths| match paths.into_iter().next() {
                        Some(path) => Message::Costumes(CostumesMsg::UsePathBuf(target, path)),
                        None => Message::Costumes(CostumesMsg::KeepIt),
                    },
                );
            }
            CostumesMsg::UsePathBuf(target, path) => return read_one(path, target),
            CostumesMsg::Path(path) => c.path = path,
            CostumesMsg::UsePath(target) => {
                let path = PathBuf::from(c.path.trim());
                return read_one(path, target);
            }
            CostumesMsg::Read(target, read) => match *read {
                Ok(chosen) => {
                    c.path.clear();
                    match target {
                        Target::Frame(i) if i < c.frames.len() => c.frames[i] = Some(chosen),
                        Target::Frame(_) => {}
                        Target::Part => {
                            if let Some(part) = c.part.clone() {
                                c.parts.retain(|(p, _)| *p != part);
                                c.parts.push((part, chosen));
                            }
                        }
                    }
                }
                Err(skipped) => {
                    self.error = Some(ApiError {
                        code: "not_a_picture".into(),
                        detail: format!("{skipped:?}"),
                    });
                }
            },
            CostumesMsg::Forget(Target::Frame(i), _) => {
                if let Some(slot) = c.frames.get_mut(i) {
                    *slot = None;
                }
            }
            CostumesMsg::Forget(Target::Part, index) => {
                if index < c.parts.len() {
                    c.parts.remove(index);
                }
            }
            CostumesMsg::Part(part) => c.part = Some(part),
            CostumesMsg::AskDelete(name) => c.confirm_delete = Some(name),
            CostumesMsg::KeepIt => c.confirm_delete = None,
            CostumesMsg::Delete(name) => {
                let Some(archive) = c.archive.as_ref() else {
                    return Task::none();
                };
                let changed = costume_edit::remove(archive, &name);
                c.saving = true;
                return self.send_costumes(changed);
            }
            CostumesMsg::Add => {
                let Some(archive) = c.archive.as_ref() else {
                    return Task::none();
                };
                match costume_edit::add(archive, c.new_costume()) {
                    Ok((changed, _name)) => {
                        c.saving = true;
                        c.adding = true;
                        return self.send_costumes(changed);
                    }
                    Err(e) => {
                        self.error = Some(ApiError {
                            code: e.code().into(),
                            detail: e.to_string(),
                        });
                    }
                }
            }
            CostumesMsg::Toggle(_) | CostumesMsg::Loaded(_) | CostumesMsg::Saved(_) => {}
        }
        Task::none()
    }

    fn send_costumes(&mut self, archive: AvatarArchive) -> Task<Message> {
        let Some(c) = self.costumes.as_ref() else {
            return Task::none();
        };
        self.error = None;
        Task::perform(save(self.client.clone(), c.avatar.clone(), archive), |r| {
            Message::Costumes(CostumesMsg::Saved(r))
        })
    }
}
