//! The server's effects: the list, trying one out, and adding, exporting and deleting the
//! streamer's own effect files (docs/effects/SPEC.md §6.2).

use std::collections::BTreeMap;

use fluxtuber_format::effect::{LocalText, Param, WeightReport};
use fluxtuber_redeems::EffectId;
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value, json};

use super::{ApiError, Client};

/// Content type of an effect file upload, the same the server expects.
const EFFECT_CONTENT_TYPE: &str = "application/x-fluxtuber-effect";

/// One effect in the server's list.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EffectSummary {
    pub id: String,
    pub name: LocalText,
    /// Comes with the program and can not be changed or deleted.
    #[serde(default)]
    pub builtin: bool,
    /// Knobs a rule may set, like how often it hits.
    #[serde(default)]
    pub params: Vec<Param>,
    /// Puts a costume on, so the streamer may pick another one per person.
    #[serde(default)]
    pub costume: bool,
    /// How heavy it is for OBS; an older server sends none.
    #[serde(default)]
    pub weight: Option<WeightReport>,
}

/// What one person wears when an effect puts a costume on, as the streamer chose.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CostumeChoice {
    /// One of the person's own avatar costumes, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub costume: Option<String>,
    /// No costume for this person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip: bool,
}

impl Client {
    /// Sets or (with `None`) clears what one person wears for an effect's costume.
    pub async fn set_costume_choice(
        self,
        effect: String,
        person: String,
        choice: Option<CostumeChoice>,
    ) -> Result<(), ApiError> {
        // Effect ids and Fluxer IDs hold only letters, digits, `-`, `@` and dots.
        let url = format!("{}/api/redeems/costumes/{effect}/{person}", self.base);
        let request = match choice {
            Some(c) => self.http.put(url).json(&c),
            None => self.http.delete(url),
        };
        Self::no_content(request.send().await).await
    }
}

/// How thrown things land when an effect is tried out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Force {
    /// As the effect's own chance says.
    #[default]
    Random,
    /// Every throw hits.
    Hit,
    /// Every throw misses.
    Miss,
}

impl Force {
    pub const ALL: [Force; 3] = [Force::Random, Force::Hit, Force::Miss];

    fn word(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::Hit => "hit",
            Self::Miss => "miss",
        }
    }
}

impl Client {
    /// Plays an effect now on one person, or on everyone on stream with `None`, with a rule's
    /// knob values.
    pub async fn play(
        self,
        effect: EffectId,
        fluxer_user_id: Option<String>,
        params: BTreeMap<String, Number>,
    ) -> Result<(), ApiError> {
        let url = format!("{}/api/effects", self.base);
        let body = json!({ "effect": effect, "fluxer_user_id": fluxer_user_id, "params": params });
        Self::no_content(self.http.post(url).json(&body).send().await).await
    }

    /// Plays an effect now, with its throws landing as `force` says.
    pub async fn try_effect(
        self,
        effect: EffectId,
        fluxer_user_id: Option<String>,
        force: Force,
    ) -> Result<(), ApiError> {
        let url = format!("{}/api/effects", self.base);
        let body = json!({
            "effect": effect,
            "fluxer_user_id": fluxer_user_id,
            "force": force.word(),
        });
        Self::no_content(self.http.post(url).json(&body).send().await).await
    }

    /// Adds an effect file; answers with the id it was saved under, which has a number added
    /// when the id was taken.
    pub async fn import_effect(self, bytes: Vec<u8>) -> Result<String, ApiError> {
        let request = self
            .http
            .post(format!("{}/api/effects/import", self.base))
            .header(reqwest::header::CONTENT_TYPE, EFFECT_CONTENT_TYPE)
            .body(bytes);
        let reply: Value = Self::reply(request.send().await).await?;
        Ok(reply["id"].as_str().unwrap_or_default().to_owned())
    }

    /// The whole file of an effect, for saving it somewhere.
    pub async fn export_effect(self, id: String) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}/api/effects/{id}/file", self.base);
        let reply = self.http.get(url).send().await.map_err(ApiError::offline)?;
        if !reply.status().is_success() {
            return Self::reply::<Value>(Ok(reply)).await.map(|_| Vec::new());
        }
        let bytes = reply.bytes().await.map_err(ApiError::offline)?;
        Ok(bytes.to_vec())
    }

    /// Saves a new version of one of the streamer's own effects.
    pub async fn replace_effect(self, id: String, bytes: Vec<u8>) -> Result<(), ApiError> {
        let request = self
            .http
            .put(format!("{}/api/effects/{id}", self.base))
            .header(reqwest::header::CONTENT_TYPE, EFFECT_CONTENT_TYPE)
            .body(bytes);
        Self::no_content(request.send().await).await
    }

    /// Moves one of the streamer's own effects to the server's trash.
    pub async fn delete_effect(self, id: String) -> Result<(), ApiError> {
        let url = format!("{}/api/effects/{id}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }
}
