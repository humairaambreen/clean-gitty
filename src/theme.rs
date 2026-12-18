//! Colours and type. Pure white / pure black, hairline borders, grey for
//! anything secondary, one calm blue. Colour is only used to mean something.

use gpui::{Hsla, rgb};

pub const FONT: &str = "Geist";
pub const MONO: &str = "Geist Mono";

/// Corner radii.
pub const R_BTN: f32 = 6.;
pub const R_CARD: f32 = 10.;
pub const R_PANEL: f32 = 12.;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    /// Page background: pure white or pure black.
    pub bg: Hsla,
    pub surface: Hsla,
    /// Subtle fills: hover, selected rows, wells.
    pub surface_2: Hsla,
    /// A touch stronger than `surface_2`, for hovering rows inside grey cards.
    pub hover: Hsla,
    /// See-through highlight (hover, selected) for things floating over the page.
    pub wash: Hsla,
    pub ink: Hsla,
    pub ink_2: Hsla,
    pub ink_3: Hsla,
    /// Hairline borders.
    pub line: Hsla,
    /// Hover borders.
    pub line_2: Hsla,
    pub accent: Hsla,
    pub unsaved: Hsla,
    pub local: Hsla,
    pub synced: Hsla,
    pub danger: Hsla,
    pub lanes: [Hsla; 8],
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            bg: c(0xffffff),
            surface: c(0xffffff),
            surface_2: c(0xf4f4f5),
            hover: c(0xe9e9eb),
            wash: Hsla { h: 0., s: 0., l: 0., a: 0.07 },
            ink: c(0x0a0a0a),
            ink_2: c(0x666666),
            ink_3: c(0x8f8f8f),
            line: c(0xebebeb),
            line_2: c(0xd4d4d4),
            accent: c(0x0070f3),
            unsaved: c(0xf5a623),
            local: c(0x0070f3),
            synced: c(0x16a34a),
            danger: c(0xe5484d),
            lanes: [
                c(0x0a0a0a),
                c(0x0070f3),
                c(0x7c3aed),
                c(0x16a34a),
                c(0xdb2777),
                c(0xd97706),
                c(0x0891b2),
                c(0x71717a),
            ],
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            bg: c(0x000000),
            surface: c(0x000000),
            surface_2: c(0x141414),
            hover: c(0x1f1f1f),
            wash: Hsla { h: 0., s: 0., l: 1., a: 0.09 },
            ink: c(0xededed),
            ink_2: c(0xa1a1a1),
            ink_3: c(0x707070),
            line: c(0x242424),
            line_2: c(0x3a3a3a),
            accent: c(0x3291ff),
            unsaved: c(0xf5a623),
            local: c(0x3291ff),
            synced: c(0x46a758),
            danger: c(0xff6166),
            lanes: [
                c(0xededed),
                c(0x3291ff),
                c(0xa78bfa),
                c(0x4ade80),
                c(0xf472b6),
                c(0xf5a623),
                c(0x22d3ee),
                c(0xa1a1aa),
            ],
        }
    }

    /// The same palette with secondary text and lines pushed toward the main ink,
    /// so grey text stays readable on grey glass.
    pub fn on_glass(&self) -> Self {
        let mix = |a: Hsla, b: Hsla, k: f32| Hsla { l: a.l + (b.l - a.l) * k, ..a };
        Self { ink_2: mix(self.ink_2, self.ink, 0.55), ink_3: mix(self.ink_3, self.ink, 0.5), line: mix(self.line, self.ink, 0.2), line_2: mix(self.line_2, self.ink, 0.3), ..*self }
    }

    pub fn lane(&self, i: usize) -> Hsla {
        self.lanes[i % self.lanes.len()]
    }
}

/// A stable colour for anything with a name (used for initials avatars).
pub fn name_color(name: &str, theme: &Theme) -> Hsla {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    theme.lane(1 + (h as usize % (theme.lanes.len() - 1)))
}
