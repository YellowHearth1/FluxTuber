//! How heavy an effect is for OBS (docs/effects/SPEC.md §7), in words, for the «Ефекти» list
//! and the effect editor.

use fluxtuber_format::effect::{Heaviest, Weight, WeightReport};
use iced::Element;

use crate::i18n::t;
use crate::theme::Colors;
use crate::widgets::{self, Tone};

/// The weight in one word, for the line under an effect's name.
pub fn word(weight: Weight) -> String {
    match weight {
        Weight::Light => t!("effects-weight-light"),
        Weight::Medium => t!("effects-weight-medium"),
        Weight::Heavy => t!("effects-weight-heavy"),
    }
}

/// What makes a medium or heavy effect so, in the colour of its weight (SPEC §7).
pub fn hint<'a, M: 'a>(report: &WeightReport, c: Colors) -> Option<Element<'a, M>> {
    let hint = match report.heaviest.as_ref()? {
        Heaviest::Picture {
            path,
            width,
            height,
            frames,
        } => {
            let file: &str = path.rsplit('/').next().unwrap_or(path);
            let (width, height, frames): (u32, u32, u32) = (*width, *height, *frames);
            t!(
                "effects-heavy-picture",
                file = file,
                width = width,
                height = height,
                frames = frames
            )
        }
        Heaviest::Layer {
            index,
            label,
            nodes,
        } => {
            let layer = if label.trim().is_empty() {
                let number: usize = index + 1;
                t!("effects-layer-number", number = number)
            } else {
                widgets::short(label, widgets::NAME_CHARS)
            };
            let count: u32 = *nodes;
            t!("effects-heavy-layer", layer = layer, count = count)
        }
        Heaviest::Filter { .. } => t!("effects-heavy-filter"),
    };
    let tone = if report.weight == Weight::Heavy {
        Tone::Bad
    } else {
        Tone::Wait
    };
    Some(widgets::status(hint, tone, c))
}
