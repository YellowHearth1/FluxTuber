//! Small JSON settings files in the data folder, written safely.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::library::LibraryError;

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_owned(),
        source,
    }
}

pub(crate) fn read_json<T: Default + for<'de> Deserialize<'de>>(
    path: &Path,
) -> Result<T, LibraryError> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| LibraryError::Invalid(format!("{} is damaged: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(io_err(path)(e)),
    }
}

/// Writes through a temporary file. `private` files get mode 600 before any byte is written.
pub(crate) fn write_json(
    path: &Path,
    value: &impl Serialize,
    private: bool,
) -> Result<(), LibraryError> {
    use std::io::Write as _;
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|e| LibraryError::Invalid(e.to_string()))?;
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options.open(&tmp).map_err(io_err(&tmp))?;
    file.write_all(&bytes).map_err(io_err(&tmp))?;
    file.sync_all().map_err(io_err(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io_err(path))
}

/// A random key of `bytes` bytes as lowercase hex, from the system's random source.
pub(crate) fn random_hex(bytes: usize) -> Result<String, LibraryError> {
    Ok(random_bytes(bytes)?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// `bytes` random bytes from the system's random source.
pub(crate) fn random_bytes(bytes: usize) -> Result<Vec<u8>, LibraryError> {
    use std::io::Read as _;
    let path = Path::new("/dev/urandom");
    let mut buf = vec![0u8; bytes];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|source| LibraryError::Io {
            path: path.to_owned(),
            source,
        })?;
    Ok(buf)
}

/// A random token of `bytes` bytes as base64url, for links and cookies.
pub(crate) fn random_token(bytes: usize) -> Result<String, LibraryError> {
    Ok(fluxtuber_room::b64::url(&random_bytes(bytes)?))
}

/// Compares two secrets without leaking how much of them matched through timing.
pub(crate) fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}
