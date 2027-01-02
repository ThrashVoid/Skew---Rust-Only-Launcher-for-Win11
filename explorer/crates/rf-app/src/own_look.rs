//! What Skew Files adds to its look: ready-made looks, how round the corners are, the folders' colour, and a blurred background
//! picture.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui::prelude::*;
use gpui::{AnyElement, App, Global, Hsla, RenderImage, div, px, rgb};
use rf_settings::{BackdropPref, Corners, FOLDERS_FOLLOW_ACCENT, MenuMaterial, ThemePref};
use rf_ui::{IconName as L, h_flex};
use rf_win::thumbs::Bgra;

use crate::settings::{self, Settings};
use crate::t;
use crate::theme::Palette;

// ------------------------------------------------------------------------------------------------------------ ready-made looks

/// A ready-made look: every field it names, so one look leaves nothing of the one before it.
struct Look {
    name: &'static str,
    theme: ThemePref,
    backdrop: BackdropPref,
    menus: MenuMaterial,
    tint: Option<u32>,
    corners: Corners,
    folders: Option<u32>,
    /// The accent colour on the selected tab, the address bar and the command bar.
    accent_top: bool,
    selection: u8,
    striped: bool,
    compact: bool,
}

const SKEW: Look = Look {
    name: "Skew",
    theme: ThemePref::System,
    backdrop: BackdropPref::Mica,
    menus: MenuMaterial::Automatic,
    tint: None,
    corners: Corners::Round,
    folders: None,
    accent_top: false,
    selection: 0,
    striped: false,
    compact: false,
};

const LOOKS: [Look; 6] = [
    SKEW,
    Look { name: "Cam", backdrop: BackdropPref::Glass, folders: Some(FOLDERS_FOLLOW_ACCENT), selection: 20, ..SKEW },
    Look { name: "Gece yarısı", theme: ThemePref::Black, backdrop: BackdropPref::Solid, corners: Corners::Small, folders: Some(0x5B7CFA), selection: 35, ..SKEW },
    Look { name: "Kâğıt", theme: ThemePref::Light, backdrop: BackdropPref::Solid, tint: Some(0xC9A26B), corners: Corners::Small, folders: Some(0xB98B5E), striped: true, ..SKEW },
    Look { name: "Renkli", backdrop: BackdropPref::MicaAlt, folders: Some(FOLDERS_FOLLOW_ACCENT), accent_top: true, selection: 35, ..SKEW },
    Look { name: "Sık", backdrop: BackdropPref::Solid, corners: Corners::Square, compact: true, ..SKEW },
];

/// The fields a look sets (a pick says nothing of them: the card's own text does).
const FIELDS: [&str; 14] = [
    "theme", "backdrop", "menu_material", "tint", "corners", "folder_color", "accent_active_tab", "accent_address_bar", "accent_commandbar",
    "selection_accent", "alternating_rows", "compact_window", "compact_items", "compact_menus",
];

impl Look {
    fn apply(&self, s: &mut Settings) {
        s.theme = self.theme;
        s.backdrop = self.backdrop;
        s.menu_material = self.menus;
        s.tint = self.tint;
        s.corners = self.corners;
        s.folder_color = self.folders;
        s.accent_active_tab = self.accent_top;
        s.accent_address_bar = self.accent_top;
        s.accent_commandbar = self.accent_top;
        s.selection_accent = self.selection;
        s.alternating_rows = self.striped;
        s.compact_window = self.compact;
        s.compact_items = self.compact;
        s.compact_menus = self.compact;
    }

    fn is_on(&self, s: &Settings) -> bool {
        let mut with = s.clone();
        self.apply(&mut with);
        with.theme == s.theme
            && with.backdrop == s.backdrop
            && with.menu_material == s.menu_material
            && with.tint == s.tint
            && with.corners == s.corners
            && with.folder_color == s.folder_color
            && [with.accent_active_tab, with.accent_address_bar, with.accent_commandbar] == [s.accent_active_tab, s.accent_address_bar, s.accent_commandbar]
            && with.selection_accent == s.selection_accent
            && with.alternating_rows == s.alternating_rows
            && [with.compact_window, with.compact_items, with.compact_menus] == [s.compact_window, s.compact_items, s.compact_menus]
    }
}

/// The cards of the ready-made looks. None is marked once the user has changed something by hand.
pub(crate) fn looks_card(p: &Palette, s: &Settings) -> AnyElement {
    let now = LOOKS.iter().position(|l| l.is_on(s)).unwrap_or(LOOKS.len());
    let options = LOOKS.iter().enumerate().map(|(i, l)| (i, if i == 0 { l.name.to_string() } else { crate::i18n::t(l.name).to_string() })).collect();
    crate::settings_view::shell(p)
        .child(crate::settings_view::card_body(
            p,
            L::Sparkles,
            t!("Hazır görünümler").into(),
            Some(t!("Tema, pencere arka planı, köşeler, renkler ve sıklık tek tıkla değişir. Sonra her birini ayrı ayrı değiştirebilirsiniz.").into()),
            None,
        ))
        .child(crate::settings_cards::pick_cards("looks", p, now, options, look_preview, true, FIELDS.to_vec(), |s, i| LOOKS[i].apply(s)))
        .into_any_element()
}

/// A small window of the look: its strip of tabs, its sidebar, and three folders.
fn look_preview(p: &Palette, _: crate::settings_cards::View, i: usize) -> AnyElement {
    let look = &LOOKS[i];
    let dark = match look.theme {
        ThemePref::System => p.dark,
        ThemePref::Light => false,
        ThemePref::Dark | ThemePref::Black => true,
    };
    let mut back: Hsla = rgb(match (look.theme, dark) {
        (ThemePref::Black, _) => 0x000000,
        (_, true) => 0x262626,
        _ => 0xEDEDED,
    })
    .into();
    if look.theme == ThemePref::System && let Some(ground) = crate::design::solid(p.dark) {
        back = ground;
    }
    if let Some(tint) = look.tint {
        back = back.blend(Hsla::from(rgb(tint)).opacity(0.25));
    }
    if look.backdrop == BackdropPref::Glass {
        back = back.blend(p.accent.opacity(0.22));
    }
    let ink: Hsla = rgb(if dark { 0xFFFFFF } else { 0x1A1A1A }).into();
    let top = if look.accent_top { p.accent.opacity(0.55) } else { ink.opacity(0.14) };
    let r = px(7. * look.corners.scale());
    let folder: Hsla = match look.folders {
        None => rgb(crate::design::folders().unwrap_or(0xF7C64B)).into(),
        Some(FOLDERS_FOLLOW_ACCENT) => p.accent,
        Some(c) => rgb(c).into(),
    };
    let row = px(if look.compact { 5. } else { 8. });
    let line = |on: bool| div().h(px(3.)).w_full().rounded(r).bg(if on { p.accent } else { ink.opacity(0.35) });
    div()
        .size_full()
        .overflow_hidden()
        .rounded(r)
        .border_1()
        .border_color(p.border)
        .bg(back)
        .p(px(5.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().h(px(7.)).w(px(34.)).flex_shrink_0().rounded(r).bg(top))
        .child(
            h_flex()
                .flex_1()
                .min_h_0()
                .items_start()
                .gap(px(5.))
                .child(div().w(px(22.)).flex_shrink_0().flex().flex_col().gap(row / 2.).child(line(true)).child(line(false)).child(line(false)).when(look.compact, |d| d.child(line(false))))
                .child(h_flex().flex_1().h_full().p(px(4.)).gap(px(5.)).items_center().rounded(r).bg(ink.opacity(if dark { 0.07 } else { 0.05 })).children((0..3).map(|_| {
                    div().flex_1().h(px(12.)).rounded(px(3. * look.corners.scale())).bg(folder)
                }))),
        )
        .into_any_element()
}

// --------------------------------------------------------------------------------------------------------------------- corners

pub(crate) fn corners_card(p: &Palette, s: &Settings) -> AnyElement {
    crate::settings_view::card(
        p,
        L::Square,
        t!("Köşelerin yuvarlaklığı"),
        Some(t!("Düğmelerin, sekmelerin, satırların ve kartların köşeleri")),
        crate::settings_view::dropdown(
            "corners",
            p,
            s.corners,
            vec![(Corners::Round, t!("Yuvarlak").to_string()), (Corners::Small, t!("Az yuvarlak").to_string()), (Corners::Square, t!("Keskin").to_string())],
            |s, v| s.corners = v,
        ),
    )
}

// --------------------------------------------------------------------------------------------------------------- folder colour

const FOLDER_COLOURS: [u32; 8] = [0x4C8DF6, 0x7B61FF, 0xE255A1, 0xE5484D, 0xF2792B, 0x3DA35D, 0x17A2A2, 0x7C8591];

pub(crate) fn folders_card(p: &Palette, s: &Settings) -> AnyElement {
    let now = s.folder_color;
    let word = |id: &'static str, label: &str, value: Option<u32>| {
        let pp = *p;
        div()
            .id(id)
            .px_3()
            .py_1()
            .rounded(crate::theme::radius_sm())
            .border_1()
            .border_color(if now == value { p.accent } else { p.border })
            .text_sm()
            .cursor_pointer()
            .hover(move |d| d.bg(pp.pressed))
            .child(label.to_string())
            .on_click(move |_, _, cx| settings::update(cx, |s| s.folder_color = value))
    };
    let dots = FOLDER_COLOURS.iter().enumerate().map(|(i, &c)| {
        div()
            .id(("folder-colour", i))
            .p(px(2.))
            .rounded_full()
            .border_1()
            .border_color(if now == Some(c) { p.accent } else { gpui::transparent_black() })
            .cursor_pointer()
            .child(div().size(px(18.)).rounded_full().bg(rgb(c)))
            .on_click(move |_, _, cx| settings::update(cx, |s| s.folder_color = Some(c)))
    });
    crate::settings_view::card(
        p,
        L::Folder,
        t!("Klasör rengi"),
        Some(t!("Windows'un sarı klasörleri bu renkte çizilir. Simge paketleri değişmez.")),
        h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(word("folder-colour-none", t!("Varsayılan"), None))
            .child(word("folder-colour-accent", t!("Vurgu rengi"), Some(FOLDERS_FOLLOW_ACCENT)))
            .children(dots)
            .into_any_element(),
    )
}

const PLAIN: u32 = u32::MAX;
/// The colour the workers paint folders with (`PLAIN`: as Windows draws them).
static FOLDERS: AtomicU32 = AtomicU32::new(PLAIN);

/// Takes the folder colour over from the settings; whether the pictures made so far are out of date.
pub(crate) fn take_folder_colour(s: &Settings) -> bool {
    let colour = match s.folder_color {
        None => crate::design::folders().unwrap_or(PLAIN),
        Some(FOLDERS_FOLLOW_ACCENT) => crate::theme::accent_base(),
        Some(c) => c & 0xFF_FFFF,
    };
    FOLDERS.swap(colour, Ordering::Relaxed) != colour
}

/// Asks for the folders' pictures again when their colour, or the accent they follow, is another one now.
pub(crate) fn follow_folder_colour(cx: &mut App) {
    if take_folder_colour(&cx.global::<Settings>().clone()) {
        crate::image_cache::clear_for_pack_change(cx);
    }
}

/// A folder's picture in the chosen colour (on a worker's thread).
pub(crate) fn coloured(b: Arc<Bgra>) -> Arc<Bgra> {
    let colour = FOLDERS.load(Ordering::Relaxed);
    if colour == PLAIN {
        return b;
    }
    let mut b = Arc::unwrap_or_clone(b);
    paint(&mut b.data, colour);
    Arc::new(b)
}

/// Turns the yellow of a folder into `colour`, light and shade kept. Everything that is not that yellow stays: what looks out of the
/// folder, and the marks on it.
fn paint(bgra: &mut [u8], colour: u32) {
    let [_, r, g, b] = colour.to_be_bytes().map(f32::from);
    for px in bgra.chunks_exact_mut(4) {
        let [pb, pg, pr] = [px[0], px[1], px[2]].map(f32::from);
        // (a folder's yellow has more red than green and more green than blue)
        if px[3] == 0 || pr < pg || pg <= pb {
            continue;
        }
        let share = (pr - pb) / pr.max(1.);
        // where between red (0) and yellow (1) it lies: a folder's is 0.6 to 0.9
        let hue = (pg - pb) / (pr - pb);
        if share < 0.12 || !(0.5..0.95).contains(&hue) {
            continue;
        }
        // full yellow becomes the colour itself, its pale lights the colour mixed with white, its shades the colour darker
        let mix = (share / 0.6).min(1.);
        let light = pr / 255.;
        for (out, c) in [(2, r), (1, g), (0, b)] {
            px[out] = ((255. + (c - 255.) * mix) * light).round().clamp(0., 255.) as u8;
        }
    }
}

// ----------------------------------------------------------------------------------------------------------- background picture

/// The background picture, blurred: made once for a picture and a strength, small, since it has no detail left.
#[derive(Default)]
struct Blurred {
    of: Option<(PathBuf, u8)>,
    image: Option<Arc<RenderImage>>,
}

impl Global for Blurred {}

/// The blurred picture, or nothing while it is being made.
pub(crate) fn blurred(path: &Path, strength: u8, cx: &mut App) -> Option<Arc<RenderImage>> {
    if cx.try_global::<Blurred>().is_none() {
        cx.set_global(Blurred::default());
    }
    let of = (path.to_path_buf(), strength);
    if cx.global::<Blurred>().of.as_ref() == Some(&of) {
        return cx.global::<Blurred>().image.clone();
    }
    cx.set_global(Blurred { of: Some(of.clone()), image: None });
    let path = path.to_path_buf();
    let work = cx.background_spawn(async move { blur(&path, strength) });
    cx.spawn(async move |cx| {
        let image = work.await;
        cx.update(|cx| {
            if cx.global::<Blurred>().of.as_ref() == Some(&of) {
                cx.set_global(Blurred { of: Some(of), image });
                cx.refresh_windows();
            }
        });
    })
    .detach();
    None
}

fn blur(path: &Path, strength: u8) -> Option<Arc<RenderImage>> {
    let picture = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let small = picture.thumbnail(640, 640).to_rgba8();
    let mut out = image::imageops::fast_blur(&small, f32::from(strength.clamp(1, 100)) / 5.);
    for px in out.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let (w, h) = out.dimensions();
    crate::image_cache::to_render_image(&Bgra { width: w, height: h, data: out.into_raw() })
}

pub(crate) fn blur_choice(p: &Palette, now: u8) -> AnyElement {
    crate::settings_view::dropdown(
        "bg-blur",
        p,
        now,
        vec![(0u8, t!("Yok").to_string()), (15, t!("Az").to_string()), (40, crate::i18n::tx("Orta", "Medium").to_string()), (100, t!("Çok").to_string())],
        |s, v| s.background_blur = v,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_on_once_it_is_applied_and_skews_own_is_the_default() {
        assert!(LOOKS[0].is_on(&Settings::default()));
        for (i, look) in LOOKS.iter().enumerate() {
            let mut s = Settings::default();
            LOOKS[(i + 1) % LOOKS.len()].apply(&mut s);
            look.apply(&mut s);
            assert_eq!(LOOKS.iter().position(|l| l.is_on(&s)), Some(i), "{}", look.name);
        }
    }

    #[test]
    fn only_the_folders_yellow_is_painted() {
        // the front, the back, a white line, a blue mark, a red, and a pixel that is not there
        let mut px = [117, 217, 255, 255, 44, 167, 231, 255, 255, 255, 255, 255, 230, 120, 20, 255, 40, 40, 220, 255, 117, 217, 255, 0];
        let before = px;
        paint(&mut px, 0x4C8DF6);
        assert!(px[0] > px[1] && px[1] > px[2], "blue now: {:?}", &px[..4]);
        assert!(px[4] > px[6] && px[4] < px[0], "and the back darker: {:?}", &px[4..8]);
        assert_eq!(px[8..], before[8..]);
        assert_eq!(px[3], 255);
    }
}
