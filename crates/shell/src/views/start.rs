//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use skew_core::i18n::tr;
use skew_core::{rect, Rect};
use skew_platform::apps::App;
use std::collections::HashSet;

const PAD: f32 = 18.0;
const TILE: f32 = 92.0;
/// How wide an app is, with six of them in 640.
const WIDTH: f32 = (640.0 - 2.0 * PAD) / 6.0;
/// The search field and the row below it. Both stay where they are when typing turns Start into the results.
const FIELD: f32 = 48.0;
const FOOT: f32 = 40.0;
const BELOW: f32 = 12.0 + FIELD + 10.0 + FOOT;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;
/// The compact one: how wide it is, its icons without names, and an app in a line of its own.
const NARROW: f32 = 384.0;
const PINS: usize = 6;
const PIN: f32 = 58.0;
const SLIM: f32 = 40.0;

/// How apps are laid out: so many next to each other, this high.
fn grid(st: &State) -> (usize, f32) {
    if st.cfg.search.compact {
        (1, SLIM)
    } else {
        (st.cfg.search.columns, TILE)
    }
}
fn pin_grid(st: &State) -> (usize, f32) {
    if st.cfg.search.compact {
        (PINS, PIN)
    } else {
        (st.cfg.search.columns, TILE)
    }
}

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    let pins = st.cfg.bar.start_pins.as_deref().unwrap_or(st.pins());
    pins.iter().filter(|p| st.startable(p) && !st.cfg.search.hidden.contains(p)).cloned().collect()
}
/// What is listed below the pins, each with its title: the apps and the games. Hidden apps and extras stand among them
/// if they are wanted, because at the end of a long list nobody would find them.
pub(super) fn listed(st: &State, always: bool) -> Vec<(&'static str, Vec<&App>)> {
    let s = &st.cfg.search;
    // Whoever asks for all apps wants to see them, also without the usual list.
    if !s.all_apps && !s.everything && !always {
        return vec![];
    }
    let (mut apps, mut games) = (vec![], vec![]);
    let names: HashSet<&str> = st.apps.iter().filter(|a| !a.extra).map(|a| a.name.as_str()).collect();
    for a in &st.apps {
        // The same name twice says nothing, as in the search.
        let more = s.hidden.contains(&a.id) || a.extra && !names.contains(a.name.as_str());
        if (a.extra || more) && !(s.everything && more) {
            continue;
        }
        if a.id.starts_with("steam:") {
            games.push(a);
        } else {
            apps.push(a);
        }
    }
    [(tr("All apps"), apps), (tr("Games"), games)].into_iter().filter(|s| !s.1.is_empty()).collect()
}
/// What Skew itself brings along, in rows of its own: nobody should have to know what to search for.
/// Settings and the store have their places at the bottom already.
fn own(st: &State) -> Vec<(char, &'static str, Act)> {
    if !st.cfg.search.tools {
        return vec![];
    }
    vec![
        (g::FOLDER, tr("Files"), Act::Files),
        (g::CUT, tr("Video editor"), Act::Video),
        (g::SPEED, tr("Task Manager"), Act::Tasks),
        (g::BROOM, tr("Debloat"), Act::Debloat),
        (g::PICTURE, tr("Wallpaper"), Act::Studio),
    ]
}
fn listed_height(st: &State) -> f32 {
    let (cols, high) = grid(st);
    let part = |n: usize| 34.0 + n.div_ceil(cols) as f32 * high;
    let own = own(st).len();
    let mine = if own > 0 { part(own) } else { 0.0 };
    mine + listed(st, false).iter().map(|s| part(s.1.len())).sum::<f32>()
}
/// The recent files with their heading, or nothing.
fn recent_height(st: &State) -> f32 {
    match recent(st) {
        0 => 0.0,
        n => 34.0 + n.div_ceil(recent_cols(st)) as f32 * 48.0,
    }
}
fn recent_cols(st: &State) -> usize {
    if st.cfg.search.compact {
        1
    } else {
        2
    }
}
pub(super) fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

/// Room for as many apps next to each other as were asked for.
fn wide(st: &State, ctx: Ctx) -> f32 {
    (2.0 * PAD + st.cfg.search.columns as f32 * WIDTH).max(NARROW).min(ctx.w - 24.0)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if !st.pal.design.classic() {
        return super::begin::size(st, ctx);
    }
    let compact = st.cfg.search.compact;
    if searching(st) && compact {
        // As high for one result as for many, or the field would jump about while typing.
        return (NARROW, (PAD + ROWS as f32 * ROW + BELOW + PAD).min(ctx.h - 24.0));
    }
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + list + BELOW + PAD);
    }
    let (cols, high) = pin_grid(st);
    let pins = pinned(st).len().div_ceil(cols).clamp(1, 3) as f32;
    // Pins, recent files and the beginning of all apps, so that it is clear there is more below.
    let apps = listed_height(st).min(34.0 + if compact { 6.5 * SLIM } else { 2.4 * TILE });
    let list = pins * high + recent_height(st) + apps;
    (if compact { NARROW } else { wide(st, ctx) }, (PAD + list + BELOW + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    if !ui.c.design.classic() {
        return super::begin::draw(ui);
    }
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let field = a.cut_top(FIELD);
    a.cut_top(12.0);
    let mut foot = a.cut_bottom(FOOT);
    a.cut_bottom(10.0);
    ui.field(field, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    if searching(st) {
        return results(ui, a, foot);
    }
    let (cols, high) = pin_grid(st);
    let list = pinned(st).len().div_ceil(cols).max(1) as f32 * high + recent_height(st) + listed_height(st);
    ui.out.body = Some((a, list));

    let me = foot.cut_left(260.0f32.min(foot.w - 4.0 * 40.0));
    let pic = rect(me.x + 4.0, me.cy() - 16.0, 34.0, 32.0);
    ui.me(pic);
    ui.text(st.name(), rect(pic.right() + 10.0, me.y, me.w - 52.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Your profile"), 16.0, Act::Open(What::Settings(Page::General)));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
        (g::STORE, tr("Store"), Act::Open(What::Market)),
    ] {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    ui.spot(q, &name, 16.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    ui.picture(&icon_of(ui.st, id), rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0));
    ui.center(&name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, ui.c.text);
}

pub(super) fn icon_of(st: &State, id: &str) -> IconRef {
    IconRef::App(st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str()).into())
}
/// One line of the compact list: a picture and a name.
fn side_picture(q: Rect) -> Rect {
    rect(q.x + 8.0, q.cy() - 13.0, 26.0, 26.0)
}
fn line(ui: &mut Ui, q: Rect, name: &str) {
    ui.text(name, rect(q.x + 46.0, q.y, q.w - 54.0, q.h), 13.0, 400, ui.c.text);
}
fn app(ui: &mut Ui, r: Rect, id: &str, compact: bool) {
    if !compact {
        return tile(ui, r, id);
    }
    let name = ui.st.app_name(id);
    let q = r.inset(0.0, 1.0);
    ui.spot(q, &name, 12.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    line(ui, q, &name);
    ui.picture(&icon_of(ui.st, id), side_picture(q));
}
/// An app of which only the picture is shown. Its name comes when the pointer rests on it.
fn pin(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.center(PIN - 6.0, PIN - 6.0);
    let s = ui.spot(q, &name, 14.0, Act::Launch(id.into()));
    s.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    s.tip = Some(name);
    ui.picture(&icon_of(ui.st, id), q.center(34.0, 34.0));
}

pub fn body(ui: &mut Ui) {
    if !ui.c.design.classic() {
        return super::begin::body(ui);
    }
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let compact = st.cfg.search.compact;
    let (cols, high) = pin_grid(st);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(high).inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    for row in pins.chunks(cols) {
        for (id, r) in row.iter().zip(a.cut_top(high).columns(cols, 0.0)) {
            if compact {
                pin(ui, r, id);
            } else {
                tile(ui, r, id);
            }
        }
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(recent_cols(st)) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(48.0).columns(recent_cols(st), 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    let mine = own(st);
    if !mine.is_empty() {
        ui.text(skew_core::APP, a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    let (cols, high) = grid(st);
    for row in mine.chunks(cols) {
        for ((glyph, name, act), r) in row.iter().zip(a.cut_top(high).columns(cols, 0.0)) {
            if compact {
                let q = r.inset(0.0, 1.0);
                ui.spot(q, name, 12.0, act.clone());
                ui.p.fill(side_picture(q), 8.0, c.accent.alpha(0.2));
                ui.p.icon(*glyph, side_picture(q), 14.0, c.accent);
                line(ui, q, name);
                continue;
            }
            let q = r.inset(4.0, 3.0);
            ui.spot(q, name, 16.0, act.clone());
            let pic = rect(q.cx() - 20.0, q.y + 12.0, 40.0, 40.0);
            ui.p.fill(pic, 13.0, c.accent.alpha(0.2));
            ui.p.icon(*glyph, pic, 20.0, c.accent);
            ui.center(name, rect(q.x + 5.0, q.bottom() - 28.0, q.w - 10.0, 20.0), 12.0, 400, c.text);
        }
    }
    // The list takes a moment after the start.
    for (title, apps) in listed(st, false) {
        let head = a.cut_top(34.0).inset(6.0, 0.0);
        ui.text(title, head, 13.0, 600, c.dim);
        ui.right(&apps.len().to_string(), head, 12.0, 400, c.faint);
        for row in apps.chunks(cols) {
            for (one, r) in row.iter().zip(a.cut_top(high).columns(cols, 0.0)) {
                app(ui, r, &one.id, compact);
            }
        }
    }
}

pub(super) fn results(ui: &mut Ui, mut a: Rect, foot: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = rect(foot.x + 6.0, foot.cy() - 10.0, foot.w - 6.0, 20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        if foot.w < w + 7.0 + ui.p.measure(what, 11.5, 400) {
            break;
        }
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    // What else can be done is in the menu of the right button too, where there is no room for the card.
    let mut side = None;
    if !st.cfg.search.compact || !c.design.classic() {
        side = Some(a.cut_right(a.w * 0.4));
        a.cut_right(14.0);
    }
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        if a.h < ROW - 1.0 {
            break;
        }
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            if c.design.classic() {
                ui.out.ring = Some((q, 13.0));
            } else {
                ui.p.fill(q, c.design.kit().row, c.raised);
            }
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let (Some(h), Some(mut side)) = (st.results.get(st.selected), side) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_apps_are_all_apps() {
        let mut st = State::new(Default::default(), skew_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let app = |id: &str, name: &str, extra| App { id: id.into(), name: name.into(), extra, ..Default::default() };
        st.apps = vec![app("a", "Alpha", false), app("b", "Alpha", true), app("c", "Beta Help", true), app("d", "Gamma", false), app("steam:1", "Quest", false)];
        st.cfg.search.hidden = vec!["d".into()];
        let ids = |st: &State| listed(st, false).iter().flat_map(|s| s.1.iter().map(|a| a.id.clone())).collect::<Vec<_>>();
        assert_eq!(ids(&st), ["a", "steam:1"]);
        st.cfg.search.everything = true;
        assert_eq!(ids(&st), ["a", "c", "d", "steam:1"]);
        // Also when the list is off otherwise, or the switch would seem to do nothing.
        st.cfg.search.all_apps = false;
        assert_eq!(ids(&st), ["a", "c", "d", "steam:1"]);
        st.cfg.search.everything = false;
        assert!(ids(&st).is_empty());
    }
}
