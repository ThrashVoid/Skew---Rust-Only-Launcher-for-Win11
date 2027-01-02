//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use crate::views::voidpad;
use skew_compose::painter::Shared;
use skew_core::config::{Config, HoldKey, Swipe, Tap};
use skew_core::i18n::tr;
use skew_core::rect;
use skew_core::removal::{self, Remove};
use skew_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// Leaves the place of the icon empty.
const NONE: char = '\0';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(skew_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            if let Some(Remove::Perhaps(all)) = st.app(id).map(|a| &a.remove) {
                let ask = if all.is_empty() { tr("{} has no uninstaller").replace("{}", &st.app_name(id)) } else { tr("Which one?").into() };
                let mut v = vec![Some(Item { glyph: QUESTION, label: ask, act: Act::None, bad: false }), None];
                v.extend(all.iter().map(|e| bad(g::DELETE, e.name.trim(), Act::Uninstall(id.clone(), Some(e.clone())))));
                // Then deleting its folder is all there is to it.
                v.extend(search::place(st, id).filter(|_| all.is_empty()).map(|(glyph, label, act)| i(glyph, label, act)));
                v.push(i(g::CLOSE, tr("Cancel"), Act::None));
                return v;
            }
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone(), None)), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Skew"), Act::Open(What::Update)), None];
            }
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::FOLDER, tr("Files"), Act::Files),
                i(g::PICTURE, tr("Pictures and videos"), Act::View),
                i(g::CUT, tr("Video editor"), Act::Video),
                i(g::SPEED, tr("Task Manager"), Act::Tasks),
                i(g::BROOM, tr("Debloat"), Act::Debloat),
                i(g::PICTURE, tr("Wallpaper"), Act::Studio),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut skew_core::config::Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(skew_core::i18n::AUTO, tr("Auto"))];
            v.extend(skew_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Sideways => {
            let now = st.cfg.voidpad.sideways;
            Swipe::ALL.iter().map(|s| choice(voidpad::swipe(*s), *s == now, |c, s| c.voidpad.sideways = s, *s)).collect()
        }
        Menu::Upright => {
            let now = st.cfg.voidpad.upright;
            Swipe::ALL.iter().map(|s| choice(voidpad::swipe(*s), *s == now, |c, s| c.voidpad.upright = s, *s)).collect()
        }
        Menu::Tap => {
            let now = st.cfg.voidpad.tap;
            Tap::ALL.iter().map(|t| choice(voidpad::tap(*t), *t == now, |c, t| c.voidpad.tap = t, *t)).collect()
        }
        Menu::TwoFingers => {
            let now = st.cfg.voidpad.two_fingers;
            Tap::ALL.iter().map(|t| choice(voidpad::tap(*t), *t == now, |c, t| c.voidpad.two_fingers = t, *t)).collect()
        }
        Menu::HoldKey => {
            let now = st.cfg.voidpad.key;
            HoldKey::ALL.iter().map(|k| choice((NONE, k.name()), *k == now, |c, k| c.voidpad.key = k, *k)).collect()
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone()))];
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// One of several, with a tick at the one that is in use.
fn choice<T: Copy + 'static>((glyph, label): (char, &str), on: bool, set: fn(&mut Config, T), to: T) -> Option<Item> {
    Some(Item { glyph: if on { g::CHECK } else { glyph }, label: label.into(), act: Act::Set(std::rc::Rc::new(move |c| set(c, to))), bad: false })
}

/// How high a line is, and the space around all of them.
fn measures(st: &State) -> (f32, f32) {
    if st.pal.design.classic() {
        (ROW, 7.0)
    } else {
        (st.pal.design.kit().row_high - 3.0, 9.0)
    }
}
/// Leaving is no small matter: in the themes it has tiles.
fn tiles(st: &State, m: &Menu) -> bool {
    *m == Menu::Power && !st.pal.design.classic()
}
const TILE: (f32, f32) = (108.0, 112.0);

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if tiles(st, m) {
        return (5.0 * TILE.0 + 4.0 * 8.0 + 28.0, TILE.1 + 28.0);
    }
    let (row, pad) = measures(st);
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 54.0 + 2.0 * pad, v.iter().map(|i| if i.is_some() { row } else { GAP }).sum::<f32>() + 2.0 * pad)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    if tiles(ui.st, m) {
        let a = ui.p.area().inset(14.0, 14.0);
        let round = c.design.kit().card;
        for (i, r) in items(ui.st, ui.ctx.monitor, m).into_iter().flatten().zip(a.columns(5, 8.0)) {
            ui.p.fill(r, round, c.card);
            ui.p.icon(i.glyph, rect(r.x + 14.0, r.y + 14.0, 22.0, 22.0), 21.0, c.text);
            ui.text(&i.label, rect(r.x + 14.0, r.bottom() - 36.0, r.w - 20.0, 22.0), 13.5, 600, c.text);
            ui.spot(r, &i.label, round, i.act);
        }
        return;
    }
    let (row, pad) = measures(ui.st);
    let round = if c.design.classic() { 11.0 } else { c.design.kit().row.min(row / 2.0) };
    let mut a = ui.p.area().inset(pad, pad);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(row);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, round, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
