use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::super::picture_size::picture_size;
use super::super::{EffectManifest, LocalText, Param, ParamKind, builtins};
use super::*;

fn effect(layers: Value, params: Vec<Param>) -> EffectManifest {
    EffectManifest {
        id: "test".into(),
        name: LocalText::Plain("Test".into()),
        author: String::new(),
        params,
        json: json!({ "layers": layers }),
    }
}

/// A GIF of the given size with `frames` one-pixel image descriptors and a comment extension.
fn gif(width: u16, height: u16, frames: usize) -> Vec<u8> {
    let mut b = b"GIF89a".to_vec();
    b.extend(width.to_le_bytes());
    b.extend(height.to_le_bytes());
    b.extend([0x80, 0, 0]); // a global colour table of 2 colours
    b.extend([0; 6]);
    b.extend([0x21, 0xFE, 3, b'h', b'i', b'!', 0]);
    for _ in 0..frames {
        b.extend([0x21, 0xF9, 4, 0, 10, 0, 0, 0]);
        b.extend([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0]);
        b.extend([2, 2, 0x44, 0x01, 0]);
    }
    b.push(0x3B);
    b
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut b = (data.len() as u32).to_be_bytes().to_vec();
    b.extend(kind);
    b.extend(data);
    b.extend([0; 4]);
    b
}

fn riff_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut b = kind.to_vec();
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    if data.len() % 2 == 1 {
        b.push(0);
    }
    b
}

#[test]
fn picture_sizes_come_from_the_headers() {
    let g = picture_size(&gif(300, 200, 4)).expect("gif");
    assert_eq!((g.width, g.height, g.frames), (300, 200, 4));
    assert_eq!(picture_size(&gif(10, 10, 0)).expect("empty gif").frames, 1);

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = 640u32.to_be_bytes().to_vec();
    ihdr.extend(480u32.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    png.extend(chunk(b"IHDR", &ihdr));
    let still = picture_size(&png).expect("png");
    assert_eq!((still.width, still.height, still.frames), (640, 480, 1));
    let mut apng = png.clone();
    apng.extend(chunk(b"acTL", &[0, 0, 0, 12, 0, 0, 0, 0]));
    apng.extend(chunk(b"IDAT", &[]));
    assert_eq!(picture_size(&apng).expect("apng").frames, 12);

    let mut vp8x = vec![0x02, 0, 0, 0];
    vp8x.extend([0xFF, 0x01, 0]); // width 511 + 1
    vp8x.extend([0x7F, 0, 0]); // height 127 + 1
    let mut body = b"WEBP".to_vec();
    body.extend(riff_chunk(b"VP8X", &vp8x));
    body.extend(riff_chunk(b"ANIM", &[0; 6]));
    for _ in 0..3 {
        body.extend(riff_chunk(b"ANMF", &[0; 17]));
    }
    let mut webp = b"RIFF".to_vec();
    webp.extend((body.len() as u32).to_le_bytes());
    webp.extend(body);
    let w = picture_size(&webp).expect("webp");
    assert_eq!((w.width, w.height, w.frames), (512, 128, 3));

    assert!(picture_size(b"not a picture").is_none());
    assert!(picture_size(b"\x89PNG\r\n\x1a\n").is_none());
}

#[test]
fn built_ins_are_light() {
    for e in builtins() {
        let report = weigh(e, &BTreeMap::new());
        assert_eq!(report.weight, Weight::Light, "{}: {report:?}", e.id);
        assert!(report.heaviest.is_none());
        assert!(report.megapixels.is_sign_positive(), "{}", e.id);
    }
}

#[test]
fn counts_take_the_top_of_their_range() {
    let params = vec![Param {
        key: "count".into(),
        kind: ParamKind::Integer,
        min: Some(1.0),
        max: Some(10.0),
        default: 1.0,
        label: None,
    }];
    let throw = json!([{
        "kind": "throw", "label": "rain", "image": "builtin:tomato", "count": "$count",
        "on_hit": [ { "kind": "sprite", "image": "builtin:splat", "count": 1 },
                    { "kind": "text", "text": "hit" } ],
        "on_miss": [ { "kind": "text", "text": "miss" } ]
    }]);
    // 10 projectiles, each with itself, a splat and a text.
    let report = weigh(&effect(throw, params), &BTreeMap::new());
    assert_eq!(report.nodes, 30);
    assert_eq!(report.weight, Weight::Medium);
    assert_eq!(
        report.heaviest,
        Some(Heaviest::Layer {
            index: 0,
            label: "rain".into(),
            nodes: 30
        })
    );

    let off = json!([
        { "kind": "sprite", "image": "builtin:heart", "count": 50, "enabled": false },
        { "kind": "sprite", "image": "builtin:heart", "count": { "rand": [2, 40] } }
    ]);
    let report = weigh(&effect(off, vec![]), &BTreeMap::new());
    assert_eq!((report.nodes, report.weight), (40, Weight::Heavy));
}

#[test]
fn big_animated_pictures_and_filters_weigh() {
    let layers = json!([
        { "kind": "sprite", "image": "images/big.gif", "count": 1 },
        { "kind": "sprite", "image": "images/small.gif", "count": 1 },
        { "kind": "sprite", "image": "images/big.gif", "count": 1 }
    ]);
    let media = BTreeMap::from([
        ("images/big.gif".to_owned(), gif(800, 800, 70)),
        ("images/small.gif".to_owned(), gif(100, 100, 2)),
    ]);
    let report = weigh(&effect(layers, vec![]), &media);
    // 800 × 800 × 70 = 44.8 million pixels, counted once although two layers show it.
    assert_eq!(report.megapixels, 44.8);
    assert_eq!(report.weight, Weight::Heavy);
    assert_eq!(
        report.heaviest,
        Some(Heaviest::Picture {
            path: "images/big.gif".into(),
            width: 800,
            height: 800,
            frames: 70
        })
    );

    let filter = json!([{ "kind": "throw", "image": "builtin:tomato", "on_hit": [
        { "kind": "costume", "label": "green", "source": { "from": "filter", "hue_deg": 90 } }
    ] }]);
    let report = weigh(&effect(filter, vec![]), &BTreeMap::new());
    assert!(report.filter);
    assert_eq!(report.weight, Weight::Medium);
    assert!(matches!(
        report.heaviest,
        Some(Heaviest::Filter { index: 0, .. })
    ));
    let shown = serde_json::to_value(&report).expect("json");
    assert_eq!(shown["weight"], "medium");
    assert_eq!(shown["heaviest"]["kind"], "filter");
}
