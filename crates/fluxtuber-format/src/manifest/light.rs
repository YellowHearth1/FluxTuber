//! A light shining on the avatar (`effects.light`, and an expression's own `light`), like a
//! lamp beside it: parts near it get brighter (or darker, or take its colour), most at its middle
//! and less towards its edge. A part with a normal map (`normal_map`) is lit only where its
//! surface faces the light, so it looks rounded.

use serde::{Deserialize, Serialize};

/// How a light mixes with the parts it shines on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LightBlend {
    /// Adds the light's colour: brighter.
    #[default]
    Add,
    /// Takes the light's colour away: darker.
    Subtract,
    /// Paints the light's colour over the part.
    Mix,
}

/// A light on the canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Light {
    /// Where its middle is, in canvas pixels; it may be off the canvas.
    pub x: f32,
    pub y: f32,
    /// How far it reaches, in canvas pixels: it is full out to a quarter of this, then fades to
    /// nothing at this distance.
    #[serde(default = "radius_px")]
    pub radius_px: f32,
    /// Its colour, `#rrggbb`.
    #[serde(default = "white")]
    pub color: String,
    /// How strong it is: 1 adds the part's own colour once over at the middle.
    #[serde(default = "energy")]
    pub energy: f32,
    #[serde(default, skip_serializing_if = "is_add")]
    pub blend: LightBlend,
}

/// The farthest a light reaches, and the most it can be made strong.
pub const MAX_LIGHT_RADIUS: f32 = 20_000.0;
pub const MAX_LIGHT_ENERGY: f32 = 16.0;
/// The share of the radius out to which a light is at full strength.
pub const LIGHT_CORE: f32 = 0.25;

fn radius_px() -> f32 {
    500.0
}

fn white() -> String {
    "#ffffff".into()
}

fn energy() -> f32 {
    1.0
}

fn is_add(blend: &LightBlend) -> bool {
    *blend == LightBlend::Add
}

impl Light {
    /// Whether every number is in range and the colour is `#rrggbb`.
    pub fn is_valid(&self) -> bool {
        let spot = |n: f32| n.is_finite() && n.abs() <= MAX_LIGHT_RADIUS;
        spot(self.x)
            && spot(self.y)
            && self.radius_px.is_finite()
            && (1.0..=MAX_LIGHT_RADIUS).contains(&self.radius_px)
            && self.energy.is_finite()
            && (0.0..=MAX_LIGHT_ENERGY).contains(&self.energy)
            && super::parse_tint(&self.color).is_some()
    }

    /// How much of the light reaches `distance` canvas pixels from its middle, 0 to 1.
    pub fn reach_at(&self, distance: f32) -> f32 {
        let t = distance / self.radius_px.max(1.0);
        if t <= LIGHT_CORE {
            1.0
        } else if t >= 1.0 {
            0.0
        } else {
            1.0 - (t - LIGHT_CORE) / (1.0 - LIGHT_CORE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_reads_with_defaults_and_is_checked() {
        let light: Light = serde_json::from_str(r#"{"x": 10, "y": -20}"#).expect("defaults");
        assert_eq!(
            (light.radius_px, light.energy, light.blend),
            (500.0, 1.0, LightBlend::Add)
        );
        assert_eq!(light.color, "#ffffff");
        assert!(light.is_valid());
        let written = serde_json::to_value(&light).expect("json");
        assert!(
            written.get("blend").is_none(),
            "adding is the default and is not written"
        );
        for broken in [
            Light {
                radius_px: 0.0,
                ..light.clone()
            },
            Light {
                energy: 100.0,
                ..light.clone()
            },
            Light {
                color: "white".into(),
                ..light.clone()
            },
            Light {
                x: f32::NAN,
                ..light.clone()
            },
        ] {
            assert!(!broken.is_valid(), "{broken:?}");
        }
    }

    #[test]
    fn a_light_is_full_near_its_middle_and_fades_to_its_edge() {
        let light: Light =
            serde_json::from_str(r#"{"x": 0, "y": 0, "radius_px": 400}"#).expect("light");
        assert_eq!(light.reach_at(0.0), 1.0);
        assert_eq!(light.reach_at(100.0), 1.0);
        assert!((light.reach_at(250.0) - 0.5).abs() < 1e-6);
        assert_eq!(light.reach_at(400.0), 0.0);
        assert_eq!(light.reach_at(9000.0), 0.0);
    }
}
