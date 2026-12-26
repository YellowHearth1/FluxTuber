//! A person's own avatars to switch between (`wardrobe` on a participant): a reward, a hotkey or
//! the program puts on the next one in turn. The avatar worn now need not be in the list.

use std::collections::BTreeMap;

use super::{LibraryError, Participant};

/// Most avatars one person keeps to switch between.
pub const MAX_WARDROBE: usize = 8;

/// Checks a wardrobe against the avatars in the library: each one known, none twice.
pub(super) fn check<T>(
    wardrobe: &[String],
    avatars: &BTreeMap<String, T>,
) -> Result<(), LibraryError> {
    if wardrobe.len() > MAX_WARDROBE {
        return Err(LibraryError::Invalid(format!(
            "at most {MAX_WARDROBE} avatars to switch between"
        )));
    }
    for (i, id) in wardrobe.iter().enumerate() {
        if !avatars.contains_key(id) {
            return Err(LibraryError::Invalid(format!("unknown avatar {id:?}")));
        }
        if wardrobe[..i].contains(id) {
            return Err(LibraryError::Invalid(format!(
                "avatar {id:?} is listed twice"
            )));
        }
    }
    Ok(())
}

/// The avatar this person puts on next: the one after what they wear now, round the list, with
/// what they wear now first when it is not in the list. `None` when there is nothing else.
pub fn next_avatar(p: &Participant) -> Option<&str> {
    let mut order: Vec<&str> = p.wardrobe.iter().map(String::as_str).collect();
    let at = match order.iter().position(|a| *a == p.avatar) {
        Some(at) => at,
        None => {
            order.insert(0, &p.avatar);
            0
        }
    };
    let next = order[(at + 1) % order.len()];
    (next != p.avatar).then_some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(avatar: &str, wardrobe: &[&str]) -> Participant {
        Participant {
            fluxer_user_id: "1".into(),
            display_name: "A".into(),
            avatar: avatar.into(),
            visible: true,
            wardrobe: wardrobe.iter().map(|s| (*s).to_owned()).collect(),
            voice: crate::hub::VoiceFrom::Auto,
            voice_delay_ms: 0,
        }
    }

    #[test]
    fn the_next_avatar_goes_round_the_list() {
        assert_eq!(next_avatar(&person("a", &[])), None);
        assert_eq!(next_avatar(&person("a", &["a"])), None);
        assert_eq!(next_avatar(&person("a", &["b", "c"])), Some("b"));
        assert_eq!(next_avatar(&person("b", &["b", "c"])), Some("c"));
        assert_eq!(next_avatar(&person("c", &["b", "c"])), Some("b"));
        assert_eq!(next_avatar(&person("c", &["a", "b", "c"])), Some("a"));
    }

    #[test]
    fn a_wardrobe_holds_known_avatars_once() {
        let known: BTreeMap<String, ()> = ["a", "b"].map(|s| (s.to_owned(), ())).into();
        assert!(check(&["a".into(), "b".into()], &known).is_ok());
        assert!(check(&["a".into(), "a".into()], &known).is_err());
        assert!(check(&["z".into()], &known).is_err());
        let many: Vec<String> = (0..=MAX_WARDROBE).map(|_| "a".into()).collect();
        assert!(check(&many, &known).is_err());
    }
}
