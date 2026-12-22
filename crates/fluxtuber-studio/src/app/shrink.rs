//! Shrinking a very big avatar, for example one drawn at 4K by accident, to a lighter canvas.
//! The file from before is kept, so «Повернути» takes the shrink back.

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
                let name = self
                    .data
                    .as_ref()
                    .and_then(|s| s.avatars.iter().find(|a| a.id == id))
                    .map_or_else(|| id.clone(), |a| a.name.clone());
                self.undo = Some(Undo::Avatar(id, name, before));
            }
            Err(e) => self.error = Some(e),
        }
        self.refresh()
    }
}
