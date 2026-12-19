//! What the server decides before an effect plays (docs/effects/SPEC.md §6.1): the values of
//! the effect's knobs for this play, and which thrown things hit. Every overlay that shows the
//! same friend then draws the same result, and the log can say who hit.

use std::collections::BTreeMap;

use serde_json::Value;

use super::EffectManifest;

/// Mixed into the seed for the hit rolls, so the overlay's own draws can never shift them.
pub const HIT_STREAM: u32 = 0x9E37_79B9;

/// mulberry32: small, fast and the same in Rust and in the overlay's JavaScript.
#[derive(Debug, Clone)]
pub struct Prng(u32);

impl Prng {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// The next number in `0.0..1.0`.
    pub fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// Every knob of the effect with its value for this play: the rule's choice clamped to the
/// knob's range, or the effect's default. Choices for knobs the effect does not have are
/// dropped.
pub fn params_for(
    effect: &EffectManifest,
    chosen: &BTreeMap<String, serde_json::Number>,
) -> BTreeMap<String, f64> {
    effect
        .params
        .iter()
        .map(|p| {
            let (lo, hi) = p.range();
            let value = chosen
                .get(&p.key)
                .and_then(serde_json::Number::as_f64)
                .filter(|v| v.is_finite())
                .map_or(p.default, |v| v.clamp(lo, hi));
            (p.key.clone(), value)
        })
        .collect()
}

/// A number field of a layer that may be a plain number or `"$knob"`.
fn plain_or_param(value: Option<&Value>, params: &BTreeMap<String, f64>, default: f64) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::String(s)) => s
            .strip_prefix('$')
            .and_then(|key| params.get(key))
            .copied()
            .unwrap_or(default),
        _ => default,
    }
}

/// Which projectiles hit, by the index of their `throw` layer: `{"1": [true, false, true]}`.
/// Layers that are switched off are left out, as the overlay leaves them out.
pub fn roll_hits(
    effect: &EffectManifest,
    params: &BTreeMap<String, f64>,
    seed: u32,
) -> BTreeMap<String, Vec<bool>> {
    let mut rolls = Prng::new(seed ^ HIT_STREAM);
    let Some(layers) = effect.json.get("layers").and_then(Value::as_array) else {
        return BTreeMap::new();
    };
    layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| {
            layer.get("kind").and_then(Value::as_str) == Some("throw")
                && layer.get("enabled").and_then(Value::as_bool) != Some(false)
        })
        .map(|(index, layer)| {
            let count = plain_or_param(layer.get("count"), params, 1.0)
                .round()
                .max(0.0);
            let chance = plain_or_param(layer.get("hit_chance"), params, 100.0);
            // Counts are at most 20 by the checker, so the cast can not lose anything.
            let hits = (0..count as u32)
                .map(|_| rolls.next_f64() * 100.0 < chance)
                .collect();
            (index.to_string(), hits)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::read_manifest;

    const RAIN: &str = include_str!("../../../../docs/effects/examples/gif-tomato-rain.json");

    #[test]
    fn mulberry32_matches_the_overlay() {
        // The same vectors as tools/effects/core_check.js.
        let mut p = Prng::new(42);
        for want in [0.601_103_751_92, 0.448_290_558_998, 0.852_465_793_49] {
            assert!((p.next_f64() - want).abs() < 1e-9);
        }
    }

    #[test]
    fn params_are_clamped_and_defaulted() {
        let rain = read_manifest(RAIN.as_bytes()).expect("rain");
        let chosen = BTreeMap::from([
            ("count".to_owned(), serde_json::Number::from(99)),
            ("nonsense".to_owned(), serde_json::Number::from(1)),
        ]);
        let params = params_for(&rain, &chosen);
        assert_eq!(params.get("count"), Some(&6.0), "clamped to the knob's max");
        assert_eq!(params.get("hit_chance"), Some(&60.0), "the default");
        assert!(!params.contains_key("nonsense"));
    }

    #[test]
    fn hits_follow_the_seed_and_the_chance() {
        let rain = read_manifest(RAIN.as_bytes()).expect("rain");
        let mut params = params_for(&rain, &BTreeMap::new());
        let first = roll_hits(&rain, &params, 7);
        assert_eq!(
            first.keys().collect::<Vec<_>>(),
            ["1"],
            "the throw is layer 1"
        );
        assert_eq!(first["1"].len(), 3, "count defaults to 3");
        assert_eq!(roll_hits(&rain, &params, 7), first, "same seed, same hits");
        params.insert("hit_chance".into(), 100.0);
        assert!(roll_hits(&rain, &params, 7)["1"].iter().all(|h| *h));
        params.insert("hit_chance".into(), 0.0);
        assert!(roll_hits(&rain, &params, 7)["1"].iter().all(|h| !*h));
    }

    #[test]
    fn effects_without_throws_roll_nothing() {
        let bonk = crate::effect::builtin("bonk").expect("bonk");
        assert!(roll_hits(bonk, &BTreeMap::new(), 1).is_empty());
    }
}
