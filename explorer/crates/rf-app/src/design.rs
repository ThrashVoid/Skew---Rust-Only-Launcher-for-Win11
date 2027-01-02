//! Skew's themes in the file explorer: the colours, corners, letters, signs and the ground of its windows, out of the table that all
//! parts of Skew share (`skew_table`). Classic is the look the explorer had before there were themes, and nothing here touches it.
//! It is also what someone gets who has chosen a theme of the explorer's own in its Settings.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use gpui::{App, Hsla, Rgba, SharedString};
pub use skew_table::design::Design;
use skew_table::color::{self, Color};

use crate::settings::{BackdropPref, Settings, ThemePref};
use crate::theme::Palette;

/// Skew's theme, as a place in `Design::ALL`.
/// (The tests were written for the look of Classic.)
static THEME: AtomicU8 = AtomicU8::new(if cfg!(test) { 4 } else { 0 });
/// The colour of the wallpaper, or the one chosen in Skew.
static COLOUR: AtomicU32 = AtomicU32::new(0);
/// Whether the explorer has a theme of its own, and whether it has a colour of its own.
static OWN: AtomicBool = AtomicBool::new(false);
static OWN_COLOUR: AtomicBool = AtomicBool::new(false);

/// What `[look]` in Skew's settings says. A line that is missing means Graphite, unless the blocky look was chosen, which only
/// Classic has: as `skew_core::config` reads it.
pub(crate) fn named(design: &str, skin: &str) -> Design {
    match Design::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(design)) {
        Some(d) => d,
        None if design.is_empty() && skin == "pixel" => Design::Classic,
        None => Design::default(),
    }
}

/// Whether either is another one than before.
pub(crate) fn set_theme(design: Design, colour: u32) -> bool {
    let at = Design::ALL.iter().position(|&d| d == design).unwrap_or(0) as u8;
    let other = THEME.swap(at, Ordering::Relaxed) != at;
    COLOUR.swap(colour, Ordering::Relaxed) != colour || other
}

/// Takes over what the explorer's own settings say, and hands the theme's measures to the controls.
pub(crate) fn take(s: &Settings) {
    OWN.store(s.theme != ThemePref::System || s.windows_file_explorer_theme || !s.theme_folder.is_empty(), Ordering::Relaxed);
    OWN_COLOUR.store(rf_win::accent::parse_hex(&s.accent_color).is_some(), Ordering::Relaxed);
    let d = now();
    let k = d.kit();
    rf_ui::tokens::radius::set_theme((!d.classic()).then_some([k.row, k.card, k.panel].map(|r| r as u8)));
    rf_ui::tokens::typography::set_headline(k.letters.filter(|(text, head)| text != head).map(|(_, head)| head));
    rf_ui::icons::set_themed(k.signs);
    rf_settings::set_theme_backdrop(backdrop(d));
}

/// The material a theme brings in place of Mica.
fn backdrop(d: Design) -> Option<BackdropPref> {
    match d {
        Design::Graphite | Design::Daylight => Some(BackdropPref::Solid),
        Design::Clear => Some(BackdropPref::Acrylic),
        Design::Cove | Design::Classic => None,
    }
}
pub(crate) fn has_ground() -> bool {
    backdrop(now()).is_some()
}

/// The theme the explorer wears.
pub(crate) fn now() -> Design {
    if OWN.load(Ordering::Relaxed) { Design::Classic } else { Design::ALL[usize::from(THEME.load(Ordering::Relaxed)) % Design::ALL.len()] }
}

/// The colour the rest of the explorer is to take for the accent: the theme's, where it takes none from outside.
pub(crate) fn colour() -> Option<u32> {
    let d = now();
    (!d.coloured()).then(|| number(table(d, d.dark().unwrap_or(true)).accent))
}

fn table(d: Design, dark: bool) -> color::Palette {
    color::Palette::of(d, dark, of_number(COLOUR.load(Ordering::Relaxed)))
}

fn of_number(c: u32) -> Color {
    let [_, r, g, b] = c.to_be_bytes().map(|v| f32::from(v) / 255.);
    Color { r, g, b, a: 1. }
}
fn number(c: Color) -> u32 {
    [c.r, c.g, c.b].into_iter().fold(0, |n, v| n << 8 | (v.clamp(0., 1.) * 255.).round() as u32)
}
fn hsla(c: Color) -> Hsla {
    Rgba { r: c.r, g: c.g, b: c.b, a: c.a }.into()
}

/// Puts the theme's colours over the explorer's light or dark ones.
pub(crate) fn wear(p: &mut Palette) {
    let d = now();
    if d.classic() {
        return;
    }
    let c = table(d, p.dark);
    let clear = Hsla { a: 0., ..hsla(c.solid) };
    let strong = |h: Hsla, times: f32| Hsla { a: (h.a * times).min(1.), ..h };
    let glow = hsla(c.glow);
    (p.window_bg, p.titlebar_bg, p.sidebar_bg, p.content_bg) = (hsla(c.solid), clear, clear, clear);
    (p.address_bg, p.toolbar_bg, p.bar_bg) = (clear, clear, clear);
    (p.address_bar_bg, p.card_bg, p.custom_card) = (Some(hsla(c.well)), hsla(c.solid), true);
    (p.tile_bg, p.tile_hover) = (hsla(c.card), hsla(c.track));
    (p.border, p.divider) = (hsla(c.line), hsla(c.line));
    (p.text, p.text_secondary, p.text_tertiary) = (hsla(c.text), hsla(c.dim), hsla(c.faint));
    (p.hover, p.pressed) = (glow, strong(glow, 1.7));
    p.selection = match d {
        Design::Graphite => strong(glow, 1.4),
        Design::Clear => hsla(Color::WHITE.alpha(0.18)),
        Design::Cove => hsla(c.accent.alpha(0.20)),
        _ => hsla(c.track),
    };
    p.tab_active = hsla(if d == Design::Clear { c.card } else { c.well });
    p.danger = hsla(c.bad);
    if !OWN_COLOUR.load(Ordering::Relaxed) {
        (p.accent, p.accent_text) = (hsla(c.accent), hsla(c.on_accent));
    }
    p.selection_border = Hsla { a: 0.55, ..p.accent };
}

/// The ground of a window over `material`: whole where the theme or the person wants nothing behind it, else as thin as the theme's
/// glass, or thinner over a material that was chosen in the explorer.
pub(crate) fn ground(p: &mut Palette, material: BackdropPref) {
    let d = now();
    if d.classic() {
        return;
    }
    let c = table(d, p.dark);
    p.window_bg = match material {
        BackdropPref::Solid => hsla(c.solid),
        _ if d.glass() => hsla(c.tint.0.mix(c.tint.1, 0.5)),
        _ => Hsla { a: 0.72, ..hsla(c.solid) },
    };
}

/// The theme's ground without anything behind it.
pub(crate) fn solid(dark: bool) -> Option<Hsla> {
    let d = now();
    (!d.classic()).then(|| hsla(table(d, dark).solid))
}

/// What folders are painted with when nothing else was chosen for them. `None`: as Windows draws them.
pub(crate) fn folders() -> Option<u32> {
    let d = now();
    match d {
        Design::Graphite => Some(0xB4_B4_BA),
        Design::Clear => {
            let c = of_number(COLOUR.load(Ordering::Relaxed));
            Some(number(Color::oklch(0.84, if c.hsl().1 < 0.15 { 0.02 } else { 0.08 }, c.hue())))
        }
        // (the wallpaper's colour itself can be a pale grey: the theme's accent is made from it)
        Design::Cove if OWN_COLOUR.load(Ordering::Relaxed) => Some(crate::theme::accent_base()),
        Design::Cove => Some(number(table(d, crate::settings::effective_dark()).accent)),
        Design::Daylight | Design::Classic => None,
    }
}

/// The typeface of the theme, ready to be written with.
pub(crate) fn letters(cx: &App) -> Option<SharedString> {
    let (text, head) = now().kit().letters?;
    for family in [text, head] {
        static READY: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
        let mut ready = READY.lock().unwrap_or_else(|e| e.into_inner());
        if !ready.contains(&family) {
            let faces = skew_table::letters(family)?.into_iter().map(std::borrow::Cow::Borrowed).collect();
            if let Err(e) = cx.text_system().add_fonts(faces) {
                log::warn!("could not load {family}: {e:#}");
                return None;
            }
            ready.push(family);
        }
    }
    Some(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_is_read_as_skew_reads_it() {
        assert_eq!(named("", ""), Design::Graphite);
        assert_eq!(named("", "glass"), Design::Graphite);
        assert_eq!(named("", "pixel"), Design::Classic);
        assert_eq!(named("graphite", "pixel"), Design::Graphite);
        assert_eq!(named("one of tomorrow", ""), Design::Graphite);
        for (name, d) in [("graphite", Design::Graphite), ("clear", Design::Clear), ("daylight", Design::Daylight), ("cove", Design::Cove), ("classic", Design::Classic)] {
            assert_eq!(named(name, ""), d);
        }
    }

    #[test]
    fn colours_keep_their_numbers() {
        for c in [0x000000, 0xFFFFFF, 0xF2F2F2, 0x4C8DF6, 0x01FE80] {
            assert_eq!(number(of_number(c)), c);
        }
    }
}
