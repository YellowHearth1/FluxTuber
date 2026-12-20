//! «Куди влучати» on the Avatars page (docs/effects/SPEC.md §8): the avatar drawn at rest on a
//! canvas, where the streamer drags the head, face, body and feet points and draws the hit
//! box. Saving writes them into the avatar file; the overlay aims there from then on.

use std::collections::HashMap;

use fluxtuber_format::{Anchors, Manifest, Point, Rect};
use iced::Task;
use iced::widget::image::Handle;

use super::{App, Message};
use crate::api::ApiError;
use crate::avatar_pose::{self, Placed};
use crate::i18n::t;

/// Longest side a picture is decoded to. The canvas shows the avatar at a few hundred pixels,
/// so bigger copies would only cost memory.
const DECODE_SIDE: u32 = 1024;

/// Undo steps kept.
const UNDO_STEPS: usize = 100;

/// What a click on the canvas places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Head,
    Face,
    Body,
    Feet,
    HitBox,
}

impl Spot {
    pub const ALL: [Spot; 5] = [Spot::Head, Spot::Face, Spot::Body, Spot::Feet, Spot::HitBox];

    /// Where the overlay guesses this point when the file has none, as a fraction of the hit
    /// box from its top (SPEC §4). The hit box itself has no guess.
    pub fn guess(self) -> Option<f32> {
        match self {
            Spot::Head => Some(0.18),
            Spot::Face => Some(0.30),
            Spot::Body => Some(0.60),
            Spot::Feet => Some(0.95),
            Spot::HitBox => None,
        }
    }

    pub fn get(self, anchors: &Anchors) -> Option<Point> {
        match self {
            Spot::Head => anchors.head,
            Spot::Face => anchors.face,
            Spot::Body => anchors.body,
            Spot::Feet => anchors.feet,
            Spot::HitBox => None,
        }
    }

    fn slot(self, anchors: &mut Anchors) -> Option<&mut Option<Point>> {
        match self {
            Spot::Head => Some(&mut anchors.head),
            Spot::Face => Some(&mut anchors.face),
            Spot::Body => Some(&mut anchors.body),
            Spot::Feet => Some(&mut anchors.feet),
            Spot::HitBox => None,
        }
    }
}

/// A decoded picture and the size it has in the avatar file.
#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: Handle,
    pub width: f32,
    pub height: f32,
}

/// The open «Куди влучати».
#[derive(Debug)]
pub struct Points {
    pub avatar: String,
    /// `None` while the file loads.
    pub manifest: Option<Manifest>,
    pub pictures: HashMap<String, Picture>,
    pub pose: Vec<Placed>,
    pub anchors: Anchors,
    saved: Anchors,
    /// What a click places.
    pub spot: Spot,
    undo: Vec<Anchors>,
    redo: Vec<Anchors>,
    pub saving: bool,
}

impl Points {
    fn new(avatar: String) -> Self {
        Self {
            avatar,
            manifest: None,
            pictures: HashMap::new(),
            pose: Vec::new(),
            anchors: Anchors::default(),
            saved: Anchors::default(),
            spot: Spot::Face,
            undo: Vec::new(),
            redo: Vec::new(),
            saving: false,
        }
    }

    pub fn changed(&self) -> bool {
        self.anchors != self.saved
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The canvas size in pixels.
    pub fn canvas(&self) -> (f32, f32) {
        self.manifest.as_ref().map_or((1.0, 1.0), |m| {
            (m.canvas.width as f32, m.canvas.height as f32)
        })
    }

    /// The hit box, or the whole canvas when none is drawn: the box the guesses use.
    pub fn hit_box(&self) -> Rect {
        let (w, h) = self.canvas();
        self.anchors.hit_box.unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        })
    }

    /// Where a point is, or where the overlay would guess it; `true` when it is guessed.
    pub fn point(&self, spot: Spot) -> Option<(Point, bool)> {
        if let Some(p) = spot.get(&self.anchors) {
            return Some((p, false));
        }
        let fy = spot.guess()?;
        let b = self.hit_box();
        Some((
            Point {
                x: b.x + b.w / 2.0,
                y: b.y + b.h * fy,
            },
            true,
        ))
    }

    /// Keeps the points before a change, for undo. A drag is one step: the canvas sends
    /// `Grab` once when it starts.
    fn remember(&mut self) {
        self.undo.push(self.anchors);
        if self.undo.len() > UNDO_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Keeps a point on the canvas.
    fn clamp(&self, p: Point) -> Point {
        let (w, h) = self.canvas();
        Point {
            x: p.x.clamp(0.0, w),
            y: p.y.clamp(0.0, h),
        }
    }

    fn place(&mut self, spot: Spot, p: Point) {
        let p = self.clamp(p);
        if let Some(slot) = spot.slot(&mut self.anchors) {
            *slot = Some(p);
        }
    }

    /// A hit box between two corners, in any order; too small boxes are not kept.
    fn draw_box(&mut self, a: Point, b: Point) {
        let (a, b) = (self.clamp(a), self.clamp(b));
        let r = Rect {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs(),
            h: (a.y - b.y).abs(),
        };
        if r.w >= 2.0 && r.h >= 2.0 {
            self.anchors.hit_box = Some(r);
        }
    }

    fn clear(&mut self, spot: Spot) {
        match spot.slot(&mut self.anchors) {
            Some(slot) => *slot = None,
            None => self.anchors.hit_box = None,
        }
    }
}

/// «Куди влучати» messages.
#[derive(Debug, Clone)]
pub enum PointsMsg {
    /// Open or close it for an avatar.
    Toggle(String),
    Loaded(Result<Box<Loaded>, ApiError>),
    /// What a click places.
    Spot(Spot),
    /// A drag starts: one undo step for the whole drag.
    Grab,
    /// A click places a point where there was none: one undo step, then the point.
    Press(Spot, Point),
    /// A point moves to this place on the canvas, in canvas pixels.
    Place(Spot, Point),
    /// The hit box between two corners.
    Box(Point, Point),
    /// Back to the guess.
    Clear(Spot),
    Undo,
    Redo,
    Save,
    Saved(Result<Anchors, ApiError>),
}

/// The avatar's manifest and the pictures it shows at rest, by path.
pub type Loaded = (Manifest, Vec<(String, Picture)>);

/// Reads the avatar's manifest and decodes the pictures it shows at rest.
async fn load(client: crate::api::Client, id: String) -> Result<Box<Loaded>, ApiError> {
    let manifest = client.clone().avatar_manifest(id.clone()).await?;
    let mut paths: Vec<String> = avatar_pose::rest(&manifest)
        .into_iter()
        .map(|p| p.image)
        .collect();
    paths.sort();
    paths.dedup();
    let mut files = Vec::new();
    for path in paths {
        let bytes = client
            .clone()
            .avatar_image(id.clone(), path.clone())
            .await?;
        files.push((path, bytes));
    }
    let pictures = tokio::task::spawn_blocking(move || {
        files
            .into_iter()
            .filter_map(|(path, bytes)| decode(&bytes).map(|p| (path, p)))
            .collect()
    })
    .await
    .map_err(|e| ApiError {
        code: "decode".into(),
        detail: e.to_string(),
    })?;
    Ok(Box::new((manifest, pictures)))
}

/// The first frame of a picture, shrunk to [`DECODE_SIDE`], with its size in the file.
fn decode(bytes: &[u8]) -> Option<Picture> {
    let picture = image::load_from_memory(bytes).ok()?;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let small = if picture.width() > DECODE_SIDE || picture.height() > DECODE_SIDE {
        picture.thumbnail(DECODE_SIDE, DECODE_SIDE)
    } else {
        picture
    };
    let rgba = small.into_rgba8();
    Some(Picture {
        handle: Handle::from_rgba(rgba.width(), rgba.height(), rgba.into_raw()),
        width,
        height,
    })
}

impl App {
    pub(super) fn update_points(&mut self, message: PointsMsg) -> Task<Message> {
        match message {
            PointsMsg::Toggle(id) => {
                if self.points.as_ref().is_some_and(|p| p.avatar == id) {
                    self.points = None;
                    return Task::none();
                }
                self.chroma = None;
                self.costumes = None;
                self.points = Some(Points::new(id.clone()));
                return Task::perform(load(self.client.clone(), id), |r| {
                    Message::Points(PointsMsg::Loaded(r))
                });
            }
            PointsMsg::Loaded(Ok(loaded)) => {
                let (manifest, pictures) = *loaded;
                if let Some(p) = self.points.as_mut() {
                    p.pose = avatar_pose::rest(&manifest);
                    p.anchors = manifest.anchors.unwrap_or_default();
                    p.saved = p.anchors;
                    p.pictures = pictures.into_iter().collect();
                    p.manifest = Some(manifest);
                }
            }
            PointsMsg::Loaded(Err(e)) => {
                self.points = None;
                self.error = Some(e);
            }
            PointsMsg::Saved(Ok(anchors)) => {
                if let Some(p) = self.points.as_mut() {
                    p.saving = false;
                    p.saved = anchors;
                }
                self.notice = Some(t!("points-saved"));
            }
            PointsMsg::Saved(Err(e)) => {
                if let Some(p) = self.points.as_mut() {
                    p.saving = false;
                }
                self.error = Some(e);
            }
            other => return self.edit_points(other),
        }
        Task::none()
    }

    fn edit_points(&mut self, message: PointsMsg) -> Task<Message> {
        let Some(p) = self.points.as_mut() else {
            return Task::none();
        };
        match message {
            PointsMsg::Spot(spot) => p.spot = spot,
            PointsMsg::Grab => p.remember(),
            PointsMsg::Press(spot, point) => {
                p.remember();
                p.place(spot, point);
            }
            PointsMsg::Place(spot, point) => p.place(spot, point),
            PointsMsg::Box(a, b) => p.draw_box(a, b),
            PointsMsg::Clear(spot) => {
                p.remember();
                p.clear(spot);
            }
            PointsMsg::Undo => {
                if let Some(before) = p.undo.pop() {
                    p.redo.push(std::mem::replace(&mut p.anchors, before));
                }
            }
            PointsMsg::Redo => {
                if let Some(after) = p.redo.pop() {
                    p.undo.push(std::mem::replace(&mut p.anchors, after));
                }
            }
            PointsMsg::Save => {
                p.saving = true;
                let anchors = p.anchors;
                let id = p.avatar.clone();
                let client = self.client.clone();
                self.error = None;
                return Task::perform(
                    async move {
                        client
                            .set_anchors(id, (!anchors.is_empty()).then_some(anchors))
                            .await
                            .map(|()| anchors)
                    },
                    |r| Message::Points(PointsMsg::Saved(r)),
                );
            }
            PointsMsg::Toggle(_) | PointsMsg::Loaded(_) | PointsMsg::Saved(_) => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened() -> Points {
        let m = serde_json::json!({
            "format": "fluxtuber-avatar", "format_version": 1, "name": "Кіт",
            "canvas": { "width": 400, "height": 500 },
            "avatar": { "kind": "frames", "idle": "images/a.png", "talk": "images/b.png" }
        });
        let mut p = Points::new("kit".into());
        p.manifest = Some(Manifest::from_json(&serde_json::to_vec(&m).expect("json")).expect("ok"));
        p
    }

    #[test]
    fn guesses_follow_the_hit_box_until_a_point_is_placed() {
        let mut p = opened();
        let (face, guessed) = p.point(Spot::Face).expect("face");
        assert!(guessed);
        assert_eq!((face.x, face.y), (200.0, 150.0));
        p.draw_box(Point { x: 300.0, y: 400.0 }, Point { x: 100.0, y: 0.0 });
        assert!((p.point(Spot::Face).expect("face").0.y - 120.0).abs() < 1e-3);
        p.remember();
        p.place(Spot::Face, Point { x: 900.0, y: 50.0 });
        assert_eq!(
            p.point(Spot::Face),
            Some((Point { x: 400.0, y: 50.0 }, false)),
            "kept on the canvas"
        );
        assert!(p.changed());
    }

    #[test]
    fn tiny_boxes_are_not_drawn() {
        let mut p = opened();
        p.draw_box(Point { x: 10.0, y: 10.0 }, Point { x: 11.0, y: 40.0 });
        assert!(p.anchors.hit_box.is_none());
    }
}
