//! Moving and turning a part in one expression only (the expression's `moves`): while an
//! expression is shown on the board, «Рухати» and «Повертати» change where the part is in that
//! expression, like an arm raised when angry, and leave its usual place alone.

use std::borrow::Cow;

use fluxtuber_format::Part;
use fluxtuber_format::Point;
use fluxtuber_format::expression::{MAX_NUDGE_DEG, MAX_NUDGE_PX, Nudge};

use super::{Arrange, Gesture};
use crate::arrange;

impl Arrange {
    /// Where the expression shown on the board is in the list, if one is shown.
    fn mood_index(&self) -> Option<usize> {
        let name = self.mood.as_deref()?;
        self.expressions.iter().position(|e| e.name == name)
    }

    /// The parts as the shown expression puts them: its moves added to their own places.
    pub(super) fn parts_in_mood(&self) -> Cow<'_, [Part]> {
        let Some(e) = self.mood_index().map(|i| &self.expressions[i]) else {
            return Cow::Borrowed(&self.parts);
        };
        if e.moves.is_empty() {
            return Cow::Borrowed(&self.parts);
        }
        Cow::Owned(
            self.parts
                .iter()
                .map(|p| {
                    let mut p = p.clone();
                    if let Some(n) = e.moves.get(&p.id) {
                        p.x += n.dx;
                        p.y += n.dy;
                        p.rotation_deg += n.turn_deg;
                    }
                    p
                })
                .collect(),
        )
    }

    /// How far the shown expression moves a part, if it does.
    pub fn mood_move(&self, id: &str) -> Option<Nudge> {
        let e = &self.expressions[self.mood_index()?];
        e.moves.get(id).copied()
    }

    /// A move or turn of a part while an expression is shown goes into that expression.
    /// `false` when no expression is shown or the gesture is another, so it changes the part
    /// itself.
    pub(super) fn drag_in_mood(&mut self, gesture: Gesture, id: &str, p: Point) -> bool {
        let Some(index) = self.mood_index() else {
            return false;
        };
        let mut parts = self.parts_in_mood().into_owned();
        let Some((world, _)) = arrange::frames(&parts, id) else {
            return true;
        };
        match gesture {
            Gesture::Move { dx, dy } => arrange::move_to(&mut parts, id, p.x - dx, p.y - dy),
            Gesture::Turn { from, angle } => {
                let now = (p.y - world.y).atan2(p.x - world.x).to_degrees();
                arrange::turn_to(&mut parts, id, angle + now - from);
            }
            Gesture::Size { .. } | Gesture::Pivot => return false,
        }
        let (Some(base), Some(now)) = (
            self.parts.iter().find(|x| x.id == id),
            parts.iter().find(|x| x.id == id),
        ) else {
            return true;
        };
        let round = |v: f32, most: f32| ((v * 100.0).round() / 100.0 + 0.0).clamp(-most, most);
        let turn = (now.rotation_deg - base.rotation_deg + 540.0).rem_euclid(360.0) - 180.0;
        let nudge = Nudge {
            dx: round(now.x - base.x, MAX_NUDGE_PX),
            dy: round(now.y - base.y, MAX_NUDGE_PX),
            turn_deg: round(turn, MAX_NUDGE_DEG),
        };
        self.set_mood_move(index, id, nudge);
        true
    }

    /// Puts the part back where it usually is in the shown expression, as one undo step.
    pub(super) fn clear_mood_move(&mut self) {
        let (Some(index), Some(id)) = (self.mood_index(), self.chosen.clone()) else {
            return;
        };
        if !self.expressions[index].moves.contains_key(&id) {
            return;
        }
        self.remember();
        self.set_mood_move(index, &id, Nudge::default());
    }

    /// Keeps a part's move in an expression; no move takes it out, unless it is all the
    /// expression does, which a file needs at least one thing for.
    fn set_mood_move(&mut self, index: usize, id: &str, nudge: Nudge) {
        let e = &mut self.expressions[index];
        if nudge != Nudge::default() {
            e.moves.insert(id.to_owned(), nudge);
            return;
        }
        let only_this = e.frames.is_none()
            && e.parts.is_empty()
            && e.show.is_empty()
            && e.hide.is_empty()
            && e.moves.len() == 1
            && e.moves.contains_key(id);
        if only_this {
            e.moves.insert(id.to_owned(), nudge);
        } else {
            e.moves.remove(id);
        }
    }
}
