//! Guests' own FluxTuber programs paired with the room (docs/instance-voice/DESIGN.md §5.3):
//! each has a long-lived device token, kept here only as its hash, that lets the program talk
//! for its member without a browser. Ending the member's place in the room ends its devices.

use serde::{Deserialize, Serialize};

use crate::room::{PersonId, Room, Standing, token_hash};

/// Most paired programs one member may have.
pub const MAX_DEVICES_PER_MEMBER: usize = 5;

/// Longest name a program may give itself.
pub const MAX_DEVICE_NAME: usize = 60;

/// A paired program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// Shown to the host, to take it back.
    pub id: String,
    pub person: PersonId,
    /// What the program called itself, like the computer's name.
    pub name: String,
    /// SHA-256 of the token, hex.
    pub hash: String,
    pub created_at: u64,
}

/// A device name as it is kept: trimmed, without control characters, not too long.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_DEVICE_NAME)
        .collect();
    match name.trim() {
        "" => "FluxTuber".to_owned(),
        n => n.to_owned(),
    }
}

impl Room {
    /// Keeps a new device for a member; `token` and `id` come from the caller's random source.
    /// The member's oldest device goes when they have too many. `None` for someone who is not
    /// a member.
    pub fn add_device(
        &mut self,
        id: &str,
        token: &str,
        person: &str,
        name: &str,
        now: u64,
    ) -> Option<&Device> {
        if self.standing(person) != Standing::Member {
            return None;
        }
        let mine = self.devices.iter().filter(|d| d.person == person).count();
        if mine >= MAX_DEVICES_PER_MEMBER
            && let Some(oldest) = self
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| d.person == person)
                .min_by_key(|(_, d)| d.created_at)
                .map(|(i, _)| i)
        {
            self.devices.remove(oldest);
        }
        self.devices.push(Device {
            id: id.to_owned(),
            person: person.to_owned(),
            name: clean_name(name),
            hash: token_hash(token),
            created_at: now,
        });
        self.devices.last()
    }

    /// Whose device token this is, while they are a member.
    pub fn device_person(&self, token: &str) -> Option<PersonId> {
        let hash = token_hash(token);
        let device = self
            .devices
            .iter()
            .find(|d| crate::room::same(&d.hash, &hash))?;
        (self.standing(&device.person) == Standing::Member).then(|| device.person.clone())
    }

    /// The host takes a device back.
    pub fn revoke_device(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != id);
        self.devices.len() != before
    }

    /// A member's devices.
    pub fn devices_of<'a>(&'a self, person: &'a str) -> impl Iterator<Item = &'a Device> + 'a {
        self.devices.iter().filter(move |d| d.person == person)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{NewInvite, Profile};

    fn member(room: &mut Room, person: &str) {
        room.add_invite(
            "tok",
            NewInvite {
                id: "i".into(),
                auto_approve: true,
                ..NewInvite::default()
            },
            0,
        )
        .ok();
        let profile = Profile {
            person: person.into(),
            username: "u".into(),
            global_name: None,
            avatar: None,
        };
        room.sign_in("tok", profile, 1).expect("in");
    }

    #[test]
    fn devices_speak_for_members_only_and_go_with_them() {
        let mut room = Room::default();
        assert!(
            room.add_device("d0", "secret0", "1@x", "PC", 1).is_none(),
            "not a member"
        );
        member(&mut room, "1@x");
        assert_eq!(
            room.add_device("d1", "secret1", "1@x", " Мій ПК\n", 2)
                .map(|d| d.name.clone()),
            Some("Мій ПК".into())
        );
        assert_eq!(room.device_person("secret1").as_deref(), Some("1@x"));
        assert_eq!(room.device_person("other"), None);
        for i in 0..MAX_DEVICES_PER_MEMBER {
            room.add_device(&format!("e{i}"), &format!("s{i}"), "1@x", "", 10 + i as u64);
        }
        assert_eq!(room.devices_of("1@x").count(), MAX_DEVICES_PER_MEMBER);
        assert_eq!(room.device_person("secret1"), None, "the oldest went");
        assert!(room.revoke_device("e0"));
        assert_eq!(room.device_person("s0"), None);
        room.kick("1@x");
        assert_eq!(room.devices_of("1@x").count(), 0, "kicked, devices gone");
    }
}
