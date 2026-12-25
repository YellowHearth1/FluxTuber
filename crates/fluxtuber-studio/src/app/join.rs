//! «Кімната друга» on the Room page: joining a friend's room from the program.

use iced::Task;

use super::{App, Message};
use crate::api::{ApiError, JoinState, JoinView};

/// What the card keeps while the streamer types.
#[derive(Debug, Default)]
pub struct Form {
    pub link: String,
}

#[derive(Debug, Clone)]
pub enum JoinMsg {
    Link(String),
    /// Pair with the room behind the typed link.
    Join,
    /// Open the friend's page again to compare the code.
    OpenPage,
    Leave,
    /// Time to look whether the friend's door answered.
    Tick,
    Read(Result<JoinView, ApiError>),
    /// The answer to Join: the browser opens the friend's page.
    Started(Result<JoinView, ApiError>),
}

fn msg(m: JoinMsg) -> Message {
    Message::Join(m)
}

impl App {
    /// The link to a friend's room as last read.
    pub(crate) fn join_view(&self) -> JoinView {
        self.data
            .as_ref()
            .map(|d| d.member_link.clone())
            .unwrap_or_default()
    }

    /// While the link is up or on its way the card is read again every few seconds, so a
    /// friend taking the program back shows without a click.
    pub(crate) fn join_live(&self) -> bool {
        matches!(
            self.join_view().state,
            JoinState::Pairing { .. } | JoinState::Connecting | JoinState::Connected
        )
    }

    fn set_join_view(&mut self, view: JoinView) {
        if let Some(data) = &mut self.data {
            data.member_link = view;
        }
    }

    pub(super) fn update_join(&mut self, message: JoinMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            JoinMsg::Link(link) => {
                self.join.link = link;
                Task::none()
            }
            JoinMsg::Join => {
                self.error = None;
                let link = self.join.link.trim().to_owned();
                Task::perform(client.join_room(link), |r| msg(JoinMsg::Started(r)))
            }
            JoinMsg::Started(Ok(view)) => {
                self.join.link.clear();
                let open = match &view.state {
                    JoinState::Pairing { sign_in_url, .. } => {
                        Task::done(Message::OpenUrl(sign_in_url.clone()))
                    }
                    _ => Task::none(),
                };
                self.set_join_view(view);
                open
            }
            JoinMsg::OpenPage => match self.join_view().state {
                JoinState::Pairing { sign_in_url, .. } => Task::done(Message::OpenUrl(sign_in_url)),
                _ => Task::none(),
            },
            JoinMsg::Leave => Task::perform(client.leave_room(), |r| msg(JoinMsg::Read(r))),
            JoinMsg::Tick => Task::perform(client.member_link(), |r| msg(JoinMsg::Read(r))),
            JoinMsg::Read(Ok(view)) => {
                self.set_join_view(view);
                Task::none()
            }
            JoinMsg::Started(Err(e)) | JoinMsg::Read(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
        }
    }
}
