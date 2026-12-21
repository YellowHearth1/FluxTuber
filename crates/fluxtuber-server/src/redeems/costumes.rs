//! Per-person costume choices kept with the redeem settings (docs/effects/SPEC.md §6.4).

use super::Redeems;
use crate::costume_choice::CostumeChoice;
use crate::hub::{Hub, Play};
use crate::library::{LibraryError, valid_fluxer_id};
use crate::store::write_json;

impl Redeems {
    /// What this person wears for this effect's costume, when the streamer chose.
    pub fn costume_choice(&self, effect: &str, fluxer_user_id: &str) -> Option<CostumeChoice> {
        self.lock()
            .settings
            .costume_overrides
            .get(effect)?
            .get(fluxer_user_id)
            .cloned()
    }

    /// Sets or (with `None`) clears what this person wears for this effect's costume.
    pub fn set_costume_choice(
        &self,
        effect: &str,
        fluxer_user_id: &str,
        choice: Option<CostumeChoice>,
    ) -> Result<(), LibraryError> {
        if !valid_fluxer_id(fluxer_user_id) {
            return Err(LibraryError::Invalid("not a Fluxer ID".into()));
        }
        if !self.effects.knows(effect) {
            return Err(LibraryError::Invalid(format!("unknown effect {effect}")));
        }
        if let Some(c) = &choice {
            c.check().map_err(LibraryError::Invalid)?;
        }
        let mut inner = self.lock();
        let mut settings = inner.settings.clone();
        let people = settings
            .costume_overrides
            .entry(effect.to_owned())
            .or_default();
        match choice {
            Some(c) => {
                people.insert(fluxer_user_id.to_owned(), c);
            }
            None => {
                people.remove(fluxer_user_id);
            }
        }
        settings
            .costume_overrides
            .retain(|_, people| !people.is_empty());
        write_json(&self.dir.join("redeems.json"), &settings, false)?;
        inner.settings = settings;
        Ok(())
    }

    /// Drops every costume choice for an effect, once it is deleted.
    pub fn forget_costume_choices(&self, effect: &str) -> Result<(), LibraryError> {
        let mut inner = self.lock();
        if !inner.settings.costume_overrides.contains_key(effect) {
            return Ok(());
        }
        let mut settings = inner.settings.clone();
        settings.costume_overrides.remove(effect);
        write_json(&self.dir.join("redeems.json"), &settings, false)?;
        inner.settings = settings;
        Ok(())
    }

    /// Plays an effect on one person, with the costume the streamer chose for them.
    pub fn play_on(&self, hub: &Hub, fluxer_user_id: &str, mut play: Play) {
        play.costume = self.costume_choice(play.effect.as_str(), fluxer_user_id);
        // A skipped costume puts nothing on, so there is nothing to put back after a reload.
        if play.costume.as_ref().is_some_and(|c| c.skip) {
            play.costume_ms = None;
        }
        hub.play_effect(fluxer_user_id, play);
    }
}
