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

    /// Where the empty drawing to start from is served, with layer names in `lang`, `side`
    /// pixels square; `simple` for the short one with the body and two mouths.
    pub fn template_url(&self, lang: &str, side: u32, simple: bool) -> String {
        format!(
            "{}/api/drawing-template?lang={lang}&side={side}&simple={simple}",
            self.base
        )
    }

    /// An empty layered drawing (`.ora`) with one named layer per part, `side` pixels square.
    pub async fn drawing_template(
        self,
        lang: &'static str,
        side: u32,
        simple: bool,
    ) -> Result<Vec<u8>, ApiError> {
        let url = self.template_url(lang, side, simple);
        let reply = self.http.get(url).send().await.map_err(ApiError::offline)?;
        Self::bytes(reply).await
    }

    /// The avatar's whole `.fluxtuber` file.
    pub async fn export_avatar(self, id: String) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}/api/avatars/{id}/file", self.base);
        let reply = self.http.get(url).send().await.map_err(ApiError::offline)?;
        Self::bytes(reply).await
    }

    /// Shrinks the avatar so the longer side of its canvas is `side` pixels, and gives back
    /// its file from before, so the change can be taken back.
    pub async fn shrink_avatar(self, id: String, side: u32) -> Result<Vec<u8>, ApiError> {
        let before = self.clone().export_avatar(id.clone()).await?;
        let reply = self
            .http
            .post(format!("{}/api/avatars/{id}/shrink", self.base))
            .json(&serde_json::json!({ "side": side }))
            .send()
            .await
            .map_err(ApiError::offline)?;
        Self::bytes(reply).await?;
        Ok(before)
    }

    /// Deletes an avatar nobody wears and gives back its file, so the deletion can be taken
    /// back by uploading it again.
    pub async fn delete_avatar(self, id: String) -> Result<Vec<u8>, ApiError> {
        let before = self.clone().export_avatar(id.clone()).await?;
        let request = self.http.delete(format!("{}/api/avatars/{id}", self.base));
        Self::no_content(request.send().await).await?;
        Ok(before)
    }

    /// Adds an avatar file to the library; the same file comes back under the same id when
    /// that id is free.
    pub async fn upload_avatar(self, bytes: Vec<u8>) -> Result<(), ApiError> {
        let reply = self
            .http
            .post(format!("{}/api/avatars", self.base))
            .header(reqwest::header::CONTENT_TYPE, "application/x-fluxtuber")
            .body(bytes)
            .send()
            .await
            .map_err(ApiError::offline)?;
        Self::bytes(reply).await.map(|_| ())
    }

    /// Puts a changed copy of the avatar's file in its place, under the same id.
    pub async fn replace_avatar(self, id: String, bytes: Vec<u8>) -> Result<(), ApiError> {
        let request = self
            .http
            .put(format!("{}/api/avatars/{id}/file", self.base))
            .header(reqwest::header::CONTENT_TYPE, "application/x-fluxtuber")
            .body(bytes);
        Self::no_content(request.send().await).await
    }

    /// The body of a successful answer, or the server's error.
    pub(super) async fn bytes(reply: reqwest::Response) -> Result<Vec<u8>, ApiError> {
        if !reply.status().is_success() {
            return Self::reply::<serde_json::Value>(Ok(reply))
                .await
                .map(|_| Vec::new());
        }
        Ok(reply.bytes().await.map_err(ApiError::offline)?.to_vec())
    }
}
