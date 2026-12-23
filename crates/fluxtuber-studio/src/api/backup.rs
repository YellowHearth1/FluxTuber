//! The copy of the settings, avatars and effects in one file (`GET /api/backup`).

use super::{ApiError, Client};

impl Client {
    /// Where the server gives the copy, for a browser to download it.
    pub fn backup_url(&self) -> String {
        format!("{}/api/backup", self.base)
    }

    /// The copy as a `.fluxtuber-backup` file.
    pub async fn backup(self) -> Result<Vec<u8>, ApiError> {
        let url = self.backup_url();
        let reply = self.http.get(url).send().await.map_err(ApiError::offline)?;
        Self::bytes(reply).await
    }
}
