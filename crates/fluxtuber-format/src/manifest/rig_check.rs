//! Checks of a rig's parts: ids, numbers, motions, blending and the parent tree.

use std::collections::HashMap;

use super::*;

/// The most parts one part may be clipped to.
pub const MAX_CLIP_TO: usize = 16;

pub(super) fn validate_rig(rig: &Rig) -> Result<()> {
    let bad = |msg: String| Err(FormatError::InvalidValue(msg));
    if rig.parts.is_empty() {
        return bad("the rig has no parts".into());
    }
    if rig.parts.len() > MAX_PARTS {
        return bad(format!("the rig has more than {MAX_PARTS} parts"));
    }
    let mut by_id: HashMap<&str, &Part> = HashMap::new();
    for part in &rig.parts {
        if part.id.is_empty() || part.id.len() > 64 {
            return bad("part id must be 1 to 64 characters".into());
        }
        if by_id.insert(part.id.as_str(), part).is_some() {
            return bad(format!("part id {:?} is used twice", part.id));
        }
        let numbers = [
            part.x,
            part.y,
            part.pivot_x,
            part.pivot_y,
            part.rotation_deg,
            part.scale,
        ];
        if numbers.iter().any(|n| !n.is_finite()) || part.scale <= 0.0 {
            return bad(format!("part {:?} has a broken number", part.id));
        }
        if !(0.0..=1.0).contains(&part.opacity) {
            return bad(format!("part {:?} has opacity outside 0..=1", part.id));
        }
        if let Some(tint) = &part.tint
            && super::parse_tint(tint).is_none()
        {
            return bad(format!("part {:?} has a tint that is not #rrggbb", part.id));
        }
        if part
            .rainbow_ms
            .is_some_and(|ms| !super::RAINBOW_MS.contains(&ms))
        {
            return bad(format!(
                "part {:?} has a rainbow round outside {}..={} ms",
                part.id,
                super::RAINBOW_MS.start(),
                super::RAINBOW_MS.end()
            ));
        }
        if let Some(sheet) = part.sheet
            && !sheet.is_valid()
        {
            return bad(format!("part {:?} has a broken sprite sheet", part.id));
        }
        if let Some(w) = part.wobble
            && [w.x_amp, w.x_freq, w.y_amp, w.y_freq]
                .iter()
                .any(|n| !n.is_finite() || *n < 0.0)
        {
            return bad(format!("part {:?} has a broken wobble", part.id));
        }
        if let Some(h) = part.hop
            && (!h.height_px.is_finite()
                || !(0.0..=MAX_CANVAS_SIDE as f32).contains(&h.height_px)
                || !(0.0..=MAX_SQUASH).contains(&h.squash)
                || !(1..=MAX_HOP_MS).contains(&h.duration_ms))
        {
            return bad(format!("part {:?} has a broken hop", part.id));
        }
        if let Some(s) = part.spin
            && !(s.deg_per_s.is_finite() && s.deg_per_s.abs() <= MAX_SPIN)
        {
            return bad(format!("part {:?} has a broken spin", part.id));
        }
        if part.rock.is_some_and(|r| !r.is_valid()) {
            return bad(format!("part {:?} has a broken rock", part.id));
        }
        if part.twist.is_some_and(|t| !t.is_valid()) {
            return bad(format!("part {:?} has a broken twist", part.id));
        }
        if part.bend.as_ref().is_some_and(|b| !b.is_valid()) {
            return bad(format!("part {:?} has a broken bend", part.id));
        }
        if part
            .hit
            .is_some_and(|h| !h.is_valid(MAX_CANVAS_SIDE as f32))
        {
            return bad(format!("part {:?} has a broken hit", part.id));
        }
        if part
            .look
            .is_some_and(|l| !l.is_valid(MAX_CANVAS_SIDE as f32))
        {
            return bad(format!("part {:?} has a broken look", part.id));
        }
        if part.drag.is_some_and(|d| !d.is_valid()) {
            return bad(format!("part {:?} has a broken drag", part.id));
        }
        if let Some(b) = part.breathe
            && !(b.amount.is_finite()
                && (0.0..=MAX_BREATHE).contains(&b.amount)
                && BREATH_MS.contains(&b.period_ms))
        {
            return bad(format!("part {:?} has a broken breath", part.id));
        }
    }
    // A part is clipped only to other parts that exist, and turned inside out only when it is
    // clipped at all.
    for part in &rig.parts {
        if let Some(mask) = part
            .clip_to
            .iter()
            .find(|m| **m == part.id || !by_id.contains_key(m.as_str()))
        {
            return bad(format!(
                "part {:?} is clipped to unknown part {mask:?}",
                part.id
            ));
        }
        if part.clip_to.len() > MAX_CLIP_TO {
            return bad(format!("part {:?} is clipped to too many parts", part.id));
        }
        if part.clip_invert && !part.clip && part.clip_to.is_empty() {
            return bad(format!(
                "part {:?} turns a clip inside out but has none",
                part.id
            ));
        }
    }
    // A bending part's far end can be tied only to another part that exists.
    for part in &rig.parts {
        if let Some(end) = part.bend.as_ref().and_then(|b| b.end_at.as_deref())
            && (end == part.id || !by_id.contains_key(end))
        {
            return bad(format!(
                "part {:?} is tied to unknown part {end:?}",
                part.id
            ));
        }
    }
    // Every parent must exist and the parent links must not loop. Walking up at most
    // `parts.len()` steps is enough: a longer walk can only mean a cycle.
    for part in &rig.parts {
        let mut current = part;
        for _ in 0..=rig.parts.len() {
            let Some(parent_id) = current.parent.as_deref() else {
                break;
            };
            let Some(parent) = by_id.get(parent_id) else {
                return bad(format!(
                    "part {:?} has unknown parent {parent_id:?}",
                    current.id
                ));
            };
            if parent.id == part.id {
                return bad(format!("part {:?} is its own ancestor", part.id));
            }
            current = parent;
        }
    }
    Ok(())
}
