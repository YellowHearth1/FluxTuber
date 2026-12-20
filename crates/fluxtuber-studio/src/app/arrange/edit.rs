//! Changes to the open «Розставити частини» that stay inside the editor: tools, the view,
//! the live preview, roles and the undo history.

use fluxtuber_format::builder;

use std::time::Instant;

use super::{Arrange, ArrangeMsg, MAX_PART_NAME, View, ZOOM_STEP};
use crate::arrange;

/// Changes that stay inside the open editor.
pub(super) fn edit(a: &mut Arrange, message: ArrangeMsg) {
    match message {
        ArrangeMsg::Tool(tool) => a.tool = tool,
        ArrangeMsg::Look(flag) => flag.flip(&mut a.look),
        ArrangeMsg::GrabLayer(id) => {
            a.chosen = Some(id.clone());
            a.sliding = false;
            a.over = Some(id.clone());
            a.dragging = Some(id);
        }
        ArrangeMsg::OverLayer(id) => a.over = Some(id),
        ArrangeMsg::DropLayer(place) => {
            if let Some(id) = a.dragging.take()
                && id != place
            {
                a.remember();
                arrange::move_to_place(&mut a.parts, &id, &place);
            }
            a.over = None;
        }
        ArrangeMsg::Rename(name) => {
            let name: String = name.chars().take(MAX_PART_NAME).collect();
            a.slide(|part| part.name = name);
        }
        ArrangeMsg::Nudge(dx, dy) => {
            if let Some(id) = a.chosen.clone()
                && let Some((world, _)) = arrange::frames(&a.parts, &id)
            {
                a.remember();
                arrange::move_to(&mut a.parts, &id, world.x + dx, world.y + dy);
            }
        }
        ArrangeMsg::View(view) => a.view = view,
        ArrangeMsg::ZoomStep(closer) => {
            let factor = if closer { ZOOM_STEP } else { 1.0 / ZOOM_STEP };
            a.view = a.view.zoomed(factor, a.view.centre);
        }
        ArrangeMsg::WholeView => a.view = View::whole(a.canvas()),
        ArrangeMsg::Preview => {
            a.preview = !a.preview;
            a.clock_ms = 0;
            a.started = Instant::now();
        }
        ArrangeMsg::Tick(now) => {
            let ms = now.saturating_duration_since(a.started).as_millis();
            a.clock_ms = u32::try_from(ms).unwrap_or(u32::MAX);
        }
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
