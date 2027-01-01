//! The room's collabs: single-use collab invites, and the other FluxTubers linked with this
//! one (docs/instance-voice/DESIGN.md §7.2). A link is pinned to the other side's key; it
//! carries nothing until this side's host approved it.

use serde::{Deserialize, Serialize};

use crate::room::{Room, same, token_hash};

/// Most collab invites open at once.
pub const MAX_COLLAB_INVITES: usize = 10;
/// A collab invite works for a day.
pub const COLLAB_INVITE_SECS: u64 = 24 * 60 * 60;
/// Most other rooms linked or asking.
pub const MAX_LINKS: usize = 10;
/// Longest room name kept.
pub const MAX_NAME: usize = 60;

/// A link another host can use once to ask for a collab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollabInvite {
    pub id: String,
    /// SHA-256 of the token, hex.
    pub hash: String,
    pub created_at: u64,
    pub expires_at: u64,
}

/// Another FluxTuber this one is linked with, or that asks to be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Linked {
    /// Its key, `ed25519:…`: who it is.
    pub key: String,
    /// What its host calls the room.
    pub name: String,
    /// Where this side dials it, like `https://b.example`; empty when it dials this side.
    #[serde(default)]
    pub address: String,
    /// This side's host said yes.
    pub approved: bool,
    pub since: u64,
    /// Effects that viewers of that room set off on people of either room play here too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub effects: bool,
    /// People of that room this host keeps off this stream, by their full id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// People of that room this host shows with one of this server's own avatars instead of
    /// theirs: full id to library id.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub own_avatars: std::collections::BTreeMap<String, String>,
    /// Where this side dials it by its direct-connection key, for a link by key; `address` is
    /// then `iroh:` and that key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p2p: Option<crate::key_link::P2pAddr>,
}

/// Most people one link may keep off the stream, or show with an own avatar; more than a room
/// shares.
pub const MAX_HIDDEN: usize = 100;
/// Longest library id an own avatar may have.
pub const MAX_AVATAR_ID: usize = 80;

impl Linked {
    /// This side keeps the socket up.
    pub fn we_dial(&self) -> bool {
        !self.address.is_empty()
    }
}

/// A room name as it is kept and shown.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    name.trim().to_owned()
}

impl Room {
    /// Makes a collab invite for `token`; the oldest goes when too many are open.
    pub fn add_collab_invite(&mut self, id: &str, token: &str, now: u64) -> &CollabInvite {
        self.collab_invites.retain(|i| now < i.expires_at);
        if self.collab_invites.len() >= MAX_COLLAB_INVITES {
            self.collab_invites.remove(0);
        }
        self.collab_invites.push(CollabInvite {
            id: id.to_owned(),
            hash: token_hash(token),
            created_at: now,
            expires_at: now + COLLAB_INVITE_SECS,
        });
        self.collab_invites.last().expect("just pushed")
    }

    /// Uses up the collab invite for `token`; false when there is none that works.
    pub fn take_collab_invite(&mut self, token: &str, now: u64) -> bool {
        let hash = token_hash(token);
        let found = self
            .collab_invites
            .iter()
            .position(|i| now < i.expires_at && same(&i.hash, &hash));
        found.map(|at| self.collab_invites.remove(at)).is_some()
    }

    pub fn revoke_collab_invite(&mut self, id: &str) -> bool {
        let before = self.collab_invites.len();
        self.collab_invites.retain(|i| i.id != id);
        before != self.collab_invites.len()
    }

    pub fn linked(&self, key: &str) -> Option<&Linked> {
        self.links.iter().find(|l| l.key == key)
    }

    /// Keeps a link to the room with `key`, or updates its name and address; false when there
    /// are too many already.
    pub fn add_link(&mut self, link: Linked) -> bool {
        if let Some(old) = self.links.iter_mut().find(|l| l.key == link.key) {
            old.name = link.name;
            if !link.address.is_empty() {
                old.address = link.address;
            }
            old.approved |= link.approved;
            return true;
        }
        if self.links.len() >= MAX_LINKS {
            return false;
        }
        self.links.push(link);
        true
    }

    /// This side's host lets effects from that room's viewers play here, or stops it.
    pub fn link_effects(&mut self, key: &str, on: bool) -> bool {
        match self.links.iter_mut().find(|l| l.key == key) {
            Some(l) => {
                l.effects = on;
                true
            }
            None => false,
        }
    }

    /// This side's host keeps one of that room's people off this stream (`hidden`), or shows
    /// them again. `false` for no such link or too many hidden.
    pub fn link_hide(&mut self, key: &str, person: &str, hidden: bool) -> bool {
        let Some(l) = self.links.iter_mut().find(|l| l.key == key) else {
            return false;
        };
        l.hidden.retain(|p| p != person);
        if hidden {
            if l.hidden.len() >= MAX_HIDDEN || person.is_empty() || person.len() > 300 {
                return false;
            }
            l.hidden.push(person.to_owned());
        }
        true
    }

    /// This side's host shows one of that room's people with one of this server's own avatars
    /// (`Some`), or with theirs again (`None`). Whether the avatar exists is the server's to
    /// check. `false` for no such link, a bad name or too many.
    pub fn link_own_avatar(&mut self, key: &str, person: &str, avatar: Option<&str>) -> bool {
        let Some(l) = self.links.iter_mut().find(|l| l.key == key) else {
            return false;
        };
        let Some(avatar) = avatar else {
            l.own_avatars.remove(person);
            return true;
        };
        let fits = !person.is_empty()
            && person.len() <= 300
            && (1..=MAX_AVATAR_ID).contains(&avatar.len())
            && avatar
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !fits || (l.own_avatars.len() >= MAX_HIDDEN && !l.own_avatars.contains_key(person)) {
            return false;
        }
        l.own_avatars.insert(person.to_owned(), avatar.to_owned());
        true
    }

    /// This side's host says yes to a link.
    pub fn approve_link(&mut self, key: &str) -> bool {
        match self.links.iter_mut().find(|l| l.key == key) {
            Some(l) => {
                l.approved = true;
                true
            }
            None => false,
        }
    }

    /// Ends a link, or says no to one that asks.
    pub fn break_link(&mut self, key: &str) -> bool {
        let before = self.links.len();
        self.links.retain(|l| l.key != key);
        before != self.links.len()
    }
}

impl Room {
    /// Whether the host's own person `id` is shown in linked rooms; true when it changed.
    pub fn share(&mut self, id: &str, on: bool) -> bool {
        let had = self.shared.iter().any(|s| s == id);
        match (had, on) {
            (false, true) => self.shared.push(id.to_owned()),
            (true, false) => self.shared.retain(|s| s != id),
            _ => return false,
        }
        true
    }

    /// A member says whether they may be shown in linked rooms; false for someone who is not a
    /// member.
    pub fn share_member(&mut self, person: &str, on: bool) -> bool {
        match self.members.iter_mut().find(|m| m.profile.person == person) {
            Some(m) => {
                m.share_linked = on;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linked_person_can_wear_an_own_avatar() {
        let mut room = Room::default();
        assert!(room.add_link(Linked {
            key: "ed25519:b".into(),
            name: "Б".into(),
            address: String::new(),
            approved: true,
            since: 1,
            effects: false,
            hidden: Vec::new(),
            own_avatars: Default::default(),
            p2p: None,
        }));
        assert!(
            !room.link_own_avatar("ed25519:x", "42", Some("cat")),
            "no such link"
        );
        assert!(room.link_own_avatar("ed25519:b", "42", Some("cat")));
        assert!(
            !room.link_own_avatar("ed25519:b", "42", Some("../cat")),
            "not a library id"
        );
        assert!(!room.link_own_avatar("ed25519:b", "", Some("cat")));
        assert_eq!(
            room.links[0].own_avatars.get("42").map(String::as_str),
            Some("cat")
        );
        assert!(room.link_own_avatar("ed25519:b", "42", None));
        assert!(room.links[0].own_avatars.is_empty());
        for n in 0..MAX_HIDDEN {
            assert!(room.link_own_avatar("ed25519:b", &n.to_string(), Some("cat")));
        }
        assert!(
            !room.link_own_avatar("ed25519:b", "one-more", Some("cat")),
            "too many"
        );
        assert!(
            room.link_own_avatar("ed25519:b", "0", Some("dog")),
            "changing one still works"
        );
    }

    #[test]
    fn a_collab_invite_works_once_and_for_a_day() {
        let mut room = Room::default();
        room.add_collab_invite("c1", "tok-one", 100);
        assert!(!room.take_collab_invite("tok-two", 100));
        assert!(room.take_collab_invite("tok-one", 100));
        assert!(!room.take_collab_invite("tok-one", 100), "used once");
        room.add_collab_invite("c2", "tok-late", 100);
        assert!(!room.take_collab_invite("tok-late", 100 + COLLAB_INVITE_SECS));
        for i in 0..MAX_COLLAB_INVITES + 2 {
            room.add_collab_invite(&format!("x{i}"), &format!("t{i}"), 200);
        }
        assert_eq!(room.collab_invites.len(), MAX_COLLAB_INVITES);
        assert!(room.revoke_collab_invite("x11"));
        assert!(!room.take_collab_invite("t11", 200));
    }

    #[test]
    fn links_are_kept_by_key_and_approved_by_this_side() {
        let mut room = Room::default();
        let asking = Linked {
            key: "ed25519:b".into(),
            name: "Б".into(),
            address: String::new(),
            approved: false,
            since: 1,
            effects: false,
            hidden: Vec::new(),
            own_avatars: Default::default(),
            p2p: None,
        };
        assert!(room.add_link(asking.clone()));
        assert!(!room.linked("ed25519:b").expect("kept").approved);
        assert!(room.add_link(Linked {
            name: "Б нова".into(),
            ..asking.clone()
        }));
        assert_eq!(room.links.len(), 1);
        assert_eq!(room.links[0].name, "Б нова");
        assert!(!room.links[0].approved, "asking again does not approve");
        assert!(room.approve_link("ed25519:b"));
        assert!(room.links[0].approved);
        assert!(room.break_link("ed25519:b"));
        assert!(room.linked("ed25519:b").is_none());
        assert_eq!(clean_name("  Кімната\u{7} Б "), "Кімната Б");
    }
}
