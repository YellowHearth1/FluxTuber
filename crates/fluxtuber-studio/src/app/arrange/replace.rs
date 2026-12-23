//! Choosing another picture file for the chosen part, for example after the artist redrew it or
//! when a sprite sheet lost its empty edges on the way in. The new picture is added beside the
//! old one, so undo brings the old picture back; on save, whichever of the two nothing uses is
//! left out.

use std::collections::BTreeSet;

use fluxtuber_format::archive::{IMAGES_DIR, MAX_IMAGE_BYTES};
use fluxtuber_format::{AvatarArchive, ImageKind, Sheet};

use iced::Task;

use super::{Arrange, ArrangeMsg};
use crate::app::picture::decode_frame;
use crate::app::{App, Message};
use crate::i18n::t;
use crate::picker::Picker;

/// The largest picture file the window reads.
pub const MAX_READ: u64 = MAX_IMAGE_BYTES as u64;

/// Why a picture could not be used.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// No part with a picture is chosen.
    NoPart,
    /// The file is not a PNG, GIF or WebP picture, or it does not open.
    NotAPicture,
}

impl Arrange {
    /// Shows `bytes` as the chosen part's picture. The pivot stays on the same spot of the
    /// drawing when the new picture has another size.
    pub(super) fn replace_picture(&mut self, bytes: Vec<u8>) -> Result<(), Refused> {
        let part = self.chosen_part().ok_or(Refused::NoPart)?;
        let old_path = part.image.clone().ok_or(Refused::NoPart)?;
        let sheet = part.sheet.filter(Sheet::is_valid);
        let kind = ImageKind::sniff(&bytes).ok_or(Refused::NotAPicture)?;
        let picture = decode_frame(&bytes, sheet).ok_or(Refused::NotAPicture)?;
        let archive = self.archive.as_mut().ok_or(Refused::NoPart)?;
        let path = new_path(archive, kind);
        let ratio = self
            .pictures
            .get(&old_path)
            .map(|old| (picture.width / old.width, picture.height / old.height))
            .filter(|(x, y)| x.is_finite() && y.is_finite() && *x > 0.0 && *y > 0.0);
        archive.images.insert(path.clone(), bytes);
        self.swapped.insert(path.clone());
        self.swapped.insert(old_path.clone());
        self.pictures.insert(path.clone(), picture);
        self.remember();
        let id = self.chosen.clone();
        if let Some(part) = self.parts.iter_mut().find(|p| Some(&p.id) == id.as_ref()) {
            part.image = Some(path);
            if let Some((x, y)) = ratio {
                part.pivot_x *= x;
                part.pivot_y *= y;
            }
        }
        Ok(())
    }
}

impl App {
    pub(super) fn update_replace(&mut self, message: ArrangeMsg) -> Task<Message> {
        let done = |m: ArrangeMsg| Message::Arrange(m);
        match message {
            ArrangeMsg::ChoosePicture => {
                let Some(picker) = Picker::installed() else {
                    return Task::none();
                };
                let title = t!("arrange-replace-title");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            picker.open_pictures(&title, false).into_iter().next()
                        })
                        .await
                        .ok()
                        .flatten()
                    },
                    move |p| done(ArrangeMsg::PictureChosen(p)),
                )
            }
            ArrangeMsg::PictureChosen(Some(path)) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        crate::app::roster::read_limited(&path, MAX_READ)
                    })
                    .await
                    .map_err(|e| crate::api::ApiError {
                        code: "read_failed".into(),
                        detail: e.to_string(),
                    })?
                },
                move |r| done(ArrangeMsg::PictureRead(r)),
            ),
            ArrangeMsg::PictureRead(Ok(bytes)) => {
                let result = self.arrange.as_mut().map(|a| a.replace_picture(bytes));
                if let Some(Err(Refused::NotAPicture)) = result {
                    self.notice = None;
                    self.error = Some(crate::api::ApiError {
                        code: "not_a_picture".into(),
                        detail: String::new(),
                    });
                }
                Task::none()
            }
            ArrangeMsg::PictureRead(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
            _ => Task::none(),
        }
    }
}

/// A picture name the archive does not use yet.
fn new_path(archive: &AvatarArchive, kind: ImageKind) -> String {
    let ext = match kind {
        ImageKind::Png => "png",
        ImageKind::Gif => "gif",
        ImageKind::Webp => "webp",
    };
    (1..)
        .map(|n| format!("{IMAGES_DIR}replaced-{n}.{ext}"))
        .find(|p| !archive.images.contains_key(p))
        .unwrap_or_default()
}

/// Leaves out the pictures this window added or replaced that nothing uses any more.
pub(super) fn drop_unused(archive: &mut AvatarArchive, swapped: &BTreeSet<String>) {
    let used: BTreeSet<String> = archive
        .manifest
        .image_paths()
        .into_iter()
        .map(str::to_owned)
        .collect();
    archive
        .images
        .retain(|path, _| !swapped.contains(path) || used.contains(path));
}
