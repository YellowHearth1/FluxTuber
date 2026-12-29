//! Moving around the window: changing page, Escape, undo and redo for the editor that is
//! open, and copying the OBS link.

use iced::Task;

use super::{App, ArrangeMsg, FaceMsg, FxMsg, Message, Page, PointsMsg, to_top};
use crate::i18n::t;

impl App {
    /// Opens a page and closes what only made sense on the old one.
    pub(super) fn go(&mut self, page: Page) -> Task<Message> {
        self.page = page;
        self.error = None;
        self.notice = None;
        self.undo = None;
        self.room.link = None;
        self.room.qr = None;
        self.collab.made = None;
        self.collab.look = None;
        self.deck.listening = None;
        let face = if page == Page::Face {
            self.update_face(FaceMsg::Tick)
        } else {
            Task::none()
        };
        Task::batch([self.refresh(), to_top(), face])
    }

    /// Undo or redo in whichever editor is open on this page.
    pub(super) fn history(&mut self, redo: bool) -> Task<Message> {
        match self.page {
            Page::Effects if self.fx.is_some() => {
                self.update_fx(if redo { FxMsg::Redo } else { FxMsg::Undo })
            }
            Page::Avatars if self.arrange.is_some() => self.update_arrange(if redo {
                ArrangeMsg::Redo
            } else {
                ArrangeMsg::Undo
            }),
            Page::Avatars if self.points.is_some() => self.update_points(if redo {
                PointsMsg::Redo
            } else {
                PointsMsg::Undo
            }),
            _ => Task::none(),
        }
    }

    /// Escape closes the innermost thing that is open.
    pub(super) fn escape(&mut self) -> Task<Message> {
        if self.deck.listening.is_some() {
            self.deck.listening = None;
            return Task::none();
        }
        if self.fx.is_some() && self.page == Page::Effects {
            self.fx_escape();
            return Task::none();
        }
        if self.wizard.is_some() && self.page == Page::Effects {
            self.wizard = None;
            return to_top();
        }
        let was_open = self.editor.is_some();
        if !self.editor_escape() {
            self.rules.open = None;
            self.chroma = None;
            self.points = None;
            self.costumes = None;
            // Unsaved placing is not thrown away by a stray Escape.
            if !self.arrange.as_ref().is_some_and(|a| a.changed()) {
                self.arrange = None;
            }
        }
        self.editor_scroll(was_open)
    }

    /// Copies the overlay link for OBS with the chosen options and layout.
    pub(super) fn copy_obs(&mut self) -> Task<Message> {
        let Some(data) = &self.data else {
            return Task::none();
        };
        let layout = self
            .prefs
            .obs_layout
            .as_deref()
            .filter(|n| data.layouts.contains_key(*n));
        let link = self
            .client
            .obs_url_with(&data.fluxer.voice_key, self.prefs.obs, layout);
        self.prefs.obs_link_copied = true;
        self.prefs.save();
        self.notice = Some(t!("notice-copied"));
        iced::clipboard::write(link)
    }
}
