//! How close the «Розставити частини» canvas is, and which canvas point is in the middle.

use fluxtuber_format::Point;

/// How far in and out the canvas zooms, as a multiple of the whole picture.
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 8.0;
/// One step of the zoom buttons.
pub const ZOOM_STEP: f32 = 1.25;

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
