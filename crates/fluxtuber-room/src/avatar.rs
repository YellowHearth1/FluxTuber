//! A guest's own avatar and the host's check of it (docs/instance-voice/DESIGN.md §5.5). The
//! room keeps only which file it is and what the host decided; the server keeps the file.

use serde::{Deserialize, Serialize};

use crate::room::Room;

/// Where a guest's avatar stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    /// Waits for the host; the guest shows their Fluxer picture until then.
    Pending,
    /// On stream.
    Shown,
    /// The host did not take it; the last shown one, if any, is gone too.
    Refused,
}

/// The avatar a member sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestAvatar {
    /// SHA-256 of the file as stored, as hex.
    pub sha256: String,
    /// The name inside the file, for the host's list.
    pub name: String,
    pub review: Review,
    /// When it was sent.
    pub at: u64,
}

/// Longest avatar name kept, in characters.
const MAX_NAME: usize = 64;

impl Room {
    /// A member sent an avatar. It waits for the host when the room says so, else it shows at
    /// once. `None` when the person is not a member.
    pub fn send_avatar(
        &mut self,
        person: &str,
        sha256: &str,
        name: &str,
        now: u64,
    ) -> Option<Review> {
        let review = if self.settings.review_avatars {
            Review::Pending
        } else {
            Review::Shown
        };
        let member = self
            .members
            .iter_mut()
            .find(|m| m.profile.person == person)?;
        member.avatar = Some(GuestAvatar {
            sha256: sha256.to_owned(),
            name: name.trim().chars().take(MAX_NAME).collect(),
            review,
            at: now,
        });
        Some(review)
    }

    /// The host decided about a waiting avatar. False when there was none waiting.
    pub fn decide_avatar(&mut self, person: &str, shown: bool) -> bool {
        let Some(avatar) = self
            .members
            .iter_mut()
            .find(|m| m.profile.person == person)
            .and_then(|m| m.avatar.as_mut())
            .filter(|a| a.review == Review::Pending)
        else {
            return false;
        };
        avatar.review = if shown {
            Review::Shown
        } else {
            Review::Refused
        };
        true
    }

    /// The member's avatar, if they sent one.
    pub fn avatar(&self, person: &str) -> Option<&GuestAvatar> {
        self.member(person).and_then(|m| m.avatar.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewInvite, Profile};

    fn room_with_member(review: bool) -> Room {
        let mut room = Room::default();
        room.settings.review_avatars = review;
        room.add_invite(
            "t",
            NewInvite {
                id: "i".into(),
                auto_approve: true,
                ..NewInvite::default()
            },
            0,
        )
        .expect("invite");
        room.sign_in(
            "t",
            Profile {
                person: "1@h".into(),
                username: "a".into(),
                global_name: None,
                avatar: None,
            },
            0,
        )
        .expect("in");
        room
    }

    #[test]
    fn an_avatar_waits_for_the_host_when_the_room_says_so() {
        let mut room = room_with_member(true);
        assert_eq!(
            room.send_avatar("1@h", "aa", " Cat ", 5),
            Some(Review::Pending)
        );
        assert_eq!(room.avatar("1@h").map(|a| a.name.as_str()), Some("Cat"));
        assert!(room.decide_avatar("1@h", true));
        assert_eq!(room.avatar("1@h").map(|a| a.review), Some(Review::Shown));
        assert!(!room.decide_avatar("1@h", false), "nothing waits now");
        assert_eq!(
            room.send_avatar("2@h", "bb", "Dog", 5),
            None,
            "not a member"
        );
    }

    #[test]
    fn without_review_an_avatar_shows_at_once() {
        let mut room = room_with_member(false);
        assert_eq!(room.send_avatar("1@h", "aa", "Cat", 5), Some(Review::Shown));
        assert!(!room.decide_avatar("1@h", true));
    }
}
