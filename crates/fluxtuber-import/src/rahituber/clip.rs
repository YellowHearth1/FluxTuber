//! RahiTuber layers drawn only where another layer is (`clipID`), or only where it is not
//! (`clipInvert`), as parts clipped to that layer's parts (`clip_to`, `clip_invert`). Read from
//! RahiTuber's open source code; none of it is used.
//!
//! The layer clipped to may be a folder, which clips to every layer in it; and a layer may be
//! clipped to several (`clipToMultiple` with `<clipIDs><id>…</id></clipIDs>`). FluxTuber clips
//! to one picture at a time, the first of them that shows, so both are drawn more simply, with
//! a warning.

use std::collections::HashMap;

use roxmltree::Node;

use super::{child, flag};
use crate::rig::Draft;

/// What the layer is clipped to, by layer or folder id, and whether it is turned inside out;
/// `None` when it is not clipped.
fn target(layer: Node) -> Option<(Vec<String>, bool)> {
    let one = layer
        .attribute("clipID")
        .filter(|id| !id.is_empty())
        .map(str::to_owned);
    let many: Vec<String> = if flag(layer, "clipToMultiple", false) {
        child(layer, "clipIDs")
            .map(|list| {
                list.children()
                    .filter(|n| n.has_tag_name("id"))
                    .filter_map(|n| n.text().map(str::trim).filter(|t| !t.is_empty()))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let ids = if many.is_empty() {
        one.into_iter().collect()
    } else {
        many
    };
    (!ids.is_empty()).then(|| (ids, flag(layer, "clipInvert", false)))
}

/// Clips the drafts of each clipped layer. `layers` are all the file's layers, `parts_of` the
/// part ids made from each layer id. Returns the names of layers clipped more simply.
pub(super) fn apply(
    layers: &[Node],
    parts_of: &HashMap<String, Vec<String>>,
    drafts: &mut [Draft],
) -> Vec<String> {
    let mut simplified = Vec::new();
    for layer in layers {
        let (Some(id), Some((targets, invert))) = (layer.attribute("id"), target(*layer)) else {
            continue;
        };
        let Some(own) = parts_of.get(id) else {
            continue;
        };
        let mut masks: Vec<String> = Vec::new();
        let mut several = targets.len() > 1;
        for t in &targets {
            if let Some(parts) = parts_of.get(t) {
                masks.extend(parts.iter().cloned());
                continue;
            }
            // A folder: every layer in it.
            let inside: Vec<&Vec<String>> = layers
                .iter()
                .filter(|l| l.attribute("inFolder") == Some(t.as_str()))
                .filter_map(|l| l.attribute("id").and_then(|i| parts_of.get(i)))
                .collect();
            several |= inside.len() > 1;
            masks.extend(inside.into_iter().flatten().cloned());
        }
        // Not to its own parts, and each mask once, first place kept.
        let mut seen = std::collections::HashSet::new();
        masks.retain(|m| !own.contains(m) && seen.insert(m.clone()));
        masks.truncate(fluxtuber_format::manifest::MAX_CLIP_TO);
        if masks.is_empty() {
            continue;
        }
        if several {
            simplified.push(layer.attribute("name").unwrap_or("").to_owned());
        }
        for draft in drafts.iter_mut().filter(|d| own.contains(&d.part.id)) {
            draft.part.clip_to = masks.clone();
            draft.part.clip_invert = invert;
        }
    }
    simplified
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    #[test]
    fn a_layer_names_what_it_is_clipped_to() {
        let doc = Document::parse(
            r#"<layers><layer id="a" clipID="b" clipInvert="1"/><layer id="c"/>
               <layer id="d" clipToMultiple="1" clipID="b"><clipIDs><id>b</id><id>c</id></clipIDs></layer></layers>"#,
        )
        .expect("test xml");
        let layers: Vec<Node> = doc
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .collect();
        assert_eq!(target(layers[0]), Some((vec!["b".into()], true)));
        assert_eq!(target(layers[1]), None);
        assert_eq!(
            target(layers[2]),
            Some((vec!["b".into(), "c".into()], false))
        );
    }
}
