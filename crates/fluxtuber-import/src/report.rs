//! What an import found: each drawn part, the role it was given and whether it sways. The
//! studio and the web page show this right after an import, so the artist can see at once
//! what FluxTuber guessed from the layer names.

use fluxtuber_format::builder::LayerRole;
use fluxtuber_format::{AvatarArchive, AvatarBody};
use serde::Serialize;

/// One drawn part of an imported avatar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundPart {
    /// The part's name, as the layer was called.
    pub name: String,
    /// When it shows, as a [`LayerRole::key`]; `None` for a mix no single role describes.
    pub role: Option<&'static str>,
    /// Whether it sways, like hair or ears, or bends and wags, like a tail.
    pub sways: bool,
}

/// The drawn parts of an avatar, top layer last as in the file. Whole-picture avatars have
/// no parts and give an empty list.
pub fn found_parts(archive: &AvatarArchive) -> Vec<FoundPart> {
    let AvatarBody::Rig(rig) = &archive.manifest.avatar else {
        return Vec::new();
    };
    rig.parts
        .iter()
        .filter(|p| p.image.is_some())
        .map(|p| FoundPart {
            name: p.name.clone(),
            role: LayerRole::of(p).map(LayerRole::key),
            sways: p.wobble.is_some() || p.bend.as_ref().is_some_and(|b| b.wag.is_some()),
        })
        .collect()
}
