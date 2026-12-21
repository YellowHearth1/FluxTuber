//! What a redeem does to an avatar on stream.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Longest effect id.
pub const MAX_EFFECT_ID_LEN: usize = 64;

/// Which effect a rule plays: the id of a built-in effect (`tomato`) or of one in the effects
/// library (docs/effects/SPEC.md). Saved as a plain string, the same JSON the earlier list of
/// eight effects used, so old `redeems.json` files keep loading.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EffectId(String);

impl EffectId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// No effect: a rule that only changes the avatar's expression or a toggle.
    pub fn is_none(&self) -> bool {
        self.0.is_empty()
    }

    /// 1–64 of `a-z 0-9 - _`, as effect files require.
    pub fn is_well_formed(&self) -> bool {
        (1..=MAX_EFFECT_ID_LEN).contains(&self.0.len())
            && self
                .0
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    }
}

impl From<&str> for EffectId {
    fn from(id: &str) -> Self {
        Self::new(id)
    }
}

impl fmt::Display for EffectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
