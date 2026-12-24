//! Shrinking a very big avatar, for example one drawn at 4K by accident, to a lighter canvas,
//! and deleting one from the library. The file from before is kept, so «Повернути» takes
//! either back.

use iced::Task;

use super::undo::Undo;
use super::{App, Message};
use crate::api::ApiError;
use crate::i18n::t;

impl App {
    pub(super) fn shrink_avatar(&mut self, id: String, side: u32) -> Task<Message> {
        self.error = None;
        self.notice = Some(t!("shrink-working"));
        let client = self.client.clone();
        Task::perform(client.shrink_avatar(id.clone(), side), move |r| {
            Message::Shrunk(id.clone(), r)
        })
    }

    pub(super) fn shrunk(
        &mut self,
        id: String,
        result: Result<Vec<u8>, ApiError>,
    ) -> Task<Message> {
        self.notice = None;
        match result {
            Ok(before) => {
                let name = self.avatar_name(&id);
                self.undo = Some(Undo::Avatar(id, name, before));
            }
            Err(e) => self.error = Some(e),
        }
        self.refresh()
    }

    pub(super) fn delete_avatar(&mut self, id: String) -> Task<Message> {
        self.error = None;
        let client = self.client.clone();
        Task::perform(client.delete_avatar(id.clone()), move |r| {
            Message::AvatarDeleted(id.clone(), r)
        })
    }

    pub(super) fn avatar_deleted(
        &mut self,
        id: String,
        result: Result<Vec<u8>, ApiError>,
    ) -> Task<Message> {
        match result {
            Ok(file) => {
                let name = self.avatar_name(&id);
                self.undo = Some(Undo::Deleted(name, file));
            }
            Err(e) => self.error = Some(e),
        }
        self.refresh()
    }

    /// The avatar's name as the library lists it, or its id.
    fn avatar_name(&self, id: &str) -> String {
        self.data
            .as_ref()
            .and_then(|s| s.avatars.iter().find(|a| a.id == id))
            .map_or_else(|| id.to_owned(), |a| a.name.clone())
    }
}
