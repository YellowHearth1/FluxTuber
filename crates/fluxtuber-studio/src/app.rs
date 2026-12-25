//! The window's state, its messages and the router. Handlers live in `app/<subject>.rs`,
//! screens in `pages/`.

mod arrange;
mod chroma;
mod collab;
mod costumes;
mod editor;
mod effects;
mod fluxer;
mod fx_editor;
mod guide;
mod import_report;
mod join;
mod links;
mod local_mic;
mod options;
mod picture;
mod points;
mod preview;
mod room;
mod roster;
mod rules;
mod settings;
mod shrink;
mod thumbs;
mod undo;
mod view;
mod wizard;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use iced::widget::scrollable;
use iced::{Subscription, Task};

use crate::api::{ApiError, Client, Snapshot};
use crate::i18n::t;
use crate::pages::{self, Page};
use crate::prefs::{Mode, Prefs};
use crate::server::{self, Found};
use crate::theme::{self, Colors};

pub use arrange::{
    Arrange, ArrangeMsg, BendKnob, JUMP_MS, LookFlag, MAX_JUMP_PX, MAX_SHAKE_PX,
    MAX_SHEET_SIDE_HERE, Tool, ZOOM_STEP,
};
pub use chroma::{ChromaMsg, Draft as ChromaDraft, SWATCHES};
pub use collab::CollabMsg;
pub use costumes::{Chosen, Costumes, CostumesMsg, LookKind, LookRef, Target as CostumeTarget};
pub use editor::{
    EditorMsg, Form as EditorForm, Note as EditorNote, Skipped, Slot,
    problem_text as editor_problem,
};
pub use effects::EffectsMsg;
pub use fluxer::FluxerMsg;
pub use fx_editor::{FxEditor, FxMsg, fields as fx_fields, is_text_field as fx_is_text};
pub use join::JoinMsg;
pub use links::LinksMsg;
pub use local_mic::LocalMicMsg;
pub use options::Options;
pub use picture::Picture;
pub use points::{Points, PointsMsg, Spot};
pub use preview::{Look, Voice, frame as preview_frame, layers as preview_layers};
pub use room::{Lasts, RoomMsg};
pub use roster::RosterMsg;
pub use rules::{
    MoodKind, Note, Open, Problem, RulesMsg, TargetKind, TriggerKind, mood_name, problem,
};
pub use settings::SettingsMsg;
pub use wizard::{Step as WizardStep, Wizard, WizardMsg};

/// How often the window reads the bot's state while a page shows it. The bot's state does not
/// come over the event socket, and a few small requests are cheaper than a second socket.
const POLL: Duration = Duration::from_secs(3);

/// The page's scroll area, so a new page or a newly opened editor starts at its top.
const PAGE_SCROLL: &str = "page";

/// Scrolls the page back to its top.
fn to_top() -> Task<Message> {
    iced::widget::operation::snap_to(PAGE_SCROLL, scrollable::RelativeOffset::START)
}

/// Scrolls the page to its end, where the avatar library card sits.
fn to_end() -> Task<Message> {
    iced::widget::operation::snap_to_end(PAGE_SCROLL)
}

/// Whether the server answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Conn {
    /// Looking for it or starting it.
    Starting,
    /// It answers.
    Online,
    /// It does not answer; the code says why.
    Offline(ApiError),
}

/// The window.
pub struct App {
    pub(crate) prefs: Prefs,
    pub(crate) client: Client,
    pub(crate) conn: Conn,
    pub(crate) page: Page,
    pub(crate) data: Option<Snapshot>,
    /// The last action failed: short code and detail.
    pub(crate) error: Option<ApiError>,
    /// A short "done" note after an action.
    pub(crate) notice: Option<String>,
    /// Canvas side of the drawing template the guide saves, in pixels.
    pub(crate) template_side: u32,
    /// The last deletion, which one press can take back until another page opens.
    pub(crate) undo: Option<undo::Undo>,
    pub(crate) fluxer: fluxer::Form,
    pub(crate) roster: roster::Form,
    pub(crate) room: room::Form,
    pub(crate) local_mic: local_mic::Form,
    pub(crate) join: join::Form,
    pub(crate) collab: collab::Form,
    pub(crate) rules: rules::Form,
    pub(crate) links: links::Form,
    pub(crate) effects: effects::Form,
    /// "Новий ефект", while it is open.
    pub(crate) wizard: Option<wizard::Wizard>,
    /// The manual effect editor, while it is open.
    pub(crate) fx: Option<fx_editor::FxEditor>,
    /// The avatar editor, while it is open.
    pub(crate) editor: Option<editor::Form>,
    /// "Прибрати тло" of one avatar, while it is open.
    pub(crate) chroma: Option<chroma::Draft>,
    /// «Куди влучати» for one avatar, while it is open.
    pub(crate) points: Option<points::Points>,
    pub(crate) arrange: Option<Box<arrange::Arrange>>,
    /// «Костюми» for one avatar, while it is open.
    pub(crate) costumes: Option<costumes::Costumes>,
    pub(crate) settings: settings::Form,
    pub(crate) guide_step: usize,
    screenshot: Option<PathBuf>,
    loading: bool,
}

/// Everything that can happen in the window.
#[derive(Debug, Clone)]
pub enum Message {
    /// Show a page.
    Go(Page),
    /// Switch between "Просто" and "Вручну".
    SetMode(Mode),
    /// How the streamer streams, which picks the start page's steps.
    SetWay(crate::prefs::Way),
    /// The server was found or started.
    Found(Result<Found, ApiError>),
    /// Read everything again.
    Refresh,
    /// Fresh data from the server.
    Loaded(Result<Box<Snapshot>, ApiError>),
    /// Something changed on the server (roster, speaking, effects).
    ServerEvent,
    /// An action finished.
    Done(Result<(), ApiError>),
    /// An avatar file was imported; the notice lists what the import changed.
    Imported(Result<crate::api::Imported, ApiError>),
    /// Hide the error or notice.
    Dismiss,
    /// Fluxer page.
    Fluxer(FluxerMsg),
    /// Avatars and people.
    Roster(RosterMsg),
    /// The room for friends.
    Room(RoomMsg),
    /// The microphone inside the program.
    LocalMic(LocalMicMsg),
    /// Joining a friend's room from the program.
    Join(JoinMsg),
    /// Collabs with other FluxTubers.
    Collab(CollabMsg),
    /// Settings page.
    Settings(SettingsMsg),
    /// Reward rules.
    Rules(RulesMsg),
    /// Connecting Twitch and SyrnykCast.
    Links(LinksMsg),
    /// The effects page.
    Effects(EffectsMsg),
    /// "Новий ефект".
    Wizard(WizardMsg),
    /// The manual effect editor.
    Fx(FxMsg),
    /// The avatar editor.
    Editor(EditorMsg),
    /// "Прибрати тло".
    Chroma(ChromaMsg),
    /// «Куди влучати».
    Points(PointsMsg),
    Arrange(ArrangeMsg),
    /// «Костюми».
    Costumes(CostumesMsg),
    /// Ctrl+Z (`false`) or Ctrl+Shift+Z (`true`): undo or redo in whatever editor is open.
    History(bool),
    /// Escape was pressed: closes the open editor.
    Escape,
    /// Copy the OBS link.
    CopyObs,
    /// The choices that go into the OBS link changed.
    ObsOptions(crate::prefs::ObsOptions),
    /// Copy some text, such as the picture description for an AI helper.
    CopyText(String),
    /// Open an address in the system browser.
    OpenUrl(String),
    /// Stop every effect on stream.
    StopEffects,
    /// Guide: go to step n.
    GuideStep(usize),
    /// Guide: save the empty drawing to start from.
    SaveTemplate,
    /// The guide's template will be this many pixels square.
    TemplateSide(u32),
    /// Bring back what was deleted last.
    UndoDelete,
    /// Shrink an avatar so the longer side of its canvas is this many pixels.
    ShrinkAvatar(String, u32),
    /// An avatar was shrunk: its id and its file from before, or why not.
    Shrunk(String, Result<Vec<u8>, ApiError>),
    /// Delete an avatar nobody wears from the library.
    DeleteAvatar(String),
    /// An avatar was deleted: its id and its file, or why not.
    AvatarDeleted(String, Result<Vec<u8>, ApiError>),
    /// The template was saved at this path, or why not; `None` when the user closed the
    /// chooser.
    TemplateSaved(Option<Result<String, String>>),
    /// A file was dropped on the window.
    FileDropped(PathBuf),
    /// Screenshot mode: the picture is taken.
    Shot(Option<iced::window::Screenshot>),
}

impl App {
    /// Builds the window and starts looking for the server.
    pub fn boot(options: Options) -> (Self, Task<Message>) {
        let client = Client::new(&options.prefs.server);
        let app = Self {
            client: client.clone(),
            conn: Conn::Starting,
            page: options.start.unwrap_or(Page::Start),
            data: None,
            error: None,
            notice: None,
            template_side: fluxtuber_format::builder::DEFAULT_CANVAS,
            undo: None,
            fluxer: fluxer::Form::default(),
            roster: roster::Form::default(),
            room: room::Form::default(),
            local_mic: local_mic::Form::default(),
            join: join::Form::default(),
            collab: collab::Form::default(),
            rules: rules::Form::default(),
            links: links::Form::default(),
            effects: effects::Form::default(),
            wizard: None,
            fx: None,
            editor: None,
            chroma: None,
            points: None,
            arrange: None,
            costumes: None,
            settings: settings::Form::new(&options.prefs),
            prefs: options.prefs,
            guide_step: 0,
            screenshot: options.screenshot,
            loading: false,
        };
        let find = Task::perform(server::ensure(client), Message::Found);
        (app, find)
    }

    /// Window title.
    pub fn title(&self) -> String {
        t!("app-title")
    }

    /// Window theme.
    pub fn theme(&self) -> iced::Theme {
        theme::iced_theme(self.prefs.theme)
    }

    /// The palette in use.
    pub(crate) fn colors(&self) -> Colors {
        theme::colors(self.prefs.theme)
    }

    fn refresh(&mut self) -> Task<Message> {
        if self.loading {
            return Task::none();
        }
        self.loading = true;
        Task::perform(self.client.clone().snapshot(), |r| {
            Message::Loaded(r.map(Box::new))
        })
    }

    /// Runs an action against the server, then reads everything again.
    pub(crate) fn act<F>(&mut self, action: F) -> Task<Message>
    where
        F: Future<Output = Result<(), ApiError>> + Send + 'static,
    {
        self.error = None;
        self.notice = None;
        Task::perform(action, Message::Done)
    }

    /// Routes a message to its handler.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Go(page) => {
                self.page = page;
                self.error = None;
                self.notice = None;
                self.undo = None;
                self.room.link = None;
                self.room.qr = None;
                self.collab.made = None;
                self.collab.look = None;
                Task::batch([self.refresh(), to_top()])
            }
            Message::SetMode(mode) => {
                self.prefs.mode = mode;
                self.prefs.save();
                Task::none()
            }
            Message::SetWay(way) => {
                self.prefs.way = way;
                self.prefs.save();
                Task::none()
            }
            Message::Found(Ok(_)) => {
                self.conn = Conn::Online;
                self.refresh()
            }
            Message::Found(Err(e)) => {
                self.conn = Conn::Offline(e);
                self.screenshot_task()
            }
            Message::Refresh | Message::ServerEvent => self.refresh(),
            Message::Loaded(result) => {
                self.loading = false;
                let first = self.data.is_none();
                match result {
                    Ok(data) => {
                        self.conn = Conn::Online;
                        self.fluxer.sync(&data.fluxer);
                        self.data = Some(*data);
                    }
                    Err(e) if e.code == "offline" => self.conn = Conn::Offline(e),
                    Err(e) => self.error = Some(e),
                }
                if first {
                    self.screenshot_task()
                } else {
                    Task::none()
                }
            }
            Message::Done(result) => {
                match result {
                    Ok(()) => self.notice = Some(t!("notice-saved")),
                    Err(e) => self.error = Some(e),
                }
                self.refresh()
            }
            Message::Imported(result) => {
                match result {
                    Ok(imported) => self.notice = Some(import_report::notice(&imported)),
                    Err(e) => self.error = Some(e),
                }
                self.refresh()
            }
            Message::Dismiss => {
                self.error = None;
                self.notice = None;
                Task::none()
            }
            Message::Fluxer(m) => self.update_fluxer(m),
            Message::Roster(m) => self.update_roster(m),
            Message::Room(m) => self.update_room(m),
            Message::LocalMic(m) => self.update_local_mic(m),
            Message::Join(m) => self.update_join(m),
            Message::Collab(m) => self.update_collab(m),
            Message::Settings(m) => self.update_settings(m),
            Message::Rules(m) => self.update_rules(m),
            Message::Effects(m) => self.update_effects(m),
            Message::Wizard(m) => self.update_wizard(m),
            Message::Fx(m) => self.update_fx(m),
            Message::Links(m) => self.update_links(m),
            Message::Chroma(m) => self.update_chroma(m),
            Message::Points(m) => self.update_points(m),
            Message::Arrange(m) => self.update_arrange(m),
            Message::Costumes(m) => self.update_costumes(m),
            Message::History(redo) => match self.page {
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
            },
            Message::Editor(m) => {
                let was_open = self.editor.is_some();
                let task = self.update_editor(m);
                Task::batch([task, self.editor_scroll(was_open)])
            }
            Message::Escape if self.fx.is_some() && self.page == Page::Effects => {
                self.fx_escape();
                Task::none()
            }
            Message::Escape if self.wizard.is_some() && self.page == Page::Effects => {
                self.wizard = None;
                to_top()
            }
            Message::Escape => {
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
            Message::CopyObs => {
                let Some(data) = &self.data else {
                    return Task::none();
                };
                let link = self.client.obs_url(&data.fluxer.voice_key, self.prefs.obs);
                self.prefs.obs_link_copied = true;
                self.prefs.save();
                self.notice = Some(t!("notice-copied"));
                iced::clipboard::write(link)
            }
            Message::ObsOptions(options) => {
                self.prefs.obs = options;
                self.prefs.save();
                Task::none()
            }
            Message::CopyText(text) => {
                self.notice = Some(t!("notice-copied"));
                iced::clipboard::write(text)
            }
            Message::OpenUrl(url) => {
                open_in_browser(&url);
                Task::none()
            }
            Message::StopEffects => {
                let client = self.client.clone();
                self.act(client.stop_effects())
            }
            Message::GuideStep(n) => {
                self.guide_step = n.min(pages::guide::STEPS - 1);
                Task::none()
            }
            Message::SaveTemplate => self.save_template(),
            Message::UndoDelete => self.undo_delete(),
            Message::ShrinkAvatar(id, side) => self.shrink_avatar(id, side),
            Message::Shrunk(id, result) => self.shrunk(id, result),
            Message::DeleteAvatar(id) => self.delete_avatar(id),
            Message::AvatarDeleted(id, result) => self.avatar_deleted(id, result),
            Message::TemplateSide(side) => {
                self.template_side = side;
                Task::none()
            }
            Message::TemplateSaved(result) => {
                match result {
                    Some(Ok(path)) => self.notice = Some(t!("guide-template-saved", path = path)),
                    Some(Err(e)) => self.notice = Some(t!("guide-template-failed", why = e)),
                    None => {}
                }
                Task::none()
            }
            Message::FileDropped(path)
                if path
                    .extension()
                    .is_some_and(|e| e == fluxtuber_format::effect::container::FILE_EXTENSION) =>
            {
                self.page = Page::Effects;
                self.import_effect(path)
            }
            Message::FileDropped(path) => {
                self.page = Page::Avatars;
                if self.editor.is_some() {
                    return self.update_editor(EditorMsg::Add(Slot::Dropped, vec![path]));
                }
                self.import_file(path)
            }
            Message::Shot(shot) => {
                if let (Some(shot), Some(path)) = (shot, &self.screenshot)
                    && let Err(e) = crate::shot::save(path, &shot)
                {
                    eprintln!("fluxtuber-studio: screenshot failed: {e}");
                }
                iced::exit()
            }
        }
    }

    fn screenshot_task(&self) -> Task<Message> {
        if self.screenshot.is_none() {
            return Task::none();
        }
        // Give the layout a moment, then take the picture of the newest window.
        Task::perform(tokio::time::sleep(Duration::from_millis(700)), |()| ())
            .then(|()| iced::window::latest())
            .then(|id| match id {
                Some(id) => iced::window::screenshot(id).map(|s| Message::Shot(Some(s))),
                None => Task::done(Message::Shot(None)),
            })
    }

    /// Background work: the server's event socket, a slow poll while a page shows the bot, and
    /// dropped files.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![iced::event::listen_with(
            |event, status, _window| match event {
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::FileDropped(path))
                }
                // Only when no widget took it: an open list or a typing field closes first.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                }) if status == iced::event::Status::Ignored => Some(Message::Escape),
                // Ctrl+Z and Ctrl+Shift+Z by the key's place, so they work in any layout.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    physical_key:
                        iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyZ),
                    modifiers,
                    ..
                }) if modifiers.command() => Some(Message::History(modifiers.shift())),
                _ => None,
            },
        )];
        // The live preview asks for the clock only as often as its picture can change.
        if let Some(a) = self
            .arrange
            .as_ref()
            .filter(|a| a.preview && self.page == Page::Avatars)
        {
            subs.push(
                iced::time::every(a.preview_tick())
                    .map(|now: Instant| Message::Arrange(ArrangeMsg::Tick(now))),
            );
        }
        if self.conn == Conn::Online {
            subs.push(Subscription::run_with(
                self.client.events_url(),
                server_events,
            ));
            // The loudness bar on the «Мікрофон» page moves about seven times a second.
            if self.page == Page::Mic {
                subs.push(
                    iced::time::every(Duration::from_millis(150))
                        .map(|_: Instant| Message::LocalMic(LocalMicMsg::Tick)),
                );
            }
            // While this program is in a friend's room, the Room page looks every 2 seconds.
            if self.page == Page::Room && self.join_live() {
                subs.push(
                    iced::time::every(Duration::from_secs(2))
                        .map(|_: Instant| Message::Join(JoinMsg::Tick)),
                );
            }
            if self.page == Page::Room && self.collab_live() {
                subs.push(
                    iced::time::every(Duration::from_secs(3))
                        .map(|_: Instant| Message::Collab(CollabMsg::Tick)),
                );
            }
            // The Rewards page also shows recent rewards, which arrive without an event when
            // nothing plays, so it is read again while it is open.
            if matches!(
                self.page,
                Page::Start | Page::Voice | Page::Obs | Page::Rewards | Page::Effects
            ) {
                subs.push(iced::time::every(POLL).map(|_: Instant| Message::Refresh));
            }
        }
        Subscription::batch(subs)
    }
}

/// The server's event socket. Any event means "read again"; the socket reconnects by itself.
#[expect(
    clippy::ptr_arg,
    reason = "Subscription::run_with hands the data over as &String"
)]
fn server_events(url: &String) -> impl futures_util::Stream<Item = Message> + use<> {
    let url = url.clone();
    iced::stream::channel(8, async move |mut out| {
        loop {
            if let Ok((mut socket, _)) = tokio_tungstenite::connect_async(url.as_str()).await {
                while let Some(Ok(message)) = socket.next().await {
                    if message.is_text() && out.send(Message::ServerEvent).await.is_err() {
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

/// Opens a web address with the desktop's default program.
pub(crate) fn open_in_browser(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let spawned = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Ok(mut child) = spawned {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}
