//! Design tokens: every colour, size and gap the views use. Views never write a colour or a
//! size of their own.

use iced::Color;
use iced::theme::Palette;

use crate::prefs::ThemeChoice;

/// Colours of one palette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Window background.
    pub background: Color,
    /// Cards and the side menu.
    pub surface: Color,
    /// Fields and pressed items.
    pub surface_alt: Color,
    /// Thin lines.
    pub border: Color,
    /// Main text.
    pub text: Color,
    /// Secondary text.
    pub muted: Color,
    /// Buttons that move things on, the selected menu item.
    pub accent: Color,
    /// Text on `accent`.
    pub on_accent: Color,
    /// Done.
    pub success: Color,
    /// Needs a look.
    pub warning: Color,
    /// Broken or destructive.
    pub danger: Color,
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Dark palette (default): calm, low glare next to a game or OBS.
pub const DARK: Colors = Colors {
    background: rgb(0x14161b),
    surface: rgb(0x1d2027),
    surface_alt: rgb(0x272b34),
    border: rgb(0x343946),
    text: rgb(0xeceef2),
    muted: rgb(0xa7adba),
    accent: rgb(0xf2c230),
    on_accent: rgb(0x1a1607),
    success: rgb(0x5fd08a),
    warning: rgb(0xf0b44c),
    danger: rgb(0xff7a7a),
};

/// Light palette.
pub const LIGHT: Colors = Colors {
    background: rgb(0xf6f6f3),
    surface: rgb(0xffffff),
    surface_alt: rgb(0xeceae4),
    border: rgb(0xd6d3cb),
    text: rgb(0x1b1c20),
    muted: rgb(0x55596a),
    accent: rgb(0x7a5a00),
    on_accent: rgb(0xffffff),
    success: rgb(0x16693a),
    warning: rgb(0x8a5a00),
    danger: rgb(0xb42323),
};

/// Gaps, sizes and radii.
pub mod size {
    /// Tiny gap.
    pub const XS: f32 = 4.0;
    /// Small gap.
    pub const S: f32 = 8.0;
    /// Medium gap.
    pub const M: f32 = 12.0;
    /// Large gap.
    pub const L: f32 = 16.0;
    /// Page padding.
    pub const XL: f32 = 24.0;
    /// Corner radius of cards and buttons.
    pub const RADIUS: f32 = 8.0;
    /// Small print.
    pub const TEXT_S: f32 = 13.0;
    /// Body text.
    pub const TEXT: f32 = 15.0;
    /// Card titles.
    pub const TEXT_L: f32 = 18.0;
    /// Page titles.
    pub const TITLE: f32 = 24.0;
    /// Width of the side menu.
    pub const MENU: f32 = 210.0;
    /// Below this window width the menu folds into a row on top.
    pub const NARROW: f32 = 700.0;
    /// Widest a column of text gets.
    pub const READING: f32 = 760.0;
}

/// Colours for a theme choice.
pub fn colors(choice: ThemeChoice) -> Colors {
    match choice {
        ThemeChoice::Dark => DARK,
        ThemeChoice::Light => LIGHT,
    }
}

/// The iced theme built from a palette, so built-in widgets match the tokens.
pub fn iced_theme(choice: ThemeChoice) -> iced::Theme {
    let c = colors(choice);
    let name = match choice {
        ThemeChoice::Dark => "FluxTuber dark",
        ThemeChoice::Light => "FluxTuber light",
    };
    iced::Theme::custom(
        name,
        Palette {
            background: c.background,
            text: c.text,
            primary: c.accent,
            success: c.success,
            warning: c.warning,
            danger: c.danger,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f32 {
        let channel = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    /// WCAG AA for normal text (4.5:1) on every background text sits on.
    #[test]
    fn text_is_readable_in_every_palette() {
        for (name, c) in [("dark", DARK), ("light", LIGHT)] {
            for bg in [c.background, c.surface, c.surface_alt] {
                for (what, fg) in [
                    ("text", c.text),
                    ("muted", c.muted),
                    ("success", c.success),
                    ("warning", c.warning),
                    ("danger", c.danger),
                ] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 4.5, "{name}: {what} is {ratio:.2}:1");
                }
            }
            let ratio = contrast(c.on_accent, c.accent);
            assert!(ratio >= 4.5, "{name}: accent button is {ratio:.2}:1");
        }
    }
}
