//! The guide's drawing template: an empty layered drawing with one named layer per part,
//! saved where the artist chooses, so they can open it in Krita and start drawing.

use iced::Task;

use super::{App, Message};
use crate::i18n::{self, t};
use crate::picker::Picker;

/// The name the save dialog suggests.
const SUGGESTED: &str = "fluxtuber-template.ora";

impl App {
    /// Asks where to save the template, fetches it from the server and writes it. Without a
    /// file chooser the browser downloads it instead.
    pub(super) fn save_template(&mut self) -> Task<Message> {
        let lang = i18n::current();
        let Some(picker) = Picker::installed() else {
            return Task::done(Message::OpenUrl(self.client.template_url(lang)));
        };
        let client = self.client.clone();
        let title = t!("guide-template-title");
        Task::perform(
            async move {
                let path = tokio::task::spawn_blocking(move || picker.save_as(&title, SUGGESTED))
                    .await
                    .ok()
                    .flatten()?;
                let saved = match client.drawing_template(lang).await {
                    Ok(bytes) => std::fs::write(&path, bytes)
                        .map(|()| path.display().to_string())
                        .map_err(|e| e.to_string()),
                    Err(e) => Err(crate::pages::error_text(&e)),
                };
                Some(saved)
            },
            Message::TemplateSaved,
        )
    }
}
