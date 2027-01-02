//! The dock of the themes. In Classic every island is a piece of glass of its own, see `bar`; here they lie on plates that
//! several of them share, and each theme has its own way to show apps and the clock.
use super::bar::{battery_glyph, degrees, net_glyph, percent, volume_glyph, Flow};
use crate::state::*;
use crate::ui::*;
use skew_compose::painter::Shared;
use skew_core::config::{Beside, Island, Marks};
use skew_core::date::{minutes, Date};
use skew_core::design::Design;
use skew_core::i18n::{plural, tr, weekday_short};
use skew_core::rect;
use skew_core::tasks::Task;

/// The measures of the bar, in any theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dims {
    /// An island, and the pill.
    pub h: f32,
    pub pill: f32,
    /// One app and its picture, and the space at the ends of them.
    pub slot: f32,
    pub icon: f32,
    pub pad: f32,
    /// Between two islands, and from the edge of the screen.
    pub gap: f32,
    pub margin: f32,
}
impl Dims {
    pub fn of(st: &State) -> Dims {
        let (bar, design) = (&st.cfg.bar, st.cfg.look.design);
        if design.classic() {
            return Dims { h: super::bar::H, pill: super::bar::PILL_H, slot: super::bar::SLOT, icon: bar.icon_size, pad: 5.0, gap: bar.gap.gap(), margin: bar.distance.margin() };
        }
        let k = design.kit();
        // The size that was chosen counts for the whole dock, and distances count in proportion.
        let f = grown(bar.icon_size);
        let icon = (k.icon * f).round();
        let h = (k.dock * f).round();
        let room = |r: skew_core::config::Room| r.margin() / skew_core::config::Room::Normal.margin();
        Dims {
            h,
            pill: h,
            slot: (k.slot * f).round(),
            icon,
            pad: (k.pad * f).round(),
            gap: if design == Design::Clear { (8.0 * room(bar.gap)).clamp(4.0, 20.0) } else { 0.0 },
            margin: (k.edge * room(bar.distance).clamp(0.4, 1.8)).round(),
        }
    }
}

/// How large the dock is for a setting that stands in the middle at 26: from 24 to about 50 high.
fn grown(size: f32) -> f32 {
    let by = size - 26.0;
    (1.0 + by * if by < 0.0 { 0.03 } else { 0.07 }).clamp(0.7, 1.42)
}

/// How round the plates of a theme are.
pub fn round(st: &State) -> f32 {
    let k = st.cfg.look.design.kit();
    Dims::of(st).h * k.dock_round / k.dock
}

/// The piece of Clear that holds only the button of Start.
pub fn start_piece(st: &State) -> Option<f32> {
    (st.cfg.look.design == Design::Clear).then(|| Dims::of(st).h)
}

/// The title of the app in front stands next to its sign, if it has one and there is room.
fn named(st: &State, sh: &Shared, t: &Task) -> Option<(String, f32)> {
    if st.cfg.look.design != Design::Graphite || !t.windows.contains(&st.active) {
        return None;
    }
    let title = st.wins.iter().find(|w| w.hwnd == st.active).map(|w| w.title.trim()).filter(|t| !t.is_empty());
    let name = title.map_or_else(|| st.app_name(&t.id), |t| t.to_string());
    let w = (sh.measure(&name, 13.5, 600, None).0.ceil() + 1.0).min(190.0);
    Some((name, w))
}
/// How large the sign of an app is next to the live picture of its window, and what is between them.
const SIGN: f32 = 14.0;
const BY: f32 = 4.0;
fn shot(d: Dims) -> (f32, f32) {
    ((d.icon * 1.45).round(), d.icon)
}
/// What a live picture takes more than the sign alone.
fn wider(d: Dims) -> f32 {
    (shot(d).0 + BY + SIGN + 11.0 - d.slot).max(0.0)
}
/// In Daylight the open windows stand in the dock as live pictures, from the left for as long as there is room. One that is
/// minimised has none, so the dock tells what is on the desktop.
fn previews(st: &State, ctx: Ctx, tasks: &[Task]) -> Vec<Option<isize>> {
    let d = Dims::of(st);
    let on = st.cfg.look.design == Design::Daylight && st.cfg.bar.previews && !st.laptop.light;
    // The rest of the dock and some of the desktop beside it.
    let mut room = if on { ctx.w * 0.72 - 330.0 - (tasks.len() + 1) as f32 * d.slot } else { 0.0 };
    let window = |t: &Task| {
        let open = |h: &isize| st.wins.iter().any(|w| w.hwnd == *h && !w.minimized);
        if t.windows.contains(&st.active) && open(&st.active) {
            return Some(st.active);
        }
        // The list of windows goes from front to back.
        st.wins.iter().find(|w| !w.minimized && t.windows.contains(&w.hwnd)).map(|w| w.hwnd)
    };
    tasks
        .iter()
        .map(|t| {
            let w = window(t).filter(|_| room >= wider(d))?;
            room -= wider(d);
            Some(w)
        })
        .collect()
}
/// How much wider the apps are than their slots.
pub fn extra(st: &State, sh: &Shared, ctx: Ctx, tasks: &[Task]) -> f32 {
    let d = Dims::of(st);
    let start = start_piece(st).map_or(0.0, |w| w + d.gap - d.slot) + if st.cfg.look.design == Design::Daylight { 16.0 } else { 0.0 };
    start
        + d.pad * 2.0
        + tasks.iter().filter_map(|t| named(st, sh, t)).map(|(_, w)| w + 28.0 + d.icon + 8.0 + 4.0 - d.slot).fold(0.0, f32::max)
        + previews(st, ctx, tasks).iter().flatten().count() as f32 * wider(d)
}

/// A thin line between two parts of the dock.
fn divider(f: &mut Flow, before: f32, after: f32) {
    let c = f.c;
    f.gap(before);
    let high = (f.h * 0.37).round();
    f.add(1.0, |ui, r| ui.p.fill(r.center(1.0, high), 0.0, if c.design == Design::Graphite { c.track } else { c.line }));
    f.gap(after);
}

pub(super) fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let (c, d, sh) = (f.c, Dims::of(st), f.sh);
    let design = c.design;
    let (mark, button) = match design {
        Design::Clear => ((d.h * 0.46).round(), d.h),
        Design::Daylight => (d.icon, d.slot),
        Design::Cove => ((d.h * 0.46).round(), d.slot),
        _ => ((d.h * 0.36).round(), d.slot - 2.0),
    };
    if design != Design::Clear {
        f.gap(d.pad);
    }
    f.add(button, |ui, r| {
        let a = if design == Design::Clear { r } else { r.center(button.min(r.w), (d.h - 8.0).min(r.h)) };
        ui.out.sprites.push(Sprite { key: super::bar::START.into(), r: a.center(mark, mark), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), a.h / 2.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(super::bar::START.into());
    });
    if design == Design::Clear {
        f.gap(d.gap + d.pad);
    }
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    for (t, live) in tasks[..n].iter().zip(previews(st, ctx, &tasks)) {
        let front = t.windows.contains(&st.active);
        let title = named(st, sh, t);
        let w = title.as_ref().map_or(if live.is_some() { d.slot + wider(d) } else { d.slot }, |(_, w)| w + 28.0 + d.icon + 8.0 + 4.0);
        f.add(w, |ui, r| {
            let name = st.app_name(&t.id);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows")) };
            let place = if design == Design::Graphite { r.center(r.w - 2.0, d.h - 8.0) } else { r.center(r.w - 2.0, (d.h - 4.0).min(d.icon + 6.0)) };
            let round = if design == Design::Graphite { place.h / 2.0 } else { place.h * 0.34 };
            let s = ui.spot(place, &format!("{name}{open}"), round, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            if design != Design::Graphite {
                s.glow = None;
            }
            let tone = if front {
                Tone::Front
            } else if t.windows.is_empty() {
                Tone::Shut
            } else {
                Tone::Open
            };
            let up = if front && design == Design::Cove { 4.0 } else { 0.0 };
            let pic = live.map(|h| (h, rect(r.x + 5.0, r.cy() - shot(d).1 / 2.0, shot(d).0, shot(d).1)));
            if let Some((h, at)) = pic {
                let round = (at.h * 0.24).round();
                if front {
                    ui.out.sprites.push(Sprite { key: "front:".into(), r: at.inset(-3.0, -3.0), draw: Drawn::Plate(c.text, round + 3.0, 2.0), magnify: false });
                }
                ui.out.sprites.push(Sprite { key: format!("live:{}", t.id), r: at.inset(-1.0, -1.0), draw: Drawn::Plate(c.track, round + 1.0, 0.0), magnify: false });
                ui.out.thumbs.push((h, at));
                ui.out.round = Some(round);
            }
            let icon = match &title {
                _ if pic.is_some() => pic.map(|(_, a)| rect(a.right() + BY, a.bottom() - SIGN, SIGN, SIGN)).unwrap_or(r),
                Some(_) => rect(place.x + 13.0, r.cy() - d.icon / 2.0, d.icon, d.icon),
                None => r.center(d.icon, d.icon).offset(0.0, -up),
            };
            if front && design == Design::Graphite {
                ui.out.sprites.push(Sprite { key: "front:".into(), r: place, draw: Drawn::Dot(c.accent), magnify: false });
            }
            if let Some(made) = tile(st, &t.id, tone) {
                let id = &t.id;
                ui.out.sprites.push(Sprite { key: id.clone(), r: icon, draw: Drawn::Tile(made), magnify: true });
            }
            if let Some((name, w)) = title {
                let at = rect(icon.right() + 9.0, r.cy() - 10.0, w, 20.0);
                ui.out.sprites.push(Sprite { key: "title:".into(), r: at, draw: Drawn::Words(name, c.on_accent), magnify: false });
            }
            let marks = if alert && st.cfg.bar.marks == Marks::Hidden { Marks::Dots } else { st.cfg.bar.marks };
            // In Graphite a sign that is bright runs, so a mark only says that it wants something.
            let marked = !t.windows.is_empty() && (live.is_none() || alert) && marks != Marks::Hidden && !front && (design != Design::Graphite || alert);
            if marked {
                let (w, h) = if marks == Marks::Dots || t.windows.len() < 2 { (3.0, 3.0) } else { (8.0, 3.0) };
                let y = if design == Design::Graphite { r.cy() + d.icon / 2.0 + 3.0 } else { (r.cy() + d.icon / 2.0 + r.bottom()) / 2.0 - h / 2.0 };
                let (x, y) = if live.is_some() { (icon.cx(), icon.y - 5.0) } else { (r.cx(), y) };
                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(x - w / 2.0, y, w, h), draw: Drawn::Dot(if alert { c.warn } else { c.text }), magnify: false });
            }
        });
    }
    if n < tasks.len() {
        f.add(d.slot, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 18.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(d.slot, d.h - 6.0), tr("More apps"), d.h / 2.0 - 3.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(d.pad);
}

/// Something in the dock that opens a panel. The place to click lies under what is drawn.
fn chunk(f: &mut Flow, label: &str, detail: String, act: Act, side: f32, draw: &mut dyn FnMut(&mut Flow)) {
    let from = f.x;
    f.gap(side);
    draw(f);
    f.gap(side);
    let h = (f.h - 8.0).min(40.0);
    let r = rect(from, (f.h - h) / 2.0, f.x - from, h);
    if let Some(ui) = &mut f.ui {
        let s = ui.spot(r, label, h / 2.0, act);
        s.alt = Act::Open(What::Menu(Menu::Bar));
        s.detail = detail;
    }
}

pub(super) fn status(f: &mut Flow, st: &State) {
    let c = f.c;
    let design = c.design;
    let day = Date::of(st.now);
    // The signs, their distance, the clock.
    let (sign, side, clock) = match design {
        Design::Clear => (16.0, 7.0, 14.0),
        Design::Graphite => (15.0, 6.0, 13.0),
        _ => (16.0, 7.0, 13.5),
    };
    // A dock that was made larger has the height for two lines.
    let two = design == Design::Daylight && f.h >= 44.0 && st.cfg.bar.beside != Beside::Nothing;
    if design == Design::Clear {
        f.gap(8.0);
    } else {
        divider(f, 6.0, 6.0);
    }
    if let Some(w) = &st.weather {
        chunk(f, tr("Weather"), degrees(st, w.temp), Act::Toggle(What::Weather), side, &mut |f| f.text(&degrees(st, w.temp), 13.0, 500, c.dim));
    }
    let now = format!("{}, {}", if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name }, percent(st.sound.volume));
    chunk(f, tr("Quick settings"), now, Act::Toggle(What::Quick(Quick::Main)), side, &mut |f| {
        for (on, glyph, col) in [(!st.in_use.microphone.is_empty(), g::MIC, c.warn), (!st.in_use.camera.is_empty(), g::CAMERA, c.good)] {
            if on {
                f.icon(glyph, sign - 3.0, col);
                f.gap(8.0);
            }
        }
        f.icon(net_glyph(st), sign, if st.net.online { c.text } else { c.faint });
        if st.sound.muted {
            f.gap(8.0);
            f.icon(volume_glyph(st), sign, c.dim);
        }
        if let Some(b) = &st.battery {
            f.gap(9.0);
            let col = if b.percent <= 10 && !b.plugged { c.bad } else { c.text };
            if design == Design::Graphite {
                f.sized(&percent(b.percent as f32 / 100.0), "88%", 13.0, 400, if col == c.bad { col } else { c.dim });
            } else {
                f.icon(battery_glyph(b), sign + 3.0, col);
            }
        } else if !st.sound.muted {
            f.gap(8.0);
            f.icon(volume_glyph(st), sign, c.text);
        }
    });
    let time = |like: bool| {
        if st.seconds() {
            skew_core::date::clock_exact(if like { 20 * 3600 } else { st.now }, st.h24())
        } else {
            st.clock(if like { 20 * 60 } else { minutes(st.now) })
        }
    };
    let beside = match st.cfg.bar.beside {
        Beside::Day => format!("{} {}", weekday_short(day.weekday()), day.d),
        Beside::Date => skew_core::i18n::day_and_month(day),
        Beside::Nothing => String::new(),
    };
    let now = skew_core::i18n::long_date(day) + ", " + &st.clock(minutes(st.now));
    chunk(f, tr("Home"), now, Act::Toggle(What::Home), side, &mut |f| {
        if two {
            let w = f.sh.measure(&time(true), clock, 600, None).0.max(f.sh.measure(&beside, 11.0, 400, None).0).ceil() + 1.0;
            return f.add(w, |ui, r| {
                ui.right(&time(false), rect(r.x, r.cy() - 17.0, r.w, 20.0), clock, 600, c.text);
                ui.right(&beside, rect(r.x, r.cy() + 1.0, r.w, 15.0), 11.0, 400, c.dim);
            });
        }
        // Only Daylight has the day there without being asked for it.
        if st.cfg.bar.beside == Beside::Date || design == Design::Daylight && st.cfg.bar.beside == Beside::Day {
            f.text(&beside, 13.0, 400, c.dim);
            f.gap(8.0);
        }
        f.sized(&time(false), &time(true), clock, 600, c.text);
    });
    f.gap(if design == Design::Clear { 7.0 } else { 5.0 });
}
