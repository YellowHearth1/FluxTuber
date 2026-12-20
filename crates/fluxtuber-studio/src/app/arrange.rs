//! «Розставити частини» on the Avatars page (docs/editor/ASSEMBLY-EDITOR.md, stage A1): the
//! avatar's parts on a canvas, where the streamer picks a part and moves, turns or sizes it
//! with the mouse, moves the point it turns about and changes which part lies on top. Saving
//! writes the changed avatar file back under the same id.

use std::collections::HashMap;

use fluxtuber_format::builder::{self, LayerRole};
use fluxtuber_format::{AvatarArchive, AvatarBody, Part, Point};
use iced::Task;

use super::picture::{Picture, decode};
use super::{App, Message};
use crate::api::ApiError;
use crate::arrange;
use crate::avatar_pose::{self, Look, Placed};
use crate::i18n::t;

/// Undo steps kept.
const UNDO_STEPS: usize = 100;
/// Closest a size drag may start to the pivot, in canvas pixels; nearer, sizes jump.
const SIZE_GRIP: f32 = 4.0;
/// How far in and out the canvas zooms, as a multiple of the whole picture.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 8.0;
/// One step of the zoom buttons.
pub const ZOOM_STEP: f32 = 1.25;
/// How often the live preview moves on, in milliseconds.
pub const PREVIEW_TICK_MS: u32 = 50;

/// What part of the canvas the editor shows: how close, and which canvas point is in the
/// middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f32,
    pub centre: Point,
}

impl View {
    /// The whole picture.
    pub fn whole(canvas: (f32, f32)) -> Self {
        Self {
            zoom: 1.0,
            centre: Point {
                x: canvas.0 / 2.0,
                y: canvas.1 / 2.0,
            },
        }
    }

    /// Zooms by `factor`, keeping the canvas point `about` where it is on the screen.
    pub fn zoomed(self, factor: f32, about: Point) -> Self {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let keep = self.zoom / zoom;
        Self {
            zoom,
            centre: Point {
                x: about.x - (about.x - self.centre.x) * keep,
                y: about.y - (about.y - self.centre.y) * keep,
            },
        }
    }
}

/// What a drag on the canvas does to the chosen part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Move,
    Turn,
    Size,
    Pivot,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Move, Tool::Turn, Tool::Size, Tool::Pivot];
}

/// Which state of the avatar the canvas shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookFlag {
    Talking,
    EyesClosed,
    MicOff,
    SoundOff,
}

impl LookFlag {
    pub const ALL: [LookFlag; 4] = [
        LookFlag::Talking,
        LookFlag::EyesClosed,
        LookFlag::MicOff,
        LookFlag::SoundOff,
    ];

    pub fn get(self, look: &Look) -> bool {
        match self {
            LookFlag::Talking => look.talking,
            LookFlag::EyesClosed => look.eyes_closed,
            LookFlag::MicOff => look.mic_off,
            LookFlag::SoundOff => look.sound_off,
        }
    }

    fn flip(self, look: &mut Look) {
        let slot = match self {
            LookFlag::Talking => &mut look.talking,
            LookFlag::EyesClosed => &mut look.eyes_closed,
            LookFlag::MicOff => &mut look.mic_off,
            LookFlag::SoundOff => &mut look.sound_off,
        };
        *slot = !*slot;
    }
}

/// A drag under way, with what it started from.
#[derive(Debug, Clone, Copy)]
enum Gesture {
    /// The pointer's offset from the part's origin.
    Move {
        dx: f32,
        dy: f32,
    },
    /// The pointer's angle around the origin and the part's angle on the canvas.
    Turn {
        from: f32,
        angle: f32,
    },
    /// The pointer's distance from the origin and the part's own size.
    Size {
        from: f32,
        scale: f32,
    },
    Pivot,
}

/// The open «Розставити частини».
#[derive(Debug)]
pub struct Arrange {
    pub avatar: String,
    /// `None` while the file loads.
    archive: Option<AvatarArchive>,
    pub parts: Vec<Part>,
    saved: Vec<Part>,
    pub pictures: HashMap<String, Picture>,
    pub look: Look,
    pub view: View,
    /// The live preview runs: the avatar talks and blinks on its own.
    pub preview: bool,
    /// Milliseconds since the preview started.
    clock_ms: u32,
    pub tool: Tool,
    pub chosen: Option<String>,
    gesture: Option<Gesture>,
    /// A slider is being dragged: its first change was kept for undo.
    sliding: bool,
    undo: Vec<Vec<Part>>,
    redo: Vec<Vec<Part>>,
    pub saving: bool,
}

impl Arrange {
    fn new(avatar: String) -> Self {
        Self {
            avatar,
            archive: None,
            parts: Vec::new(),
            saved: Vec::new(),
            pictures: HashMap::new(),
            look: Look::REST,
            view: View::whole((1.0, 1.0)),
            preview: false,
            clock_ms: 0,
            tool: Tool::Move,
            chosen: None,
            gesture: None,
            sliding: false,
            undo: Vec::new(),
            redo: Vec::new(),
            saving: false,
        }
    }

    pub fn loaded(&self) -> bool {
        self.archive.is_some()
    }

    pub fn changed(&self) -> bool {
        self.parts != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The canvas size in pixels.
    pub fn canvas(&self) -> (f32, f32) {
        self.archive.as_ref().map_or((1.0, 1.0), |a| {
            (
                a.manifest.canvas.width as f32,
                a.manifest.canvas.height as f32,
            )
        })
    }

    /// The state shown now: the chosen one, with talking and blinking from the live preview
    /// while it runs.
    pub fn look_now(&self) -> Look {
        if !self.preview {
            return self.look;
        }
        Look {
            talking: arrange::talking_at(self.clock_ms),
            eyes_closed: arrange::blinking_at(self.clock_ms, self.effects().blink),
            ..self.look
        }
    }

    /// How high the avatar jumps in the live preview now, in canvas pixels.
    pub fn lift_now(&self) -> f32 {
        if self.preview {
            arrange::lift_at(self.clock_ms, self.effects().bounce_on_talk)
        } else {
            0.0
        }
    }

    fn effects(&self) -> fluxtuber_format::Effects {
        self.archive
            .as_ref()
            .map(|a| a.manifest.effects.clone())
            .unwrap_or_default()
    }

    /// The pictures shown now, bottom first.
    pub fn pose(&self) -> Vec<Placed> {
        avatar_pose::pose(&self.parts, self.look_now())
    }

    pub fn chosen_part(&self) -> Option<&Part> {
        let id = self.chosen.as_deref()?;
        self.parts.iter().find(|p| p.id == id)
    }

    /// The topmost shown part drawn at this canvas point.
    pub fn part_at(&self, p: Point) -> Option<String> {
        self.pose().into_iter().rev().find_map(|placed| {
            let picture = self.pictures.get(&placed.image)?;
            let frame = avatar_pose::World {
                x: placed.x,
                y: placed.y,
                angle_deg: placed.angle_deg,
                scale: placed.scale,
            };
            let (lx, ly) = frame.unapply(p.x, p.y);
            picture
                .solid_at(lx + placed.pivot_x, ly + placed.pivot_y)
                .then_some(placed.id)
        })
    }

    /// Keeps the parts before a change, for undo.
    fn remember(&mut self) {
        self.undo.push(self.parts.clone());
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// A press on the canvas: picks a part with «Рухати», or starts the chosen tool.
    fn press(&mut self, p: Point) {
        if self.tool == Tool::Move {
            self.chosen = self.part_at(p).or_else(|| self.chosen.clone());
        }
        let Some(id) = self.chosen.clone() else {
            return;
        };
        let Some((world, _)) = arrange::frames(&self.parts, &id) else {
            return;
        };
        let (dx, dy) = (p.x - world.x, p.y - world.y);
        let gesture = match self.tool {
            Tool::Move => Gesture::Move { dx, dy },
            Tool::Turn => Gesture::Turn {
                from: dy.atan2(dx).to_degrees(),
                angle: world.angle_deg,
            },
            Tool::Size => {
                let from = dx.hypot(dy);
                if from < SIZE_GRIP {
                    return;
                }
                let scale = self.chosen_part().map_or(1.0, |part| part.scale);
                Gesture::Size { from, scale }
            }
            Tool::Pivot => {
                if self.chosen_part().is_none_or(|part| part.image.is_none()) {
                    return;
                }
                Gesture::Pivot
            }
        };
        self.remember();
        self.gesture = Some(gesture);
        self.drag(p);
    }

    /// The pointer moved during a drag.
    fn drag(&mut self, p: Point) {
        let (Some(gesture), Some(id)) = (self.gesture, self.chosen.clone()) else {
            return;
        };
        let Some((world, _)) = arrange::frames(&self.parts, &id) else {
            return;
        };
        let parts = &mut self.parts;
        match gesture {
            Gesture::Move { dx, dy } => arrange::move_to(parts, &id, p.x - dx, p.y - dy),
            Gesture::Turn { from, angle } => {
                let now = (p.y - world.y).atan2(p.x - world.x).to_degrees();
                arrange::turn_to(parts, &id, angle + now - from);
            }
            Gesture::Size { from, scale } => {
                let now = (p.x - world.x).hypot(p.y - world.y);
                arrange::size_to(parts, &id, scale * now / from);
            }
            Gesture::Pivot => {
                let Some(part) = parts.iter().find(|x| x.id == id) else {
                    return;
                };
                let (lx, ly) = world.unapply(p.x, p.y);
                let (px, py) = (lx + part.pivot_x, ly + part.pivot_y);
                arrange::set_pivot(parts, &id, px, py);
            }
        }
    }

    /// A slider changed one number of the chosen part; the first change of a slide is one
    /// undo step.
    fn slide(&mut self, change: impl FnOnce(&mut Part)) {
        if !self.sliding {
            self.remember();
            self.sliding = true;
        }
        let Some(id) = self.chosen.clone() else {
            return;
        };
        if let Some(part) = self.parts.iter_mut().find(|p| p.id == id) {
            change(part);
        }
    }
}

/// «Розставити частини» messages.
#[derive(Debug, Clone)]
pub enum ArrangeMsg {
    /// Open or close it for an avatar.
    Toggle(String),
    Loaded(Result<Box<Loaded>, ApiError>),
    Tool(Tool),
    Look(LookFlag),
    Choose(String),
    /// What part of the canvas shows.
    View(View),
    /// Zoom in (`true`) or out by one step around the middle.
    ZoomStep(bool),
    WholeView,
    /// Start or stop the live preview.
    Preview,
    Tick,
    /// When the chosen part shows.
    Role(LayerRole),
    /// Whether the chosen part sways.
    Sway(bool),
    /// The mouse on the canvas, in canvas pixels.
    Press(Point),
    Drag(Point),
    Release,
    /// The chosen part's own turn, in degrees.
    Angle(f32),
    /// The chosen part's own size.
    Scale(f32),
    SlideEnd,
    /// One step up or down among the layers.
    Restack(bool),
    /// No turn and the picture's own size for the chosen part.
    Straighten,
    Undo,
    Redo,
    Save,
}

/// The avatar file and its decoded pictures, by path.
pub type Loaded = (AvatarArchive, Vec<(String, Picture)>);

async fn load(client: crate::api::Client, id: String) -> Result<Box<Loaded>, ApiError> {
    let bytes = client.export_avatar(id).await?;
    unpack(bytes).await
}

async fn unpack(bytes: Vec<u8>) -> Result<Box<Loaded>, ApiError> {
    tokio::task::spawn_blocking(move || {
        let archive = AvatarArchive::read(&bytes).map_err(|e| ApiError {
            code: "bad_avatar_file".into(),
            detail: e.to_string(),
        })?;
        let pictures = archive
            .images
            .iter()
            .filter_map(|(path, bytes)| decode(bytes).map(|p| (path.clone(), p)))
            .collect();
        Ok(Box::new((archive, pictures)))
    })
    .await
    .map_err(|e| ApiError {
        code: "server".into(),
        detail: e.to_string(),
    })?
}

/// Writes the changed file, sends it, and reads it back as the server now has it.
async fn save(
    client: crate::api::Client,
    id: String,
    archive: AvatarArchive,
) -> Result<Box<Loaded>, ApiError> {
    let bytes = archive.write().map_err(|e| ApiError {
        code: "bad_avatar_file".into(),
        detail: e.to_string(),
    })?;
    client.replace_avatar(id, bytes.clone()).await?;
    unpack(bytes).await
}

fn rig_parts(archive: &AvatarArchive) -> Vec<Part> {
    match &archive.manifest.avatar {
        AvatarBody::Rig(rig) => rig.parts.clone(),
        AvatarBody::Frames(_) => Vec::new(),
    }
}

impl App {
    pub(super) fn update_arrange(&mut self, message: ArrangeMsg) -> Task<Message> {
        match message {
            ArrangeMsg::Toggle(id) => {
                if self.arrange.as_ref().is_some_and(|a| a.avatar == id) {
                    self.arrange = None;
                    return Task::none();
                }
                self.chroma = None;
                self.costumes = None;
                self.points = None;
                self.arrange = Some(Box::new(Arrange::new(id.clone())));
                return Task::perform(load(self.client.clone(), id), |r| {
                    Message::Arrange(ArrangeMsg::Loaded(r))
                });
            }
            ArrangeMsg::Loaded(Ok(loaded)) => {
                let (archive, pictures) = *loaded;
                if let Some(a) = self.arrange.as_mut() {
                    let was_saving = a.saving;
                    a.saving = false;
                    if !was_saving {
                        let c = &archive.manifest.canvas;
                        a.view = View::whole((c.width as f32, c.height as f32));
                    }
                    a.parts = rig_parts(&archive);
                    a.saved = a.parts.clone();
                    a.pictures = pictures.into_iter().collect();
                    a.archive = Some(archive);
                    if a.chosen_part().is_none() {
                        a.chosen = None;
                    }
                    if was_saving {
                        self.notice = Some(t!("arrange-saved"));
                    }
                }
            }
            ArrangeMsg::Loaded(Err(e)) => {
                match self.arrange.as_mut() {
                    Some(a) if a.saving => a.saving = false,
                    _ => self.arrange = None,
                }
                self.error = Some(e);
            }
            ArrangeMsg::Save => return self.save_arrange(),
            other => {
                if let Some(a) = self.arrange.as_mut() {
                    edit(a, other);
                }
            }
        }
        Task::none()
    }

    fn save_arrange(&mut self) -> Task<Message> {
        let Some(a) = self.arrange.as_mut() else {
            return Task::none();
        };
        let Some(mut archive) = a.archive.clone() else {
            return Task::none();
        };
        if let AvatarBody::Rig(rig) = &mut archive.manifest.avatar {
            rig.parts = a.parts.clone();
        }
        a.saving = true;
        self.error = None;
        Task::perform(save(self.client.clone(), a.avatar.clone(), archive), |r| {
            Message::Arrange(ArrangeMsg::Loaded(r))
        })
    }
}

/// Changes that stay inside the open editor.
fn edit(a: &mut Arrange, message: ArrangeMsg) {
    match message {
        ArrangeMsg::Tool(tool) => a.tool = tool,
        ArrangeMsg::Look(flag) => flag.flip(&mut a.look),
        ArrangeMsg::Choose(id) => a.chosen = Some(id),
        ArrangeMsg::View(view) => a.view = view,
        ArrangeMsg::ZoomStep(closer) => {
            let factor = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
            a.view = a.view.zoomed(factor, a.view.centre);
        }
        ArrangeMsg::WholeView => a.view = View::whole(a.canvas()),
        ArrangeMsg::Preview => {
            a.preview = !a.preview;
            a.clock_ms = 0;
        }
        ArrangeMsg::Tick => a.clock_ms = a.clock_ms.wrapping_add(PREVIEW_TICK_MS),
        ArrangeMsg::Role(role) => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                if let Some(part) = a.parts.iter_mut().find(|p| p.id == id) {
                    role.apply(part);
                }
            }
        }
        ArrangeMsg::Sway(on) => {
            let side = a.archive.as_ref().map_or(1080, |x| {
                x.manifest.canvas.width.max(x.manifest.canvas.height)
            });
            if let Some(id) = a.chosen.clone() {
                a.remember();
                if let Some(part) = a.parts.iter_mut().find(|p| p.id == id) {
                    part.wobble = on.then(|| builder::sway(side));
                }
            }
        }
        ArrangeMsg::Press(p) => a.press(p),
        ArrangeMsg::Drag(p) => a.drag(p),
        ArrangeMsg::Release => a.gesture = None,
        ArrangeMsg::Angle(deg) => a.slide(|part| part.rotation_deg = arrange::normal_angle(deg)),
        ArrangeMsg::Scale(scale) => a.slide(|part| {
            part.scale = scale.clamp(arrange::MIN_SCALE, arrange::MAX_SCALE);
        }),
        ArrangeMsg::SlideEnd => a.sliding = false,
        ArrangeMsg::Restack(up) => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                arrange::restack(&mut a.parts, &id, up);
            }
        }
        ArrangeMsg::Straighten => {
            if let Some(id) = a.chosen.clone() {
                a.remember();
                if let Some(part) = a.parts.iter_mut().find(|p| p.id == id) {
                    part.rotation_deg = 0.0;
                    part.scale = 1.0;
                }
            }
        }
        ArrangeMsg::Undo => {
            if let Some(before) = a.undo.pop() {
                a.redo.push(std::mem::replace(&mut a.parts, before));
            }
        }
        ArrangeMsg::Redo => {
            if let Some(after) = a.redo.pop() {
                a.undo.push(std::mem::replace(&mut a.parts, after));
            }
        }
        ArrangeMsg::Toggle(_) | ArrangeMsg::Loaded(_) | ArrangeMsg::Save => {}
    }
}

#[cfg(test)]
mod tests;
