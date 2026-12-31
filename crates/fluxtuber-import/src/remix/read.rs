//! Reading a `.pngRemix` file's sprites and pictures: each sprite with the values the importer
//! uses, and each picture by its id, from `image_manager_data` or, in older files, from the
//! sprite itself.

use std::borrow::Cow;
use std::collections::HashMap;

use super::states;
use crate::error::{ImportError, WarningCode, Warnings};
use crate::godot::Variant;

/// One Remix sprite with the values the importer uses.
pub(super) struct Sprite<'a> {
    pub(super) id: i64,
    pub(super) parent: i64,
    pub(super) name: String,
    pub(super) image_id: i64,
    /// The picture id of the sprite's normal map, 0 for none.
    pub(super) normal_id: i64,
    pub(super) kind: &'a str,
    pub(super) flip_h: bool,
    pub(super) flip_v: bool,
    pub(super) quarter_turns: i64,
    /// Follow limits in the newer layout (see [`follow`]).
    pub(super) follows_new: bool,
    pub(super) state: &'a Variant,
    /// Every state of the sprite; the first is `state`.
    pub(super) states: &'a [Variant],
}

pub(super) fn read_sprites<'a>(
    root: &'a Variant,
    warnings: &mut Warnings,
) -> Result<Vec<Sprite<'a>>, ImportError> {
    let Some(Variant::Array(list)) = root.get("sprites_array") else {
        return Err(ImportError::BadRemix("sprites_array is missing".into()));
    };
    let mut out = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let Some(Variant::Array(states)) = item.get("states") else {
            return Err(ImportError::BadRemix("a sprite has no states".into()));
        };
        let Some(state) = states.first() else {
            return Err(ImportError::BadRemix(
                "a sprite has an empty state list".into(),
            ));
        };
        let name = item
            .get("sprite_name")
            .and_then(Variant::as_str)
            .unwrap_or("")
            .to_owned();
        if states::changes_more(states) {
            warnings.add(WarningCode::ExtraStatesIgnored, "");
        }
        let id = item.get("sprite_id").and_then(Variant::as_i64);
        let Some(id) = id else {
            return Err(ImportError::BadRemix("a sprite has no sprite_id".into()));
        };
        out.push(Sprite {
            id,
            parent: item.get("parent_id").and_then(Variant::as_i64).unwrap_or(0),
            name,
            image_id: item
                .get("image_id")
                .and_then(Variant::as_i64)
                .or_else(|| inline_png(item).map(|_| inline_id(index)))
                .unwrap_or(0),
            normal_id: item.get("normal_id").and_then(Variant::as_i64).unwrap_or(0),
            kind: item
                .get("sprite_type")
                .and_then(Variant::as_str)
                .unwrap_or("Sprite2D"),
            flip_h: item
                .get("flipped_h")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
            flip_v: item
                .get("flipped_v")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
            quarter_turns: item.get("rotated").and_then(Variant::as_i64).unwrap_or(0),
            follows_new: item
                .get("updated_follow_movement")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
            state,
            states,
        });
    }
    Ok(out)
}

/// A picture from `image_manager_data`, or from an older file's sprite.
pub(super) struct Picture<'a> {
    pub(super) png: Cow<'a, [u8]>,
    pub(super) name: &'a str,
    pub(super) animated: bool,
}

/// The PNG an older file keeps inside the sprite, if it has one.
pub(super) fn inline_png(item: &Variant) -> Option<Cow<'_, [u8]>> {
    match item.get("img") {
        Some(Variant::Bytes(png)) if !png.is_empty() => Some(Cow::Borrowed(png)),
        Some(Variant::String(text)) if !text.is_empty() => {
            crate::pngtuber_plus::base64(text).map(Cow::Owned)
        }
        _ => None,
    }
}

/// The picture id of an older file's sprite at this position.
pub(super) fn inline_id(index: usize) -> i64 {
    -1 - i64::try_from(index).unwrap_or(i64::MAX - 1)
}

pub(super) fn read_pictures(root: &Variant) -> HashMap<i64, Picture<'_>> {
    let mut out = HashMap::new();
    if let Some(Variant::Array(sprites)) = root.get("sprites_array") {
        for (index, item) in sprites.iter().enumerate() {
            if item.get("image_id").is_some() {
                continue;
            }
            if let Some(png) = inline_png(item) {
                let animated = item
                    .get("img_animated")
                    .and_then(Variant::as_bool)
                    .unwrap_or(false);
                let name = item
                    .get("sprite_name")
                    .and_then(Variant::as_str)
                    .unwrap_or("");
                out.insert(
                    inline_id(index),
                    Picture {
                        png,
                        name,
                        animated,
                    },
                );
            }
        }
    }
    let Some(Variant::Array(list)) = root.get("image_manager_data") else {
        return out;
    };
    for item in list {
        let (Some(id), Some(Variant::Bytes(png))) = (
            item.get("id").and_then(Variant::as_i64),
            item.get("runtime_texture"),
        ) else {
            continue;
        };
        let flag = |key| item.get(key).and_then(Variant::as_bool).unwrap_or(false);
        out.insert(
            id,
            Picture {
                png: Cow::Borrowed(png),
                name: item
                    .get("image_name")
                    .and_then(Variant::as_str)
                    .unwrap_or(""),
                animated: flag("is_apng") || flag("img_animated"),
            },
        );
    }
    out
}
