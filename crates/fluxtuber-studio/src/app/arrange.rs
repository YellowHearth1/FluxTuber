//! «Розставити частини» on the Avatars page (docs/editor/ASSEMBLY-EDITOR.md, stage A1): the
//! avatar's parts on a canvas, where the streamer picks a part and moves, turns or sizes it
//! with the mouse, moves the point it turns about and changes which part lies on top. Saving
//! writes the changed avatar file back under the same id.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use fluxtuber_format::{AvatarArchive, AvatarBody, Effects, Part, Point};
use iced::Task;

use super::picture::Picture;
use super::{App, Message};
use crate::arrange;
use crate::avatar_pose::{self, Look, Placed};
use crate::i18n::t;
use fluxtuber_format::expression::{self, Shown};
use fluxtuber_format::{Expression, Toggle};

/// Undo steps kept.
const UNDO_STEPS: usize = 100;
/// Closest a size drag may start to the pivot, in canvas pixels; nearer, sizes jump.
const SIZE_GRIP: f32 = 4.0;
/// How far in and out the canvas zooms, as a multiple of the whole picture.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 8.0;
/// One step of the zoom buttons.
pub const ZOOM_STEP: f32 = 1.25;
/// Highest jump the editor offers, in canvas pixels; the file allows up to 1000.
pub const MAX_JUMP_PX: f32 = 400.0;
/// Strongest shake while screaming the editor offers, in canvas pixels; the file allows 200.
pub const MAX_SHAKE_PX: f32 = 40.0;
/// Shortest and longest jump the editor offers, in milliseconds.
pub const JUMP_MS: std::ops::RangeInclusive<u32> = 100..=1500;
/// Longest part name kept, as in the simple editor.
pub const MAX_PART_NAME: usize = 64;
/// How often the live preview looks at the clock while the avatar jumps, in milliseconds: a
/// smooth jump needs about 25 frames a second.
const PREVIEW_JUMP_TICK_MS: u64 = 40;
/// How often it looks otherwise: speech changes every 150 ms and a blink lasts about as long,
/// so a slower clock shows the same and redraws the window far less often.
const PREVIEW_CALM_TICK_MS: u64 = 150;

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
    Screaming,
}

impl LookFlag {
    pub const ALL: [LookFlag; 5] = [
        LookFlag::Talking,
        LookFlag::Screaming,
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
            LookFlag::Screaming => look.screaming,
        }
    }

    fn flip(self, look: &mut Look) {
        let slot = match self {
            LookFlag::Talking => &mut look.talking,
            LookFlag::EyesClosed => &mut look.eyes_closed,
            LookFlag::MicOff => &mut look.mic_off,
            LookFlag::SoundOff => &mut look.sound_off,
            LookFlag::Screaming => &mut look.screaming,
        };
        *slot = !*slot;
        // Screaming is loud talking: turning it on turns talking on, and quiet ends it.
        if self == LookFlag::Screaming && look.screaming {
            look.talking = true;
        }
        if self == LookFlag::Talking && !look.talking {
            look.screaming = false;
        }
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
    /// What the whole avatar does, such as jumping and screaming, and as saved.
    pub fx: Effects,
    saved_fx: Effects,
    pub pictures: HashMap<String, Picture>,
    pub look: Look,
    /// The expression shown on the board (`None`: as drawn) and the toggles that are on
    /// (`None`: as the file starts them). Only for looking; nothing of it is saved.
    pub mood: Option<String>,
    pub toggles: Option<BTreeSet<String>>,
    pub view: View,
    /// The live preview runs: the avatar talks and blinks on its own.
    pub preview: bool,
    /// Milliseconds since the preview started.
    clock_ms: u32,
    started: Instant,
    pub tool: Tool,
    pub chosen: Option<String>,
    /// A layer held in the list, and the layer the mouse is over now.
    pub dragging: Option<String>,
    pub over: Option<String>,
    gesture: Option<Gesture>,
    /// A slider is being dragged: its first change was kept for undo.
    sliding: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    pub saving: bool,
}

/// Everything one undo step brings back.
#[derive(Debug, Clone)]
struct Snapshot {
    parts: Vec<Part>,
    fx: Effects,
}

impl Arrange {
    fn new(avatar: String) -> Self {
        Self {
            avatar,
            archive: None,
            parts: Vec::new(),
            saved: Vec::new(),
            fx: Effects::default(),
            saved_fx: Effects::default(),
            pictures: HashMap::new(),
            look: Look::REST,
            mood: None,
            toggles: None,
            view: View::whole((1.0, 1.0)),
            preview: false,
            clock_ms: 0,
            started: Instant::now(),
            tool: Tool::Move,
            chosen: None,
            dragging: None,
            over: None,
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
        self.parts != self.saved || self.fx != self.saved_fx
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
            screaming: arrange::screaming_at(self.clock_ms, self.fx.scream),
            ..self.look
        }
    }

    /// How often the live preview needs the clock now: often only while the avatar jumps.
    pub fn preview_tick(&self) -> Duration {
        // Swaying, turning and breathing parts, a jump and hopping parts move every frame.
        let hopping = self.preview
            && arrange::talking_at(self.clock_ms)
            && self.parts.iter().any(|p| p.hop.is_some());
        let always = self
            .parts
            .iter()
            .any(|p| p.wobble.is_some() || p.spin.is_some() || p.breathe.is_some());
        let shaking = self.shake_now() != (0.0, 0.0);
        let moving = self.lift_now() > 0.0 || hopping || always || shaking;
        Duration::from_millis(if moving {
            PREVIEW_JUMP_TICK_MS
        } else {
            PREVIEW_CALM_TICK_MS
        })
    }

    /// How far the avatar is shaken in the live preview now, in canvas pixels: only while it
    /// screams.
    pub fn shake_now(&self) -> (f32, f32) {
        match self.fx.scream {
            Some(s) if self.look_now().for_parts(&self.parts).screaming => {
                arrange::shake_at(self.clock_ms as f32, s.shake_px)
            }
            _ => (0.0, 0.0),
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

    fn effects(&self) -> &Effects {
        &self.fx
    }

    /// The pictures shown now, bottom first; swaying parts sway while the live preview runs.
    pub fn pose(&self) -> Vec<Placed> {
        let clock = self.preview.then(|| avatar_pose::Clock {
            seconds: self.clock_ms as f32 / 1000.0,
            since_talk_ms: arrange::talk_started(self.clock_ms)
                .map(|start| (self.clock_ms - start) as f32),
        });
        avatar_pose::pose_shown(&self.parts, self.look_now(), clock, &self.shown())
    }

    /// The avatar file's expressions and toggles, empty while it loads.
    pub fn moods(&self) -> (&[Expression], &[Toggle]) {
        self.archive.as_ref().map_or((&[], &[]), |a| {
            (
                a.manifest.expressions.as_slice(),
                a.manifest.toggles.as_slice(),
            )
        })
    }

    /// The toggles that are on in the preview.
    pub fn toggles_on(&self) -> BTreeSet<String> {
        let (_, toggles) = self.moods();
        self.toggles
            .clone()
            .unwrap_or_else(|| expression::toggles_at_start(toggles))
    }

    /// What the chosen expression and toggles hide and swap on the board.
    fn shown(&self) -> Shown {
        let (expressions, toggles) = self.moods();
        expression::shown(
            expressions,
            toggles,
            self.mood.as_deref(),
            &self.toggles_on(),
        )
    }

    /// The longest side of the canvas, which sway sizes follow.
    pub fn canvas_side(&self) -> u32 {
        self.archive.as_ref().map_or(1080, |x| {
            x.manifest.canvas.width.max(x.manifest.canvas.height)
        })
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
                .solid_at_mirrored(
                    lx + placed.pivot_x,
                    ly + placed.pivot_y,
                    placed.flip_x,
                    placed.flip_y,
                )
                .then_some(placed.id)
        })
    }

    /// Keeps the parts and the jump before a change, for undo.
    fn remember(&mut self) {
        let now = self.snapshot();
        self.undo.push(now);
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            parts: self.parts.clone(),
            fx: self.fx.clone(),
        }
    }

    /// Goes back to a kept state and returns the state it leaves.
    fn restore(&mut self, kept: Snapshot) -> Snapshot {
        let left = self.snapshot();
        self.parts = kept.parts;
        self.fx = kept.fx;
        left
    }

    /// A slider changed what the whole avatar does; the first change of a slide is one undo
    /// step.
    fn slide_fx(&mut self, change: impl FnOnce(&mut Effects)) {
        if !self.sliding {
            self.remember();
            self.sliding = true;
        }
        change(&mut self.fx);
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
    /// One undo step that changes the chosen part, such as a switch turned on or off.
    fn toggle(&mut self, change: impl FnOnce(&mut Part)) {
        let Some(id) = self.chosen.clone() else {
            return;
        };
        self.remember();
        if let Some(part) = self.parts.iter_mut().find(|p| p.id == id) {
            change(part);
        }
    }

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
                    a.fx = archive.manifest.effects.clone();
                    a.saved_fx = a.fx.clone();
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
        archive.manifest.effects = a.fx.clone();
        a.saving = true;
        self.error = None;
        Task::perform(save(self.client.clone(), a.avatar.clone(), archive), |r| {
            Message::Arrange(ArrangeMsg::Loaded(r))
        })
    }
}

mod edit;
mod files;
mod messages;

use edit::edit;
pub use files::Loaded;
use files::{load, rig_parts, save};
pub use messages::ArrangeMsg;

#[cfg(test)]
mod tests;
