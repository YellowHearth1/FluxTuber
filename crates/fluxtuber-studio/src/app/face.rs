//! The «Камера» page's messages: face tracking on the server.

use iced::Task;

use super::{App, Message};
use crate::api::{ApiError, CameraInfo, FaceSettings, FaceView};

/// What the page keeps.
#[derive(Debug, Default)]
pub struct Form {
    /// The server's latest answer.
    pub view: Option<FaceView>,
    /// The settings as the slider shows them, saved when it is let go.
    pub draft: Option<FaceSettings>,
    /// The cameras of the server's computer, once looked for.
    pub cameras: Option<Vec<CameraInfo>>,
    /// The models are being downloaded.
    pub fetching: bool,
}

/// «Камера» page messages.
#[derive(Debug, Clone)]
pub enum FaceMsg {
    /// A switch or a list changed: save at once.
    Set(FaceSettings),
    /// The slider moves.
    Slide(FaceSettings),
    /// The slider was let go: save what it shows.
    SlideEnd,
    /// «Сиджу прямо».
    Straight,
    /// Time to read again.
    Tick,
    /// The server answered a reading.
    Read(Result<FaceView, ApiError>),
    /// The server answered a change.
    Saved(Result<FaceView, ApiError>),
    /// «Знайти камери».
    LookForCameras,
    /// The server listed its cameras.
    Cameras(Result<Vec<CameraInfo>, ApiError>),
    /// «Завантажити моделі»; `true` takes the exact one too.
    FetchModels(bool),
}

impl App {
    /// The settings as the page shows them now.
    pub(crate) fn face_settings(&self) -> FaceSettings {
        self.face.draft.clone().unwrap_or_else(|| {
            self.face
                .view
                .as_ref()
                .map(|v| v.settings.clone())
                .unwrap_or_default()
        })
    }

    pub(super) fn update_face(&mut self, message: FaceMsg) -> Task<Message> {
        let client = self.client.clone();
        let saved = |r| Message::Face(FaceMsg::Saved(r));
        match message {
            FaceMsg::Set(settings) => {
                self.face.draft = None;
                Task::perform(client.set_face(settings), saved)
            }
            FaceMsg::Slide(settings) => {
                self.face.draft = Some(settings);
                Task::none()
            }
            FaceMsg::SlideEnd => match self.face.draft.take() {
                Some(settings) => Task::perform(client.set_face(settings), saved),
                None => Task::none(),
            },
            FaceMsg::Straight => Task::perform(client.face_straight(), saved),
            FaceMsg::Tick => {
                let read =
                    Task::perform(client.clone().face(), |r| Message::Face(FaceMsg::Read(r)));
                if self.face.cameras.is_none() {
                    // Looked for once when the page opens; the button looks again.
                    self.face.cameras = Some(Vec::new());
                    Task::batch([read, self.update_face(FaceMsg::LookForCameras)])
                } else {
                    read
                }
            }
            FaceMsg::LookForCameras => Task::perform(client.face_cameras(), |r| {
                Message::Face(FaceMsg::Cameras(r))
            }),
            FaceMsg::Cameras(Ok(list)) => {
                self.face.cameras = Some(list);
                Task::none()
            }
            FaceMsg::Cameras(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
            FaceMsg::FetchModels(exact) => {
                self.face.fetching = true;
                Task::perform(client.fetch_face_models(exact), saved)
            }
            FaceMsg::Read(Ok(view)) => {
                self.face.view = Some(view);
                Task::none()
            }
            // A missed reading shows the old one a moment longer.
            FaceMsg::Read(Err(_)) => Task::none(),
            FaceMsg::Saved(Ok(view)) => {
                self.face.fetching = false;
                self.face.view = Some(view);
                self.error = None;
                self.notice = Some(crate::i18n::t!("notice-saved"));
                Task::none()
            }
            FaceMsg::Saved(Err(e)) => {
                self.face.fetching = false;
                self.error = Some(e);
                Task::none()
            }
        }
    }
}
