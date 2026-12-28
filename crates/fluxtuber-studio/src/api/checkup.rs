//! What the checkup on the settings page asks the server beyond the snapshot.

use super::{ApiError, Client};

impl Client {
    /// Whether the page for OBS opens.
    pub async fn overlay_opens(self) -> bool {
        let url = format!("{}/overlay", self.base);
        matches!(self.http.get(url).send().await, Ok(r) if r.status().is_success())
    }

    /// How many cameras the server finds, or why it can not tell.
    pub async fn camera_count(self) -> Result<usize, ApiError> {
        self.face_cameras().await.map(|c| c.len())
    }
}
