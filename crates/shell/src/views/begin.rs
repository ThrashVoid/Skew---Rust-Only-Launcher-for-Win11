//! Start in the themes. Each has its own layout of the same parts: a field to type in, pinned apps, what is next and
//! what plays. The panel keeps its size from the first letter to the last.
use super::bar::greeting;
use super::start::{icon_of, listed, pinned, results, searching};
use crate::state::*;
use crate::ui::*;
use skew_core::color::Color;
use skew_core::date::minutes;
use skew_core::design::Design;
use skew_core::i18n::{long_date, tr};
use skew_core::kinds::Kind as Sort;
use skew_core::{rect, Rect};
use skew_platform::media::Cmd;

/// The list in the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Pins,
    Apps,
    Games,
    Recent,
}

/// From the edge of Daylight's Start to what is in it, and its picture.
const MARGIN: f32 = 22.0;
const CARD: f32 = 352.0;
/// Without the picture there is still room for the apps.
const NARROW: f32 = 1040.0 - CARD - MARGIN;
const HEAD: f32 = 34.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (w, h) = match st.pal.design {
        Design::Clear => (760.0, 606.0),
        Design::Daylight if ctx.w < 1100.0 => (NARROW, 660.0),
        Design::Daylight => (1040.0, 660.0),
        Design::Cove => (620.0, 572.0),
        _ => (680.0, 536.0),
    };
    (f32::min(w, ctx.w - 24.0), f32::min(h, ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    match ui.c.design {
        Design::Clear => clear(ui),
        Design::Daylight => daylight(ui),
        Design::Cove => cove(ui),
        _ => graphite(ui),
    }
}

/// A field without a box of its own.
fn field(ui: &mut Ui, r: Rect, sign: f32, gap: f32, size: f32, text: &str) {
    let mut a = r;
    // Whatever stands in it, for a screen reader it is the same field in every theme.
    let s = ui.spot(r, tr("Search apps, files and the web"), 0.0, Act::Field(Field::Search));
    s.role = Role::Field;
    s.glow = None;
    ui.p.icon(g::SEARCH, a.cut_left(sign), sign, ui.c.dim);
    a.cut_left(gap);
    ui.edit(a, Field::Search, text, size);
}
fn cap(ui: &Ui, right: f32, y: f32, key: &str) {
    let w = ui.p.measure(key, 11.5, 500) + 14.0;
    let k = rect(right - w, y - 11.0, w, 22.0);
    ui.p.stroke(k, 7.0, 1.0, ui.c.line.mix(ui.c.faint, 0.25));
    ui.center(key, k, 11.5, 500, ui.c.dim);
}
fn sign(ui: &mut Ui, r: Rect, glyph: char, label: &str, act: Act) {
    let c = ui.c;
    ui.p.icon(glyph, r, if c.design == Design::Graphite { 16.0 } else { 19.0 }, if c.design == Design::Graphite { c.dim } else { c.text });
    ui.spot(r, label, r.h / 2.0, act).tip = Some(label.into());
}
fn power(ui: &mut Ui, r: Rect) {
    // Behind a menu, so that no single click turns the computer off.
    sign(ui, r, g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
}
fn settings(ui: &mut Ui, r: Rect) {
    sign(ui, r, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
}
/// The list, or what was found.
fn middle(ui: &mut Ui, a: Rect, foot: Rect) {
    if searching(ui.st) {
        return results(ui, a, foot);
    }
    let high = blocks(ui.st).iter().map(Block::height).sum();
    ui.out.body = Some((a, high));
}

fn graphite(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let top = a.cut_top(72.0);
    field(ui, rect(top.x + 26.0, top.y + 12.0, top.w - 104.0, 48.0), 20.0, 18.0, 20.0, tr("Open, find or calculate"));
    cap(ui, top.right() - 24.0, top.cy(), "Win");
    ui.p.fill(rect(a.x, a.y, a.w, 1.0), 0.0, c.line);
    let foot = a.cut_bottom(47.0);
    ui.p.fill(rect(foot.x, foot.y, foot.w, 1.0), 0.0, c.line);
    middle(ui, a.inset(10.0, 9.0), foot.inset(16.0, 0.0));
    if searching(st) {
        return;
    }
    let all = st.show != Show::Pins;
    let label = if all { tr("Pinned").to_string() } else { tr("All {} apps").replace("{}", &count(st).to_string()) };
    let w = ui.p.measure(&label, 12.5, 400) + 20.0;
    let r = rect(foot.x + 12.0, foot.cy() - 15.0, w, 30.0);
    ui.center(&label, r, 12.5, 400, c.dim);
    ui.spot(r, &label, 10.0, Act::Show(if all { Show::Pins } else { Show::Apps }));
    let y = foot.cy() - 17.0;
    power(ui, rect(foot.right() - 48.0, y, 34.0, 34.0));
    sign(ui, rect(foot.right() - 83.0, y, 34.0, 34.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
}

fn clear(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(30.0, 0.0);
    let top = a.cut_top(96.0);
    field(ui, rect(top.x + 8.0, top.y + 20.0, top.w - 110.0, 56.0), 26.0, 18.0, 26.0, tr("Search"));
    power(ui, rect(top.right() - 40.0, top.cy() - 19.0, 38.0, 38.0));
    settings(ui, rect(top.right() - 83.0, top.cy() - 19.0, 38.0, 38.0));
    ui.p.fill(rect(a.x + 8.0, a.y, a.w - 16.0, 1.0), 0.0, c.line);
    a.cut_top(12.0);
    if searching(st) {
        a.cut_bottom(18.0);
        let foot = a.cut_bottom(32.0);
        a.cut_bottom(8.0);
        return middle(ui, a, foot);
    }
    a.cut_bottom(30.0);
    let (song, next) = (st.track.is_some(), upcoming(st));
    if song || next.is_some() {
        let cards = a.cut_bottom(84.0);
        a.cut_bottom(8.0);
        let mut places = cards.columns(song as usize + next.is_some() as usize, 14.0).into_iter();
        if song {
            let r = places.next().unwrap_or(cards);
            ui.p.fill(r, 30.0, c.card);
            player(ui, r.inset(14.0, 14.0), 18.0);
        }
        if let (Some((at, title)), Some(r)) = (next, places.next()) {
            ui.p.fill(r, 30.0, c.card);
            let time = st.clock(minutes(at));
            let w = ui.p.measure(&time, 24.0, 600) + 16.0;
            let mut b = r.inset(20.0, 0.0);
            ui.text(&time, b.cut_left(w), 24.0, 600, c.text);
            two(ui, b, &title, &within(st, at));
            ui.spot(r, &title, 30.0, Act::Open(What::Home));
        }
    }
    middle(ui, a, Rect::default());
}

fn daylight(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(MARGIN, MARGIN);
    if a.w > NARROW {
        picture(ui, a.cut_left(CARD));
        a.cut_left(MARGIN);
    }
    let top = a.cut_top(60.0);
    ui.p.fill(top, 30.0, c.well);
    field(ui, rect(top.x + 24.0, top.y + 6.0, top.w - 120.0, 48.0), 19.0, 16.0, 17.0, tr("Search everything"));
    power(ui, rect(top.right() - 51.0, top.cy() - 18.0, 36.0, 36.0));
    settings(ui, rect(top.right() - 86.0, top.cy() - 18.0, 36.0, 36.0));
    a.cut_top(16.0);
    let mut foot = a.cut_bottom(42.0);
    a.cut_bottom(10.0);
    middle(ui, a, foot);
    if searching(st) {
        return;
    }
    foot.cut_left(8.0);
    for (show, name) in lists(st) {
        let w = ui.p.measure(name, 14.0, 600) + 40.0;
        if foot.w < w {
            break;
        }
        choice(ui, foot.cut_left(w), show, name, 21.0);
        foot.cut_left(10.0);
    }
}
/// The picture beside the apps: the wallpaper, the time, what is next and what plays.
fn picture(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let (light, soft) = (Color::WHITE, Color::WHITE.alpha(0.82));
    match &st.wallpaper {
        Some(b) => ui.p.image(b, r, 52.0, 1.0),
        None => ui.p.fill_gradient(r, 52.0, &[(0.0, st.accent.mix(Color::WHITE, 0.1)), (1.0, st.accent.mix(Color::BLACK, 0.45))], false),
    }
    // So that white can be read on any picture.
    let dark = Color::BLACK;
    ui.p.fill_gradient(r, 52.0, &[(0.0, dark.alpha(0.34)), (0.42, dark.alpha(0.06)), (0.62, dark.alpha(0.10)), (1.0, dark.alpha(0.50))], false);
    let mut a = r.inset(30.0, 30.0);
    let now = minutes(st.now);
    let time = st.clock(now);
    let size = (104.0 * a.w / ui.p.measure(&time, 104.0, 600).max(1.0)).min(104.0);
    ui.text(&time, a.cut_top(96.0), size, 600, light);
    a.cut_top(8.0);
    ui.text(&long_date(st.today()), a.cut_top(26.0), 17.0, 500, light);
    if st.track.is_some() {
        let p = a.cut_bottom(68.0);
        ui.p.fill(p, 34.0, Color::WHITE.alpha(0.92));
        player(ui, p.inset(10.0, 10.0), 24.0);
        a.cut_bottom(18.0);
    }
    if let Some((at, title)) = upcoming(st) {
        let line = a.cut_bottom(36.0);
        ui.text(&title, line, 29.0, 600, light);
        let when = format!("{}, {}", st.clock(minutes(at)), within(st, at));
        ui.text(&when, a.cut_bottom(22.0), 14.0, 500, soft);
    }
}

fn cove(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(20.0, 18.0);
    let mut top = a.cut_top(40.0);
    let me = top.cut_right(40.0);
    ui.me(me);
    ui.spot(me, tr("Your profile"), 20.0, Act::Open(What::Settings(Page::General)));
    top.cut_right(8.0);
    let kinds: Vec<_> = lists(st).into_iter().filter(|l| l.0 != Show::Recent).collect();
    let wide: Vec<f32> = kinds.iter().map(|k| ui.p.measure(k.1, 13.5, 600) + 28.0).collect();
    let mut row = top.cut_right(wide.iter().sum::<f32>() + 8.0);
    ui.p.fill(row, 20.0, c.well);
    row = row.inset(4.0, 4.0);
    for ((show, name), w) in kinds.into_iter().zip(wide) {
        choice(ui, row.cut_left(w), show, name, 16.0);
    }
    ui.text(&greeting(st), top, 20.0, 600, c.text);
    a.cut_top(14.0);
    let mut foot = a.cut_bottom(46.0);
    a.cut_bottom(12.0);
    power(ui, foot.cut_right(40.0).center(38.0, 38.0));
    let b = foot.cut_right(40.0).center(38.0, 38.0);
    sign(ui, b, g::STORE, tr("Store"), Act::Open(What::Market));
    settings(ui, foot.cut_right(40.0).center(38.0, 38.0));
    foot.cut_right(8.0);
    ui.p.fill(foot, 23.0, c.well);
    field(ui, foot.inset(18.0, 0.0), 16.0, 12.0, 14.5, tr("Search apps, files and the web"));
    // The keys need no line of their own here, the field is at the bottom.
    middle(ui, a, Rect::default());
}

/// One of several lists to choose from.
fn choice(ui: &mut Ui, r: Rect, show: Show, name: &str, radius: f32) {
    let on = ui.st.show == show;
    if on {
        ui.p.fill(r, radius, ui.c.accent);
    } else if ui.c.design == Design::Daylight {
        ui.p.fill(r, radius, ui.c.well);
    }
    ui.center(name, r, if r.h > 36.0 { 14.0 } else { 13.5 }, 500, if on { ui.c.on_accent } else { ui.c.text });
    ui.spot(r, name, radius, Act::Show(show)).role = Role::Radio(on);
}
/// The lists there are something in.
fn lists(st: &State) -> Vec<(Show, &'static str)> {
    let mut v = vec![(Show::Pins, tr("Pinned")), (Show::Apps, tr("All apps"))];
    if st.apps.iter().any(|a| a.id.starts_with("steam:")) {
        v.push((Show::Games, tr("Games")));
    }
    if st.cfg.search.recent && !st.recent.is_empty() {
        v.push((Show::Recent, tr("Recent")));
    }
    v
}

/// A name and a smaller line below it, in the middle of `r`.
fn two(ui: &Ui, r: Rect, title: &str, sub: &str) {
    ui.text(title, rect(r.x, r.cy() - 19.0, r.w, 20.0), 14.0, 600, ui.c.text);
    ui.text(sub, rect(r.x, r.cy(), r.w, 19.0), 13.0, 400, ui.c.dim);
}
/// The song with its cover and one button.
pub(super) fn player(ui: &mut Ui, r: Rect, round: f32) {
    let st = ui.st;
    let Some(t) = &st.track else { return };
    let mut a = r;
    let cover = a.cut_left(r.h);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, round, 1.0),
        None => ui.picture(&IconRef::App(t.app.clone()), cover.inset(4.0, 4.0)),
    }
    a.cut_left(14.0);
    let b = a.cut_right(40.0).center(40.0, 40.0);
    two(ui, a, &t.title, if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist });
    ui.spot(rect(r.x, r.y, r.w - 44.0, r.h), &t.title, round, Act::Open(What::Lyrics));
    ui.p.icon(if t.playing { g::PAUSE } else { g::PLAY }, b, 18.0, ui.c.text);
    ui.spot(b, if t.playing { tr("Pause") } else { tr("Play") }, 20.0, Act::Media(Cmd::Toggle));
}

/// The next thing in the calendar today.
fn upcoming(st: &State) -> Option<(i64, String)> {
    let all = st.agenda(st.today()).into_iter();
    // What takes the whole day, or has no time, lies at midnight.
    all.filter(|e| e.0 > st.now - 300 && minutes(e.0) != 0).map(|e| (e.0, e.2)).next()
}
fn within(st: &State, at: i64) -> String {
    let min = (at - st.now).div_euclid(60);
    match min {
        i64::MIN..=0 => tr("now").into(),
        1..=90 => tr("in {}").replace("{}", &format!("{min} {}", tr("min"))),
        _ => tr("in {}").replace("{}", &format!("{} {}", (min + 30) / 60, tr("h"))),
    }
}
fn count(st: &State) -> usize {
    listed(st, true).iter().map(|s| s.1.len()).sum()
}

/// One thing to start.
struct Item {
    pic: Pic,
    name: String,
    /// What it is or when it was, at the other end of a row.
    note: String,
    act: Act,
    alt: Act,
}
enum Pic {
    Icon(IconRef),
    Sign(char),
    Kind(Sort),
}
enum Block {
    Head(&'static str, usize),
    /// So many next to each other, this high, with their names or without.
    Grid(Vec<Item>, usize, f32, bool),
    Rows(Vec<Item>, f32),
    Hint(&'static str),
}
impl Block {
    fn height(&self) -> f32 {
        match self {
            Block::Head(..) => HEAD,
            Block::Grid(v, cols, high, _) => v.len().div_ceil(*cols) as f32 * high,
            Block::Rows(v, high) => v.len() as f32 * high,
            Block::Hint(_) => 60.0,
        }
    }
}

fn app(st: &State, id: &str) -> Item {
    Item { pic: Pic::Icon(icon_of(st, id)), name: st.app_name(id), note: String::new(), act: Act::Launch(id.into()), alt: Act::Open(What::Menu(Menu::StartApp(id.into()))) }
}
fn files(st: &State, n: usize) -> Vec<Item> {
    if !st.cfg.search.recent {
        return vec![];
    }
    let one = |(name, path): &(String, String)| {
        let folder = std::path::Path::new(path).parent().and_then(|p| p.file_name()).map_or(String::new(), |f| f.to_string_lossy().into_owned());
        let (act, alt) = (Act::Url(path.clone()), Act::Open(What::Menu(Menu::File(path.clone()))));
        Item { pic: Pic::Icon(IconRef::File(path.clone())), name: name.clone(), note: folder, act, alt }
    };
    st.recent.iter().take(n).map(one).collect()
}
/// What Skew itself brings along.
fn tools(st: &State) -> Vec<Item> {
    if !st.cfg.search.tools {
        return vec![];
    }
    // Pinned already, if it opens ours.
    let files = st.folders && pinned(st).iter().any(|p| p.eq_ignore_ascii_case(skew_core::tasks::EXPLORER));
    let all = [
        (Sort::Files, tr("Files"), Act::Files),
        (Sort::Tasks, tr("Task Manager"), Act::Tasks),
        (Sort::Film, tr("Video editor"), Act::Video),
        (Sort::Store, tr("Store"), Act::Open(What::Market)),
        (Sort::Pictures, tr("Wallpaper"), Act::Studio),
        (Sort::Shield, tr("Debloat"), Act::Debloat),
        (Sort::Settings, tr("Settings"), Act::Open(What::Settings(Page::General))),
    ];
    all.into_iter().skip(files as usize).map(|(k, name, act)| Item { pic: Pic::Kind(k), name: name.into(), note: String::new(), act, alt: Act::None }).collect()
}

/// What the list in the middle holds.
fn blocks(st: &State) -> Vec<Block> {
    let design = st.pal.design;
    let (cols, high) = match design {
        Design::Clear => (6, 114.0),
        Design::Daylight => (5, 124.0),
        Design::Cove => (6, 98.0),
        _ => (10, 72.0),
    };
    let black = design == Design::Graphite;
    let named = |v: Vec<Item>| if black { Block::Rows(v, 44.0) } else { Block::Grid(v, cols, high, true) };
    let pins: Vec<Item> = pinned(st).iter().map(|id| app(st, id)).collect();
    let mut out = vec![];
    let some = |out: &mut Vec<Block>, title: &'static str, v: Vec<Item>| {
        if !v.is_empty() {
            out.push(Block::Head(title, v.len()));
            out.push(named(v));
        }
    };
    match st.show {
        Show::Pins => {
            if pins.is_empty() {
                out.push(Block::Hint(tr("Right-click an app to pin it here")));
            }
            if black {
                out.push(Block::Grid(pins, cols, high, false));
                let mut rows = files(st, 3);
                if let Some(t) = &st.track {
                    let secs = t.now() as i64;
                    let note = if t.playing { format!("{}:{:02}", secs / 60, secs % 60) } else { tr("Paused").into() };
                    rows.push(Item { pic: Pic::Sign(g::MUSIC), name: t.title.clone(), note, act: Act::Open(What::Lyrics), alt: Act::None });
                }
                if let Some((at, title)) = upcoming(st) {
                    let note = format!("{}, {}", st.clock(minutes(at)), within(st, at));
                    rows.push(Item { pic: Pic::Sign(g::CALENDAR), name: title, note, act: Act::Open(What::Home), alt: Act::None });
                }
                rows.extend(tools(st));
                out.push(Block::Rows(rows, 44.0));
            } else {
                let mut v = pins;
                // The same app twice says nothing.
                v.extend(tools(st).into_iter().filter(|t| !pinned(st).iter().any(|p| st.app_name(p) == t.name)));
                out.push(named(v));
                if design != Design::Daylight {
                    let v = files(st, 6);
                    if !v.is_empty() {
                        out.push(Block::Head(tr("Recent"), 0));
                        out.push(Block::Grid(v, 2, 50.0, false));
                    }
                }
                // Clear has no other way to them.
                if design == Design::Clear {
                    for (title, apps) in listed(st, false) {
                        some(&mut out, title, apps.iter().map(|a| app(st, &a.id)).collect());
                    }
                }
            }
        }
        Show::Recent => out.push(Block::Rows(files(st, 30), 46.0)),
        list => {
            for (title, apps) in listed(st, true) {
                if list == Show::Games && title != tr("Games") {
                    continue;
                }
                some(&mut out, title, apps.iter().map(|a| app(st, &a.id)).collect());
            }
        }
    }
    out
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for b in blocks(st) {
        let mut r = a.cut_top(b.height());
        match b {
            Block::Hint(t) => ui.text(t, r.inset(14.0, 0.0), 13.0, 400, c.faint),
            Block::Head(title, n) => {
                let r = r.inset(14.0, 0.0);
                ui.text(title, r, 13.0, 600, c.dim);
                if n > 0 {
                    ui.right(&n.to_string(), r, 12.0, 400, c.faint);
                }
            }
            Block::Rows(v, high) => {
                for i in v {
                    line(ui, r.cut_top(high).inset(0.0, 1.0), &i);
                }
            }
            // Files side by side.
            Block::Grid(v, 2, high, _) => {
                for row in v.chunks(2) {
                    for (i, q) in row.iter().zip(r.cut_top(high).columns(2, 8.0)) {
                        line(ui, q.inset(0.0, 2.0), i);
                    }
                }
            }
            Block::Grid(v, cols, high, named) => {
                for row in v.chunks(cols) {
                    for (i, q) in row.iter().zip(r.cut_top(high).columns(cols, 0.0)) {
                        tile_of(ui, q, i, named);
                    }
                }
            }
        }
    }
}

fn pic(ui: &Ui, i: &Item, r: Rect) {
    match &i.pic {
        Pic::Icon(p) => ui.picture(p, r),
        Pic::Sign(s) => ui.p.icon(*s, r, r.h * 0.7, ui.c.dim),
        Pic::Kind(k) => draw_tile(ui.p, &kind_tile(&ui.c, *k), r),
    }
}
fn line(ui: &mut Ui, r: Rect, i: &Item) {
    let c = ui.c;
    ui.spot(r, &i.name, c.design.kit().row, i.act.clone()).alt = i.alt.clone();
    let mut a = r.inset(14.0, 0.0);
    let p = a.cut_left(26.0);
    pic(ui, i, p.center(26.0, 26.0));
    a.cut_left(14.0);
    if !i.note.is_empty() {
        let w = ui.p.measure(&i.note, 13.0, 400).min(a.w * 0.4) + 2.0;
        ui.right(&i.note, a.cut_right(w), 13.0, 400, c.dim);
        a.cut_right(12.0);
    }
    ui.text(&i.name, a, 14.0, 500, c.text);
}
fn tile_of(ui: &mut Ui, r: Rect, i: &Item, named: bool) {
    let c = ui.c;
    let side = match c.design {
        Design::Clear => 66.0,
        Design::Daylight => 72.0,
        Design::Cove => 54.0,
        _ => 54.0,
    };
    let p = if named { rect(r.cx() - side / 2.0, r.y + 7.0, side, side) } else { r.center(side, side) };
    let s = ui.spot(if named { r.inset(4.0, 1.0) } else { p.inset(-3.0, -3.0) }, &i.name, if named { c.design.kit().card } else { 20.0 }, i.act.clone());
    s.alt = i.alt.clone();
    if !named {
        s.tip = Some(i.name.clone());
    }
    pic(ui, i, p);
    if named {
        ui.center(&i.name, rect(r.x + 2.0, p.bottom() + 6.0, r.w - 4.0, 20.0), 13.0, 500, c.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skew_platform::apps::App;

    fn state(design: Design) -> State {
        let mut st = State::new(Default::default(), skew_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.pal = skew_core::color::Palette::of(design, true, st.accent);
        st.apps = ["a", "b", "steam:1"].map(|id| App { id: id.into(), name: id.to_uppercase(), ..Default::default() }).into();
        st
    }
    #[test]
    fn every_app_can_be_reached_in_every_theme() {
        for design in [Design::Graphite, Design::Clear, Design::Daylight, Design::Cove] {
            let mut st = state(design);
            // Also where the list below the pins is switched off.
            st.cfg.search.all_apps = false;
            let found = |st: &State, id: &str| {
                let all = blocks(st);
                all.iter().any(|b| matches!(b, Block::Grid(v, ..) | Block::Rows(v, _) if v.iter().any(|i| matches!(&i.act, Act::Launch(x) if x == id))))
            };
            st.show = Show::Apps;
            assert!(found(&st, "a") && found(&st, "steam:1"), "{design:?}");
            st.show = Show::Games;
            assert!(!found(&st, "a") && found(&st, "steam:1"), "{design:?}");
            assert_eq!(count(&st), 3);
        }
    }
    #[test]
    fn what_is_over_is_not_next() {
        let mut st = state(Design::Clear);
        let noon = st.today().at(720);
        st.now = noon;
        let event = |start, title: &str| skew_core::store::OwnEvent { start, title: title.into() };
        st.own = vec![event(noon - 3600, "over"), event(noon + 2880, "soon"), event(st.today().at(0), "some time")];
        assert_eq!(upcoming(&st), Some((noon + 2880, "soon".into())));
        assert_eq!((within(&st, noon + 2880), within(&st, noon), within(&st, noon + 4 * 3600)), ("in 48 min".into(), "now".into(), "in 4 h".into()));
    }
}
