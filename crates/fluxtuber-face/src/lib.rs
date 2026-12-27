//! FluxTuber's own face tracking, for streamers who do not run OpenSeeFace beside it.
//!
//! It uses OpenSeeFace's face and landmark models (BSD 2-clause, by Emiliana) as they are: the
//! streamer puts the model files in a folder, FluxTuber checks each against its SHA-256 sum and
//! runs them in Rust with tract. A picture goes in, and out comes how open the eyes and the mouth
//! are and how the head is turned ([`Look`]).
//!
//! Like OpenSeeFace, it looks for a face in the whole picture only when it has none, then
//! follows that face from one picture to the next by its points, which is quicker.

pub mod decode;
pub mod features;
pub mod frame;
pub mod gaze;
pub mod model;

pub use features::Look;
pub use frame::{Frame, Rect};
pub use model::{Known, ModelError};

use std::path::Path;

use tract_onnx::prelude::*;

/// A face counts as found at this sureness of the face model; OpenSeeFace's own default.
const FIND_SURE: f32 = 0.6;

/// The landmarks count at this average sureness; OpenSeeFace's own default too.
const POINTS_SURE: f32 = 0.6;

/// How much the square cut out around a face is wider and taller than the face itself, on each
/// side; as OpenSeeFace cuts it.
const CUT_SIDEWAYS: f32 = 0.1;
const CUT_UPWARDS: f32 = 0.125;

/// Follows one face from picture to picture.
pub struct Tracker {
    find: model::Runnable,
    points: model::Runnable,
    /// The gaze model, when its file is there.
    gaze: Option<model::Runnable>,
    /// Where the face was in the last picture, by its points.
    last: Option<Rect>,
    reader: features::Reader,
}

impl std::fmt::Debug for Tracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tracker")
            .field("last", &self.last)
            .finish_non_exhaustive()
    }
}

/// What a picture showed.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub look: Look,
    /// The 66 points, in the picture's pixels.
    pub points: [decode::Point; decode::POINTS],
    /// How sure the landmark model was, 0 to 1.
    pub sure: f32,
}

impl Tracker {
    /// Opens the models in `dir`. `exact` takes the slower and more exact landmark model.
    pub fn open(dir: &Path, exact: bool) -> Result<Self, ModelError> {
        let landmarks = if exact {
            model::LANDMARKS_EXACT
        } else {
            model::LANDMARKS_FAST
        };
        let mut tracker = Self::with(
            model::load(dir, model::DETECTION)?,
            model::load(dir, landmarks)?,
        );
        // The eyes' look is a bonus: without its file the rest still works.
        if model::is_ready(dir, model::GAZE) {
            tracker.gaze = Some(model::load(dir, model::GAZE)?);
        }
        Ok(tracker)
    }

    /// A tracker from models already built.
    pub fn with(find: model::Runnable, points: model::Runnable) -> Self {
        Self {
            find,
            points,
            gaze: None,
            last: None,
            reader: features::Reader::default(),
        }
    }

    /// Looks for faces in the whole picture, surest first.
    pub fn find(&self, frame: &Frame) -> TractResult<Vec<decode::Found>> {
        let out = self
            .find
            .run(tvec!(frame.square(frame.whole(), 224).into()))?;
        if out.len() < 2 {
            return Err(TractError::msg(format!(
                "the face model gave {} outputs, not 2",
                out.len()
            )));
        }
        let heat = out[0].to_plain_array_view::<f32>()?.into_dimensionality()?;
        let pooled = out[1].to_plain_array_view::<f32>()?.into_dimensionality()?;
        Ok(decode::faces(
            heat,
            pooled,
            FIND_SURE,
            4,
            frame.width as f32,
            frame.height as f32,
        ))
    }

    /// The points of the face inside `face`, and how sure the model is of them.
    pub fn points_in(
        &self,
        frame: &Frame,
        face: Rect,
    ) -> TractResult<Option<([decode::Point; decode::POINTS], f32)>> {
        let cut = face.grown(
            CUT_SIDEWAYS,
            CUT_UPWARDS,
            frame.width as f32,
            frame.height as f32,
        );
        if cut.w < 4.0 || cut.h < 4.0 {
            return Ok(None);
        }
        let out = self.points.run(tvec!(frame.square(cut, 224).into()))?;
        let Some(first) = out.first() else {
            return Err(TractError::msg("the landmark model gave nothing"));
        };
        let view = first.to_plain_array_view::<f32>()?.into_dimensionality()?;
        Ok(decode::points(view, cut))
    }

    /// Follows the face into this picture; `None` while no face is seen.
    pub fn track(&mut self, frame: &Frame) -> TractResult<Option<Seen>> {
        let face = match self.last {
            Some(rect) => rect,
            None => match self.find(frame)?.first() {
                Some(found) => found.rect,
                None => return Ok(None),
            },
        };
        let Some((points, sure)) = self.points_in(frame, face)? else {
            self.last = None;
            return Ok(None);
        };
        if sure.is_nan() || sure < POINTS_SURE {
            // Lost: look in the whole picture again next time.
            self.last = None;
            return Ok(None);
        }
        let (mut x1, mut y1, mut x2, mut y2) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &points {
            (x1, y1, x2, y2) = (x1.min(p.x), y1.min(p.y), x2.max(p.x), y2.max(p.y));
        }
        self.last = Some(Rect {
            x: x1,
            y: y1,
            w: x2 - x1,
            h: y2 - y1,
        });
        let mut look = self.reader.read(&points);
        look.gaze = self.gaze_of(frame, &points)?;
        Ok(Some(Seen { look, points, sure }))
    }

    /// Where the eyes of a face with these points look; `None` without the gaze model.
    pub fn gaze_of(
        &self,
        frame: &Frame,
        points: &[decode::Point; decode::POINTS],
    ) -> TractResult<Option<(f32, f32)>> {
        let Some(model) = &self.gaze else {
            return Ok(None);
        };
        let mut pupils = [(0.0, 0.0); 2];
        // The face's right eye is on the picture's left and is not mirrored.
        for (pupil, (a, b, mirrored)) in pupils.iter_mut().zip([(36, 39, false), (42, 45, true)]) {
            let Some(cut) = gaze::EyeCut::new(points[a], points[b], mirrored) else {
                return Ok(None);
            };
            let out = model.run(tvec!(cut.square(frame).into()))?;
            let Some(first) = out.first() else {
                return Err(TractError::msg("the gaze model gave nothing"));
            };
            let view = first.to_plain_array_view::<f32>()?.into_dimensionality()?;
            let Some((at, _sure)) = gaze::pupil(view, &cut) else {
                return Ok(None);
            };
            *pupil = at;
        }
        Ok(Some(gaze::look(pupils)))
    }

    /// `true` when the gaze model is in use.
    pub fn sees_gaze(&self) -> bool {
        self.gaze.is_some()
    }

    /// Forgets the face, as when the camera changes.
    pub fn reset(&mut self) {
        self.last = None;
        self.reader.reset();
    }
}
