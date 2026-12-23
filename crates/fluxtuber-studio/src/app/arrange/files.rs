//! Reading and writing the avatar file of the open «Розставити частини».

use fluxtuber_format::{AvatarArchive, AvatarBody, Part};

use super::super::picture::{Picture, decode_frame, sheets};
use crate::api::ApiError;

/// The avatar file and its decoded pictures, by path.
pub type Loaded = (AvatarArchive, Vec<(String, Picture)>);

pub(super) async fn load(client: crate::api::Client, id: String) -> Result<Box<Loaded>, ApiError> {
    let bytes = client.export_avatar(id).await?;
    unpack(bytes).await
}

async fn unpack(bytes: Vec<u8>) -> Result<Box<Loaded>, ApiError> {
    tokio::task::spawn_blocking(move || {
        let archive = AvatarArchive::read(&bytes).map_err(|e| ApiError {
            code: "bad_avatar_file".into(),
            detail: e.to_string(),
        })?;
        let sheets = sheets(&archive.manifest);
        let pictures = archive
            .images
            .iter()
            .filter_map(|(path, bytes)| {
                decode_frame(bytes, sheets.get(path).copied()).map(|p| (path.clone(), p))
            })
            .collect();
        Ok(Box::new((archive, pictures)))
    })
    .await
    .map_err(|e| ApiError {
        code: "server".into(),
        detail: e.to_string(),
    })?
}

/// Writes the changed file, sends it, and reads it back as the server now has it.
pub(super) async fn save(
    client: crate::api::Client,
    id: String,
    archive: AvatarArchive,
) -> Result<Box<Loaded>, ApiError> {
    let bytes = archive.write().map_err(|e| ApiError {
        code: "bad_avatar_file".into(),
        detail: e.to_string(),
    })?;
    client.replace_avatar(id, bytes.clone()).await?;
    unpack(bytes).await
}

pub(super) fn rig_parts(archive: &AvatarArchive) -> Vec<Part> {
    match &archive.manifest.avatar {
        AvatarBody::Rig(rig) => rig.parts.clone(),
        AvatarBody::Frames(_) => Vec::new(),
    }
}
