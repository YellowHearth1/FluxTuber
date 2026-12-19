//! One stored avatar's file as the window needs it: its manifest, its pictures, and saving
//! where effects aim on it.

use fluxtuber_format::{Anchors, Manifest};

use super::{ApiError, Client};

impl Client {
    /// The avatar's manifest, read with the same rules as the server.
    pub async fn avatar_manifest(self, id: String) -> Result<Manifest, ApiError> {
        let url = format!("{}/api/avatars/{id}/manifest", self.base);
        let reply = self.http.get(url).send().await.map_err(ApiError::offline)?;
        let bytes = Self::bytes(reply).await?;
        Manifest::from_json(&bytes).map_err(|e| ApiError {
            code: "bad_manifest".into(),
            detail: e.to_string(),
        })
    }

    /// One picture of the avatar, as stored in its file.
    pub async fn avatar_image(self, id: String, path: String) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}/api/avatars/{id}/image", self.base);
        let reply = self
            .http
            .get(url)
            .query(&[("path", path)])
            .send()
            .await
            .map_err(ApiError::offline)?;
        Self::bytes(reply).await
    }

    /// Saves where effects aim on the avatar; `None` (or no point at all) clears it.
    pub async fn set_anchors(self, id: String, anchors: Option<Anchors>) -> Result<(), ApiError> {
        let url = format!("{}/api/avatars/{id}/anchors", self.base);
        Self::no_content(self.http.put(url).json(&anchors).send().await).await
    }

    /// The body of a successful answer, or the server's error.
    async fn bytes(reply: reqwest::Response) -> Result<Vec<u8>, ApiError> {
        if !reply.status().is_success() {
            return Self::reply::<serde_json::Value>(Ok(reply))
                .await
                .map(|_| Vec::new());
        }
        Ok(reply.bytes().await.map_err(ApiError::offline)?.to_vec())
    }
}
