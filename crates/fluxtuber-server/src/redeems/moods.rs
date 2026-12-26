//! Rules that change an avatar's expression or a toggle (docs/PLAN-PNGTUBER.md §3.5), or put on
//! the person's next avatar: set it, and with `seconds`, put it back afterwards unless something
//! else changed it meanwhile.

use std::sync::Arc;
use std::time::Duration;

use fluxtuber_format::Manifest;
use fluxtuber_redeems::MoodAction;

use crate::http::AppState;
use crate::moods::{self, Mood};

/// The avatar file of the person with this Fluxer ID, if they are on the list.
async fn manifest_of(state: &AppState, id: &str) -> Option<Manifest> {
    let library = state.library.read().await;
    let person = library.roster().iter().find(|p| p.fluxer_user_id == id)?;
    library.avatar(&person.avatar).map(|a| a.manifest.clone())
}

/// What the mood becomes when `action` asks for `on` (for an expression: on means that
/// expression, off means `back_to`). `None` when the avatar has no such name.
fn changed(
    manifest: &Manifest,
    mood: &Mood,
    action: &MoodAction,
    on: bool,
    back_to: Option<&str>,
) -> Option<Mood> {
    if let Some(name) = &action.expression {
        let wanted = if on { Some(name.as_str()) } else { back_to };
        return moods::with_expression(mood, &manifest.expressions, wanted).ok();
    }
    let name = action.toggle.as_deref()?;
    moods::with_toggle(mood, &manifest.toggles, name, Some(on)).ok()
}

/// Whether what `action` set is still so.
fn still_set(manifest: &Manifest, mood: &Mood, action: &MoodAction) -> bool {
    if let Some(name) = &action.expression {
        return mood.expression.as_deref() == Some(name.as_str());
    }
    let Some(name) = action.toggle.as_deref() else {
        return false;
    };
    let on = match &mood.toggles {
        Some(set) => set.contains(name),
        None => manifest.toggles.iter().any(|t| t.name == name && t.on),
    };
    on == action.on
}

/// Applies a rule's expression or toggle to one person. Avatars without that name are left
/// alone, so one rule serves friends whose files differ.
pub async fn apply(state: &Arc<AppState>, target: &str, action: &MoodAction) {
    if action.next_avatar {
        return next_avatar(state, target, action.seconds).await;
    }
    if action.take_off {
        state.hub.take_off_costume(target);
        return;
    }
    let Some(manifest) = manifest_of(state, target).await else {
        // Not on this room's list: someone from a linked room, whose own room decides.
        state.hub.ask_mood(target, action.clone());
        return;
    };
    let before = state.hub.mood(target);
    let Some(after) = changed(&manifest, &before, action, action.on, None) else {
        return;
    };
    if after == before {
        return;
    }
    state.hub.set_mood(target, after);
    if action.seconds == 0 {
        return;
    }
    let (state, target, action) = (state.clone(), target.to_owned(), action.clone());
    let back_to = before.expression.clone();
    let was_on = action.toggle.as_ref().map(|_| !action.on);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(u64::from(action.seconds))).await;
        let Some(manifest) = manifest_of(&state, &target).await else {
            return;
        };
        let now = state.hub.mood(&target);
        // Someone switched it again meanwhile: their choice stays.
        if !still_set(&manifest, &now, &action) {
            return;
        }
        let back = match was_on {
            Some(on) => changed(&manifest, &now, &action, on, None),
            None => changed(&manifest, &now, &action, false, back_to.as_deref()),
        };
        if let Some(back) = back {
            state.hub.set_mood(&target, back);
        }
    });
}

/// Puts on the person's next avatar to switch to; with `seconds`, the one before comes back
/// then, unless the person wears another one by that time.
async fn next_avatar(state: &Arc<AppState>, target: &str, seconds: u32) {
    let mut was = None;
    let worn = crate::moods_http::wear(state, target, |p| {
        was = Some(p.avatar.clone());
        crate::library::next_avatar(p).map(str::to_owned)
    })
    .await;
    let (Ok(Some(worn)), Some(was)) = (worn, was) else {
        return;
    };
    if seconds == 0 {
        return;
    }
    let (state, target) = (state.clone(), target.to_owned());
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(u64::from(seconds))).await;
        // `wear` refuses an avatar that has left the library since.
        let _ =
            crate::moods_http::wear(&state, &target, |p| (p.avatar == worn).then_some(was)).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_format::{Expression, Toggle};

    fn manifest() -> Manifest {
        let mut m: Manifest = serde_json::from_value(serde_json::json!({
            "format": "fluxtuber-avatar", "format_version": 1, "name": "M",
            "canvas": { "width": 10, "height": 10 },
            "avatar": { "kind": "rig", "parts": [ { "id": "a" }, { "id": "b" } ] }
        }))
        .expect("manifest");
        m.expressions = vec![Expression {
            name: "sad".into(),
            hide: vec!["a".into()],
            ..Expression::default()
        }];
        m.toggles = vec![Toggle {
            name: "hat".into(),
            label: None,
            parts: vec!["b".into()],
            on: true,
            group: None,
        }];
        m
    }

    #[test]
    fn rules_set_and_put_back_only_their_own_change() {
        let m = manifest();
        let sad = MoodAction {
            expression: Some("sad".into()),
            ..MoodAction::default()
        };
        let mood = changed(&m, &Mood::default(), &sad, true, None).expect("sad");
        assert!(still_set(&m, &mood, &sad));
        assert!(
            changed(&m, &mood, &sad, false, None)
                .expect("back")
                .is_plain()
        );

        let hat_off = MoodAction {
            toggle: Some("hat".into()),
            on: false,
            ..MoodAction::default()
        };
        assert!(
            !still_set(&m, &Mood::default(), &hat_off),
            "the file starts it on"
        );
        let off = changed(&m, &Mood::default(), &hat_off, false, None).expect("off");
        assert!(still_set(&m, &off, &hat_off));
        let missing = MoodAction {
            toggle: Some("crown".into()),
            ..MoodAction::default()
        };
        assert!(changed(&m, &off, &missing, true, None).is_none());
    }
}
