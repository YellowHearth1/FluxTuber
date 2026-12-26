//! "Новий ефект": one question per step, then the effect file is made from the answers and
//! sent to the server (docs/effects/SPEC.md §9.3).

use std::path::PathBuf;

use iced::Task;

use super::roster::read_limited;
use super::{App, Message};
use crate::api::ApiError;
use crate::effect_template::{self, Choices, Drift, Kind, Origin, Picture, Reaction, Spot};
use crate::i18n::t;
use crate::pages::Page;

/// Largest picture the wizard reads; the effect file allows 8 MiB per picture.
const MAX_PICTURE_READ: u64 = 8 * 1024 * 1024;
/// Largest sound the wizard reads; the effect file allows 2 MiB per sound.
const MAX_SOUND_READ: u64 = 2 * 1024 * 1024;

/// A file read for the wizard: its name and bytes.
pub type FileRead = Result<(String, Vec<u8>), ApiError>;

/// The wizard's steps, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// What should happen.
    #[default]
    Kind,
    /// Which picture (not for movements).
    Picture,
    /// How exactly (not for sound and text only).
    How,
    /// Sound and text, both optional.
    Extras,
    /// Name and save.
    Name,
}

/// The open wizard.
#[derive(Debug, Default)]
pub struct Wizard {
    pub step: Step,
    pub choices: Choices,
    /// Picture path typed when there is no file window.
    pub path: String,
    /// Sound path typed when there is no file window.
    pub sound_path: String,
    /// Saving now; the buttons wait.
    pub saving: bool,
}

/// Wizard messages.
#[derive(Debug, Clone)]
pub enum WizardMsg {
    Open,
    Close,
    Next,
    Back,
    Kind(Kind),
    Shape(&'static str),
    ChoosePicture,
    PictureChosen(Option<PathBuf>),
    Path(String),
    UsePath,
    PictureRead(FileRead),
    Origin(Origin),
    Aim(Spot),
    HitChance(u8),
    Count(u8),
    Reaction(Reaction),
    Splat(bool),
    Drift(Drift),
    Motion(&'static str),
    Strength(f64),
    /// The costume's name in the avatar files.
    Costume(String),
    CostumeSeconds(u32),
    Transition(&'static str),
    /// No picture for avatars without the costume.
    NoPicture,
    ChooseSound,
    SoundChosen(Option<PathBuf>),
    SoundPath(String),
    UseSoundPath,
    SoundRead(FileRead),
    ClearSound,
    /// One of FluxTuber's own sounds instead of a file.
    BuiltinSound(&'static str),
    Volume(f64),
    Text(String),
    /// Adds `{viewer}`, `{target}` or `{input}` to the text.
    Word(&'static str),
    Name(String),
    Save,
    Saved(Result<String, ApiError>),
}

impl Wizard {
    /// The steps this kind of effect goes through, in order.
    fn steps(&self) -> &'static [Step] {
        match self.choices.kind {
            Kind::Throw | Kind::Appear => &[
                Step::Kind,
                Step::Picture,
                Step::How,
                Step::Extras,
                Step::Name,
            ],
            Kind::Motion => &[Step::Kind, Step::How, Step::Extras, Step::Name],
            Kind::SoundText => &[Step::Kind, Step::Extras, Step::Name],
            Kind::Costume => &[
                Step::Kind,
                Step::How,
                Step::Picture,
                Step::Extras,
                Step::Name,
            ],
        }
    }

    fn next(&mut self) {
        let steps = self.steps();
        let at = steps.iter().position(|s| *s == self.step).unwrap_or(0);
        self.step = steps[(at + 1).min(steps.len() - 1)];
    }

    fn back(&mut self) {
        let steps = self.steps();
        let at = steps.iter().position(|s| *s == self.step).unwrap_or(0);
        self.step = steps[at.saturating_sub(1)];
    }
}

/// The file's name without folders or ending, as a first guess at the effect's name.
fn name_from_file(path: &str) -> String {
    let stem = path.rsplit('/').next().unwrap_or(path);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    stem.replace(['_', '-'], " ").trim().to_owned()
}

impl App {
    pub(super) fn update_wizard(&mut self, message: WizardMsg) -> Task<Message> {
        if let WizardMsg::Open = message {
            self.wizard = Some(Wizard::default());
            self.page = Page::Effects;
            self.error = None;
            self.notice = None;
            return super::to_top();
        }
        let Some(w) = self.wizard.as_mut() else {
            return Task::none();
        };
        let c = &mut w.choices;
        match message {
            WizardMsg::Open => {}
            WizardMsg::Close => {
                self.wizard = None;
                return super::to_top();
            }
            WizardMsg::Next => {
                w.next();
                return super::to_top();
            }
            WizardMsg::Back => {
                w.back();
                return super::to_top();
            }
            WizardMsg::Kind(kind) => {
                c.kind = kind;
                w.next();
                return super::to_top();
            }
            WizardMsg::Shape(shape) => c.picture = Picture::Builtin(shape),
            WizardMsg::ChoosePicture => {
                let Some(picker) = crate::picker::Picker::installed() else {
                    return Task::none();
                };
                let title = t!("wiz-picture-title");
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            picker.open_pictures(&title, false).into_iter().next()
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    |p| Message::Wizard(WizardMsg::PictureChosen(p)),
                );
            }
            WizardMsg::PictureChosen(Some(path)) => {
                return read_file(path, MAX_PICTURE_READ, WizardMsg::PictureRead);
            }
            WizardMsg::PictureChosen(None) => {}
            WizardMsg::Path(value) => w.path = value,
            WizardMsg::UsePath => {
                let path = PathBuf::from(w.path.trim());
                return read_file(path, MAX_PICTURE_READ, WizardMsg::PictureRead);
            }
            WizardMsg::PictureRead(Ok((name, bytes))) => {
                if c.name.trim().is_empty() {
                    c.name = name_from_file(&name);
                }
                c.picture = Picture::File { name, bytes };
                self.error = None;
            }
            WizardMsg::PictureRead(Err(e)) => self.error = Some(e),
            WizardMsg::Origin(v) => c.from = v,
            WizardMsg::Aim(v) => c.aim = v,
            WizardMsg::HitChance(v) => c.hit_chance = v.min(100),
            WizardMsg::Count(v) => c.count = v.clamp(1, 10),
            WizardMsg::Reaction(v) => c.reaction = v,
            WizardMsg::Splat(v) => c.splat = v,
            WizardMsg::Drift(v) => c.drift = v,
            WizardMsg::Motion(v) => c.motion = v,
            WizardMsg::Strength(v) => c.strength = v.clamp(0.5, 2.0),
            WizardMsg::Costume(name) => c.costume = name.chars().take(60).collect(),
            WizardMsg::CostumeSeconds(s) => c.costume_seconds = s,
            WizardMsg::Transition(t) => c.transition = t,
            WizardMsg::NoPicture => c.picture = Picture::Builtin("tomato"),
            WizardMsg::ChooseSound => {
                let Some(picker) = crate::picker::Picker::installed() else {
                    return Task::none();
                };
                let title = t!("wiz-sound-title");
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || picker.open_sound(&title))
                            .await
                            .ok()
                            .flatten()
                    },
                    |p| Message::Wizard(WizardMsg::SoundChosen(p)),
                );
            }
            WizardMsg::SoundChosen(Some(path)) => {
                return read_file(path, MAX_SOUND_READ, WizardMsg::SoundRead);
            }
            WizardMsg::SoundChosen(None) => {}
            WizardMsg::SoundPath(value) => w.sound_path = value,
            WizardMsg::UseSoundPath => {
                let path = PathBuf::from(w.sound_path.trim());
                return read_file(path, MAX_SOUND_READ, WizardMsg::SoundRead);
            }
            WizardMsg::SoundRead(Ok(sound)) => {
                c.sound = Some(sound);
                c.builtin_sound = None;
                self.error = None;
            }
            WizardMsg::SoundRead(Err(e)) => self.error = Some(e),
            WizardMsg::ClearSound => {
                c.sound = None;
                c.builtin_sound = None;
            }
            WizardMsg::BuiltinSound(name) => {
                c.builtin_sound = Some(name);
                c.sound = None;
            }
            WizardMsg::Volume(v) => c.volume = v.clamp(0.0, 1.0),
            WizardMsg::Text(v) => c.text = v.chars().take(200).collect(),
            WizardMsg::Word(word) => {
                if c.text.chars().count() + word.len() < 200 {
                    if !c.text.is_empty() && !c.text.ends_with(' ') {
                        c.text.push(' ');
                    }
                    c.text.push_str(word);
                }
            }
            WizardMsg::Name(v) => c.name = v.chars().take(60).collect(),
            WizardMsg::Save => {
                let file = match effect_template::build(c) {
                    Ok(file) => file,
                    Err(e) => {
                        self.error = Some(ApiError {
                            code: e.code().into(),
                            detail: e.to_string(),
                        });
                        return Task::none();
                    }
                };
                let bytes = match file.write() {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        self.error = Some(ApiError {
                            code: e.code().into(),
                            detail: e.to_string(),
                        });
                        return Task::none();
                    }
                };
                w.saving = true;
                let client = self.client.clone();
                return Task::perform(client.import_effect(bytes), |r| {
                    Message::Wizard(WizardMsg::Saved(r))
                });
            }
            WizardMsg::Saved(Ok(_)) => {
                let name = c.name.trim().to_owned();
                self.wizard = None;
                self.notice = Some(t!("wiz-saved", name = name));
                return Task::batch([self.refresh(), super::to_top()]);
            }
            WizardMsg::Saved(Err(e)) => {
                w.saving = false;
                self.error = Some(e);
            }
        }
        Task::none()
    }
}

/// Reads a picture or sound file off the window's thread.
fn read_file(path: PathBuf, limit: u64, done: fn(FileRead) -> WizardMsg) -> Task<Message> {
    Task::perform(
        async move {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let bytes = tokio::task::spawn_blocking(move || read_limited(&path, limit))
                .await
                .map_err(|e| ApiError {
                    code: "read_failed".into(),
                    detail: e.to_string(),
                })??;
            Ok((name, bytes))
        },
        move |r| Message::Wizard(done(r)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movements_skip_the_picture() {
        let mut w = Wizard::default();
        w.choices.kind = Kind::Motion;
        w.next();
        assert_eq!(w.step, Step::How);
        w.back();
        assert_eq!(w.step, Step::Kind);
        w.choices.kind = Kind::Throw;
        w.next();
        assert_eq!(w.step, Step::Picture);
        w.next();
        w.next();
        assert_eq!(w.step, Step::Extras);
        w.next();
        assert_eq!(w.step, Step::Name);
        w.next();
        assert_eq!(w.step, Step::Name, "the last step stays");
        let mut sound = Wizard::default();
        sound.choices.kind = Kind::SoundText;
        sound.next();
        assert_eq!(sound.step, Step::Extras);
    }

    #[test]
    fn names_come_from_file_names() {
        assert_eq!(name_from_file("/home/a/big_tomato.gif"), "big tomato");
        assert_eq!(name_from_file("пиріг.png"), "пиріг");
    }
}
