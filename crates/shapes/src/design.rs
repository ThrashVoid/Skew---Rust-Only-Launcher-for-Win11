//! The five themes. A theme is more than colours: it has its own typeface, its own dock, Start and Alt+Tab. What all
//! parts of Skew have to agree on is in this table; how the dock, Start and Alt+Tab are laid out is the shell's business.
use crate::color::{rgb, Color, Palette};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Design {
    /// Black, without a colour of its own. One dock that names the app in front; Start is one line to type in.
    #[default]
    Graphite,
    /// Clear glass with a bright rim, and a dock in three pieces.
    Clear,
    /// White, with bright icons and live pictures of the windows in the dock.
    Daylight,
    /// Soft sheets in the colours of the wallpaper, by day and by night. The app in front rises out of the dock.
    Cove,
    /// The glass islands Skew had before it had themes.
    Classic,
}

/// The measures of a theme, in units of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kit {
    /// The typefaces of running text and of headlines. `None`: the system's.
    pub letters: Option<(&'static str, &'static str)>,
    /// The signs of Phosphor Icons instead of those of Windows.
    pub signs: bool,
    /// How high the dock is, and how round.
    pub dock: f32,
    pub dock_round: f32,
    /// One app in the dock: its place and its picture.
    pub slot: f32,
    pub icon: f32,
    /// The space at the ends of the dock.
    pub pad: f32,
    /// From the edge of the screen to the dock, at the normal distance.
    pub edge: f32,
    /// The corners of panels, of windows, of cards and tiles in them, and of rows in lists.
    pub panel: f32,
    pub window: f32,
    pub card: f32,
    pub row: f32,
    /// From the edge of a panel to what is in it.
    pub inner: f32,
    /// How high the head of a window is, and the size of its title.
    pub title: f32,
    pub title_size: f32,
    /// How high a row of a list is, and a button. Buttons are round at the ends.
    pub row_high: f32,
    pub button: f32,
    /// The size of running text.
    pub text: f32,
    /// Shadows are this strong.
    pub shadow: f32,
}

impl Design {
    pub const ALL: [Design; 5] = [Design::Graphite, Design::Clear, Design::Daylight, Design::Cove, Design::Classic];
    /// Names of their own, so they are the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Design::Graphite => "Graphite",
            Design::Clear => "Clear",
            Design::Daylight => "Daylight",
            Design::Cove => "Cove",
            Design::Classic => "Classic",
        }
    }
    pub fn classic(self) -> bool {
        self == Design::Classic
    }
    /// Whether it is always dark, always light, or as the person likes.
    pub fn dark(self) -> Option<bool> {
        match self {
            Design::Graphite | Design::Clear => Some(true),
            Design::Daylight => Some(false),
            Design::Cove | Design::Classic => None,
        }
    }
    /// Whether anything shines through its surfaces.
    pub fn glass(self) -> bool {
        matches!(self, Design::Clear | Design::Cove | Design::Classic)
    }
    /// Whether it takes a colour from the wallpaper or from the person.
    pub fn coloured(self) -> bool {
        matches!(self, Design::Cove | Design::Classic)
    }
    pub fn kit(self) -> Kit {
        match self {
            Design::Graphite => Kit {
                letters: Some(("Geist", "Geist")),
                signs: true,
                dock: 54.0,
                dock_round: 27.0,
                slot: 46.0,
                icon: 21.0,
                pad: 8.0,
                edge: 18.0,
                panel: 24.0,
                window: 26.0,
                card: 18.0,
                row: 12.0,
                inner: 14.0,
                title: 52.0,
                title_size: 13.5,
                row_high: 40.0,
                button: 36.0,
                text: 13.5,
                shadow: 1.0,
            },
            Design::Clear => Kit {
                letters: Some(("Instrument Sans", "Instrument Sans")),
                signs: true,
                dock: 76.0,
                dock_round: 38.0,
                slot: 64.0,
                icon: 52.0,
                pad: 12.0,
                edge: 22.0,
                panel: 36.0,
                window: 40.0,
                card: 24.0,
                row: 20.0,
                inner: 16.0,
                title: 60.0,
                title_size: 18.0,
                row_high: 42.0,
                button: 40.0,
                text: 14.0,
                shadow: 0.7,
            },
            Design::Daylight => Kit {
                letters: Some(("Hanken Grotesk", "Hanken Grotesk")),
                signs: true,
                dock: 80.0,
                dock_round: 34.0,
                slot: 64.0,
                icon: 54.0,
                pad: 14.0,
                edge: 22.0,
                panel: 40.0,
                window: 48.0,
                card: 28.0,
                row: 20.0,
                inner: 18.0,
                title: 72.0,
                title_size: 24.0,
                row_high: 46.0,
                button: 42.0,
                text: 14.0,
                shadow: 0.5,
            },
            Design::Cove => Kit {
                letters: Some(("Onest", "Gabarito")),
                signs: true,
                dock: 64.0,
                dock_round: 32.0,
                slot: 58.0,
                icon: 44.0,
                pad: 10.0,
                edge: 16.0,
                panel: 34.0,
                window: 30.0,
                card: 22.0,
                row: 18.0,
                inner: 16.0,
                title: 60.0,
                title_size: 19.0,
                row_high: 44.0,
                button: 40.0,
                text: 14.0,
                shadow: 0.7,
            },
            Design::Classic => Kit {
                letters: None,
                signs: false,
                dock: 46.0,
                dock_round: 24.0,
                slot: 42.0,
                icon: 26.0,
                pad: 5.0,
                edge: 8.0,
                panel: 28.0,
                window: 12.0,
                card: 16.0,
                row: 16.0,
                inner: 16.0,
                title: 48.0,
                title_size: 14.0,
                row_high: 40.0,
                button: 34.0,
                text: 13.0,
                shadow: 1.0,
            },
        }
    }
}

impl Palette {
    /// The colours of a theme. `dark` and `accent` only matter where the theme leaves them open; Classic has its own ways.
    pub fn of(design: Design, dark: bool, accent: Color) -> Palette {
        let base = Palette { design, ..Palette::new(design.dark().unwrap_or(dark), accent, 0.95) };
        match design {
            Design::Graphite => {
                let ground = rgb(0x0c0c0d);
                Palette {
                    text: rgb(0xf2f2f2),
                    dim: rgb(0x9a9aa0),
                    faint: rgb(0x77777c),
                    card: rgb(0x151516),
                    track: rgb(0x2a2a2d),
                    well: rgb(0x1f1f21),
                    raised: rgb(0x2c2c2f),
                    glow: Color::WHITE.alpha(0.065),
                    line: rgb(0x232325),
                    accent: rgb(0xf2f2f2),
                    on_accent: rgb(0x0b0b0c),
                    tint: (ground, ground),
                    solid: ground,
                    rim: rgb(0x262628),
                    good: rgb(0x86d9a4),
                    warn: rgb(0xe8b765),
                    bad: rgb(0xf0807a),
                    ..base
                }
            }
            Design::Clear => {
                // The glass and the ink on white are the darkest colours of the wallpaper.
                let c = if accent.hsl().1 < 0.15 { 0.25 } else { 1.0 };
                let deep = |l: f32, chroma: f32| Color::oklch(l, chroma * c, accent.hue());
                Palette {
                    text: Color::WHITE,
                    dim: Color::WHITE.alpha(0.74),
                    faint: Color::WHITE.alpha(0.52),
                    card: Color::WHITE.alpha(0.12),
                    track: Color::WHITE.alpha(0.18),
                    well: Color::WHITE.alpha(0.10),
                    raised: Color::WHITE.alpha(0.24),
                    glow: Color::WHITE.alpha(0.10),
                    line: Color::WHITE.alpha(0.16),
                    accent: Color::WHITE,
                    on_accent: deep(0.33, 0.13),
                    tint: (deep(0.25, 0.09).alpha(0.44), deep(0.18, 0.06).alpha(0.60)),
                    solid: deep(0.24, 0.065),
                    rim: Color::WHITE.alpha(0.62),
                    ..base
                }
            }
            Design::Daylight => Palette {
                text: rgb(0x121212),
                dim: rgb(0x6b6863),
                faint: rgb(0x8d8983),
                card: rgb(0xf7f5f3),
                track: rgb(0xe7e4df),
                well: rgb(0xece9e4),
                raised: rgb(0xf0ede9),
                glow: Color::BLACK.alpha(0.045),
                line: rgb(0xeceae6),
                accent: rgb(0x121212),
                on_accent: Color::WHITE,
                tint: (Color::WHITE, Color::WHITE),
                solid: Color::WHITE,
                rim: Color::BLACK.alpha(0.05),
                good: rgb(0x1f8f4f),
                ..base
            },
            Design::Cove => {
                let h = accent.hue();
                let grey = accent.hsl().1 < 0.15;
                let of = |l: f32, c: f32| Color::oklch(l, if grey { c * 0.25 } else { c }, h);
                // The second colour is warm, unless the first one is already.
                let other = if (15.0..110.0).contains(&h) { 250.0 } else { 62.0 };
                if base.dark {
                    Palette {
                        text: of(0.955, 0.010),
                        dim: of(0.775, 0.022),
                        faint: of(0.640, 0.024),
                        card: of(0.295, 0.028).alpha(0.72),
                        track: of(0.380, 0.034),
                        well: of(0.335, 0.030),
                        raised: of(0.430, 0.050),
                        glow: of(0.95, 0.01).alpha(0.075),
                        line: of(0.95, 0.01).alpha(0.11),
                        accent: of(0.800, 0.105),
                        on_accent: of(0.210, 0.040),
                        tint: (of(0.235, 0.030).alpha(0.86), of(0.225, 0.026).alpha(0.90)),
                        solid: of(0.225, 0.022),
                        rim: Color::WHITE.alpha(0.17),
                        warn: Color::oklch(0.820, 0.120, other),
                        bad: Color::oklch(0.720, 0.150, 25.0),
                        ..base
                    }
                } else {
                    Palette {
                        text: of(0.240, 0.035),
                        dim: of(0.440, 0.030),
                        faint: of(0.545, 0.028),
                        card: of(0.928, 0.020).alpha(0.80),
                        track: of(0.880, 0.028),
                        well: of(0.895, 0.024),
                        raised: of(0.995, 0.004),
                        glow: of(0.24, 0.03).alpha(0.055),
                        line: of(0.24, 0.03).alpha(0.10),
                        accent: of(0.480, 0.105),
                        on_accent: of(0.990, 0.010),
                        tint: (of(0.975, 0.010).alpha(0.88), of(0.965, 0.014).alpha(0.92)),
                        solid: of(0.980, 0.008),
                        rim: Color::WHITE.alpha(0.75),
                        warn: Color::oklch(0.520, 0.120, if other > 100.0 { 250.0 } else { 55.0 }),
                        bad: Color::oklch(0.540, 0.180, 25.0),
                        ..base
                    }
                }
            }
            Design::Classic => base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_theme_can_be_read() {
        for design in Design::ALL {
            for dark in [true, false] {
                for hue in (0..360).step_by(30) {
                    let p = Palette::of(design, dark, crate::color::vivid(Color::from_hsl(hue as f32, 0.8, 0.5)));
                    let on = |top: Color, under: Color| under.mix(top.alpha(1.0), top.a);
                    assert_eq!((p.design, design.dark().unwrap_or(p.dark)), (design, p.dark));
                    for ground in [p.solid, on(p.card, p.solid), on(p.well, p.solid)] {
                        let (text, dim) = (on(p.text, ground).contrast(ground), on(p.dim, ground).contrast(ground));
                        assert!(text >= 7.0 && dim >= 4.0, "{design:?} dark {dark} hue {hue}: {text} {dim}");
                    }
                    assert!(p.on_accent.contrast(p.accent) >= 3.0, "{design:?} dark {dark} hue {hue}: {}", p.on_accent.contrast(p.accent));
                    assert!(p.accent.contrast(p.solid) >= 3.0, "{design:?} dark {dark} hue {hue}: {}", p.accent.contrast(p.solid));
                }
            }
        }
    }
    #[test]
    fn docks_hold_what_lies_in_them() {
        for d in Design::ALL {
            let k = d.kit();
            assert!(k.icon < k.slot && k.icon < k.dock && k.dock_round <= k.dock / 2.0 + 1.0, "{d:?}");
        }
    }
}
