//! This FluxTuber's own key for collabs (docs/instance-voice/DESIGN.md §7.1), made on first
//! start and kept in `instance-key.json`, readable only by the owner.

use std::path::Path;

use fluxtuber_room::fed::Identity;
use serde::{Deserialize, Serialize};

use crate::library::LibraryError;
use crate::store::{random_bytes, read_json, write_json};

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// The secret half, base64.
    #[serde(default)]
    secret: String,
}

/// Reads the key, or makes one and saves it.
pub fn open(dir: &Path) -> Result<Identity, LibraryError> {
    let path = dir.join("instance-key.json");
    let saved: Saved = read_json(&path)?;
    if let Some(secret) =
        fluxtuber_room::b64::decode_url(&saved.secret).and_then(|b| <[u8; 32]>::try_from(b).ok())
    {
        return Ok(Identity::from_secret(secret));
    }
    let identity = new()?;
    let saved = Saved {
        secret: fluxtuber_room::b64::url(&identity.secret()),
    };
    write_json(&path, &saved, true)?;
    Ok(identity)
}

/// A new key from the system's random source.
pub fn new() -> Result<Identity, LibraryError> {
    let bytes: [u8; 32] = random_bytes(32)?
        .try_into()
        .map_err(|_| LibraryError::Invalid("no random".into()))?;
    Ok(Identity::from_secret(bytes))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_key_is_made_once_and_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = super::open(dir.path()).expect("made");
        let again = super::open(dir.path()).expect("read");
        assert_eq!(first.public_text(), again.public_text());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.path().join("instance-key.json"))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
