//! The «Мікрофон» page's messages: the microphone inside the program.

use iced::Task;

use super::{App, Message};
use crate::api::{ApiError, LocalMicSettings, LocalMicView};

/// What the page keeps while a slider moves.
#[derive(Debug, Default)]
pub struct Form {
    /// The settings as the slider shows them, saved when it is let go.
    pub draft: Option<LocalMicSettings>,
}

/// «Мікрофон» page messages.
#[derive(Debug, Clone)]
pub enum LocalMicMsg {
    /// A switch or a list changed: save at once.
    Set(LocalMicSettings),
    /// A slider moves.
    Slide(LocalMicSettings),
    /// The slider was let go: save what it shows.
    SlideEnd,
    /// Store this vowel from the next second of voice.
    StoreVowel(fluxtuber_format::Vowel),
    /// Back to the usual vowels.
    ClearVowels,
    /// Set the threshold from the next seconds of quiet.
    MeasureQuiet,
    /// Time to read the loudness again.
    Tick,
    /// The server answered.
    Read(Result<LocalMicView, ApiError>),
}

impl App {
    /// The settings as the page shows them now.
    pub(crate) fn local_mic_settings(&self) -> LocalMicSettings {
        self.local_mic.draft.clone().unwrap_or_else(|| {
            self.data
                .as_ref()
                .map(|d| d.local_mic.settings.clone())
                .unwrap_or_default()
        })
    }

    pub(super) fn update_local_mic(&mut self, message: LocalMicMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            LocalMicMsg::Set(settings) => {
                self.local_mic.draft = None;
                self.act(client.set_local_mic(settings))
            }
            LocalMicMsg::Slide(settings) => {
                self.local_mic.draft = Some(settings);
                Task::none()
            }
            LocalMicMsg::SlideEnd => match self.local_mic.draft.take() {
                Some(settings) => self.act(client.set_local_mic(settings)),
                None => Task::none(),
            },
            LocalMicMsg::StoreVowel(vowel) => self.act(client.store_vowel(vowel)),
            LocalMicMsg::ClearVowels => self.act(client.clear_vowels()),
            LocalMicMsg::MeasureQuiet => {
                self.local_mic.draft = None;
                self.act(client.measure_quiet())
            }
            LocalMicMsg::Tick => Task::perform(client.local_mic(), |r| {
                Message::LocalMic(LocalMicMsg::Read(r))
            }),
            LocalMicMsg::Read(Ok(view)) => {
                if let Some(data) = &mut self.data {
                    data.local_mic = view;
                }
                Task::none()
            }
            // A missed reading shows the old loudness a moment longer.
            LocalMicMsg::Read(Err(_)) => Task::none(),
        }
    }
}
