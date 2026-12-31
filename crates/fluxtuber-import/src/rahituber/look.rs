//! A RahiTuber picture's tint: `<tint r g b a/>` inside the picture element, each 0 to 1 (older
//! files keep it on the layer as `<idleTint>`, `<talkTint>` and so on). It multiplies the
//! picture, and its alpha makes the picture see-through. A layer with `inheritTint` takes the
//! colour of the layer it moves with (`motionParent`) instead of its own. Mouths for sounds
//! take the talking picture's tint unless the layer has `separatePhonemeTints` on.

use roxmltree::Node;

use super::{child, flag, number};

/// The most layers followed up for an inherited tint, which also stops a loop.
const MAX_INHERITED: usize = 64;

/// The layer-level name older files use for the tint of picture element `element`.
fn old_name(element: &str) -> Option<&'static str> {
    Some(match element {
        "IdleSprite" => "idleTint",
        "TalkSprite" => "talkTint",
        "BlinkSprite" => "blinkTint",
        "TalkBlinkSprite" => "talkBlinkTint",
        "ScreamSprite" => "screamTint",
        _ => return None,
    })
}

/// The part's tint (`#rrggbb`, none for white) and opacity for picture element `element`.
pub(super) fn tint(layer: Node, element: &str) -> (Option<String>, f32) {
    let sound = super::VOWEL_SPRITES.iter().any(|(tag, _)| *tag == element);
    let element = if sound && !flag(layer, "separatePhonemeTints", false) {
        "TalkSprite"
    } else {
        element
    };
    let mut from = layer;
    for _ in 0..MAX_INHERITED {
        match inherited_from(from) {
            Some(parent) => from = parent,
            None => break,
        }
    }
    // The other layer's matching picture, or its idle one when it has no such picture.
    let element = if from == layer || child(from, element).is_some() {
        element
    } else {
        "IdleSprite"
    };
    own_tint(from, element)
}

/// The layer whose colour `layer` takes, when it takes one.
fn inherited_from<'a, 'i>(layer: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    if !flag(layer, "inheritTint", false) {
        return None;
    }
    let id = layer.attribute("motionParent").filter(|p| !p.is_empty())?;
    layer
        .parent()?
        .children()
        .find(|n| n.has_tag_name("layer") && n.attribute("id") == Some(id) && *n != layer)
}

/// The tint the layer itself sets for picture element `element`.
fn own_tint(layer: Node, element: &str) -> (Option<String>, f32) {
    let node = child(layer, element)
        .and_then(|e| child(e, "tint"))
        .or_else(|| old_name(element).and_then(|name| child(layer, name)));
    let Some(node) = node else {
        return (None, 1.0);
    };
    let channel = |key: &str| number(node, key, 1.0).clamp(0.0, 1.0);
    let byte = |v: f64| (v * 255.0).round() as u8;
    let rgb = [byte(channel("r")), byte(channel("g")), byte(channel("b"))];
    let tint =
        (rgb != [255, 255, 255]).then(|| format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
    let opacity = ((channel("a") * 100.0).round() / 100.0) as f32;
    (tint, opacity)
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    fn tint_of(xml: &str, element: &str) -> (Option<String>, f32) {
        let doc = Document::parse(xml).expect("test xml");
        tint(doc.root_element(), element)
    }

    #[test]
    fn mouths_for_sounds_take_the_talking_tint_unless_told_not_to() {
        let xml = |separate: &str| {
            format!(
                r#"<layer separatePhonemeTints="{separate}">
                  <TalkSprite><tint r="0" g="0" b="1" a="1"/></TalkSprite>
                  <OpenSprite><tint r="1" g="0" b="0" a="1"/></OpenSprite></layer>"#
            )
        };
        assert_eq!(
            tint_of(&xml("0"), "OpenSprite"),
            (Some("#0000ff".into()), 1.0)
        );
        assert_eq!(
            tint_of(&xml("1"), "OpenSprite"),
            (Some("#ff0000".into()), 1.0)
        );
    }

    #[test]
    fn a_layer_can_take_the_colour_of_the_layer_it_moves_with() {
        let xml = r#"<layers>
            <layer id="body"><IdleSprite><tint r="0" g="1" b="0" a="1"/></IdleSprite></layer>
            <layer id="arm" motionParent="body" inheritTint="1">
              <IdleSprite><tint r="1" g="0" b="0" a="1"/></IdleSprite><TalkSprite/></layer>
            <layer id="loop" motionParent="loop" inheritTint="1"/>
          </layers>"#;
        let doc = Document::parse(xml).expect("test xml");
        let arm = doc
            .descendants()
            .find(|n| n.attribute("id") == Some("arm"))
            .expect("arm");
        assert_eq!(tint(arm, "IdleSprite"), (Some("#00ff00".into()), 1.0));
        assert_eq!(
            tint(arm, "TalkSprite"),
            (Some("#00ff00".into()), 1.0),
            "the body's idle colour when it has no talking picture"
        );
        let looped = doc
            .descendants()
            .find(|n| n.attribute("id") == Some("loop"))
            .expect("loop");
        assert_eq!(tint(looped, "IdleSprite"), (None, 1.0));
    }

    #[test]
    fn a_tint_colours_and_fades_its_own_picture() {
        let xml = r#"<layer><IdleSprite path="a.png"><tint r="1" g="0.5" b="0" a="0.5"/></IdleSprite>
            <talkTint r="0" g="0" b="1" a="1"/><TalkSprite path="t.png"/></layer>"#;
        assert_eq!(tint_of(xml, "IdleSprite"), (Some("#ff8000".into()), 0.5));
        assert_eq!(
            tint_of(xml, "TalkSprite"),
            (Some("#0000ff".into()), 1.0),
            "older files"
        );
        assert_eq!(tint_of(xml, "BlinkSprite"), (None, 1.0));
        let white = r#"<layer><IdleSprite><tint r="1" g="1" b="1" a="1"/></IdleSprite></layer>"#;
        assert_eq!(tint_of(white, "IdleSprite"), (None, 1.0));
    }
}
