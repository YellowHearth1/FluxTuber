//! Avatars that guests of the room sent: each guest keeps one, under an id made from who they
//! are, so a new one takes the old one's place.

use std::sync::Arc;

use fluxtuber_format::AvatarArchive;

use super::{Library, LibraryError, Participant, write_atomically};

impl Library {
    /// Stores `bytes` under `id`, in place of what was there.
    pub fn store_as(&mut self, id: &str, bytes: &[u8]) -> Result<(), LibraryError> {
        if id.starts_with("example-") || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(LibraryError::Invalid(format!("bad avatar id {id:?}")));
        }
        let archive = AvatarArchive::read(bytes)?;
        let path = self.dir.join("avatars").join(format!("{id}.fluxtuber"));
        write_atomically(&path, bytes)?;
        self.avatars.insert(id.to_owned(), Arc::new(archive));
        Ok(())
    }

    /// Puts a guest on the list wearing `avatar`, keeping whether they were shown and their
    /// own avatars to switch between.
    pub fn wear_guest_avatar(
        &mut self,
        fluxer_user_id: &str,
        name: &str,
        avatar: &str,
    ) -> Result<(), LibraryError> {
        let existing = self
            .roster
            .iter()
            .find(|p| p.fluxer_user_id == fluxer_user_id)
            .cloned();
        let name: String = name.trim().chars().take(64).collect();
        self.upsert_participant(Participant {
            fluxer_user_id: fluxer_user_id.to_owned(),
            display_name: existing
                .as_ref()
                .map_or_else(|| name.clone(), |p| p.display_name.clone()),
            avatar: avatar.to_owned(),
            visible: existing.as_ref().is_none_or(|p| p.visible),
            voice: existing.as_ref().map(|p| p.voice).unwrap_or_default(),
            voice_delay_ms: existing.as_ref().map_or(0, |p| p.voice_delay_ms),
            wardrobe: existing.map(|p| p.wardrobe).unwrap_or_default(),
        })
    }

    /// Takes a guest who left off the list, with their avatar. Someone the host put on the
    /// list wearing another avatar stays.
    pub fn forget_guest(&mut self, fluxer_user_id: &str, avatar: &str) -> Result<(), LibraryError> {
        let wears = self
            .roster
            .iter()
            .any(|p| p.fluxer_user_id == fluxer_user_id && p.avatar == avatar);
        if wears {
            self.remove_participant(fluxer_user_id)?;
        }
        if self.avatars.contains_key(avatar) && !self.roster.iter().any(|p| p.avatar == avatar) {
            self.remove_avatar(avatar)?;
        }
        Ok(())
    }
}
