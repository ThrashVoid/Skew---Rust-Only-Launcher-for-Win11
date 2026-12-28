//! How the file manager looks. Glass, few lines, everything round.
use crate::app::*;
use crate::list::{By, Entry, Sort};
use crate::ops::Answer;
use crate::trail::crumbs;
use crate::undo::What;
use skew_core::i18n::{plural, tr};
use skew_core::{rect, Rect};
use skew_platform::disk;
use skew_window::{Id, Kind, Ui};

const SIDE: f32 = 204.0;
const TOP: f32 = 56.0;
const HEAD: f32 = 30.0;
const FOOT: f32 = 42.0;
const ROW: f32 = 34.0;
const TILE: (f32, f32) = (118.0, 128.0);
/// Space around the entries.
const PAD: f32 = 10.0;

pub fn side(w: f32) -> f32 {
    if w < 640.0 {
        0.0
    } else {
        SIDE
    }
}
/// How many entries stand next to each other.
pub fn columns(grid: bool, w: f32) -> usize {
    if grid {
        tiles(w - side(w))
    } else {
        1
    }
}
/// How many tiles fit beside each other in a list this wide.
fn tiles(w: f32) -> usize {
    (((w - 2.0 * PAD) / TILE.0) as usize).max(1)
}
/// How many rows fit.
pub fn page(grid: bool, h: f32) -> usize {
    ((h - TOP - FOOT - if grid { 0.0 } else { HEAD }) / if grid { TILE.1 } else { ROW }).max(1.0) as usize
}

pub fn size(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, tr("TB")),
        n if n >= 1e9 => (n / 1073741824.0, tr("GB")),
        n if n >= 1e6 => (n / 1048576.0, tr("MB")),
        _ => ((n / 1024.0).ceil(), tr("KB")),
    };
    let s = if v >= 100.0 || n < 1e6 { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {u}", if skew_core::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
/// The clock of files counts in ten-millionths of a second from 1601.
pub fn moment(ticks: u64) -> i64 {
    (ticks / 10_000_000) as i64 - 11_644_473_600
}
pub fn undo_name(w: What) -> &'static str {
    match w {
        What::Copy => tr("Undo copying"),
        What::Move => tr("Undo moving"),
        What::Delete => tr("Undo deleting"),
        What::Rename => tr("Undo renaming"),
        What::NewFolder => tr("Undo the new folder"),
    }
}

pub fn draw(f: &Files, ui: &mut Ui<Act>) {
    let c = ui.c;
    let mut a = ui.area();
    let mut top = ui.top(a.cut_top(TOP)).inset(12.0, 0.0);
    let mut foot = a.cut_bottom(FOOT);
    let w = side(a.w);

    // Where we are, and how to get elsewhere.
    for (g, l, act, on) in
        [('\u{E72B}', tr("Back"), Act::Back, f.trail.can_back()), ('\u{E72A}', tr("Forward"), Act::Forward, f.trail.can_forward()), ('\u{E74A}', tr("Up"), Act::Up, f.here().parent().is_some())]
    {
        let b = top.cut_left(34.0).center(32.0, 32.0);
        if on {
            ui.icon_button(b, g, l, act);
        } else {
            ui.p.icon(g, b, 15.0, c.faint);
        }
    }
    top.cut_left(8.0);
    top.cut_right(10.0);
    let find = top.cut_right((top.w * 0.3).clamp(120.0, 230.0)).inset(0.0, 11.0);
    ui.field(find, FIND, tr("Filter this folder"), Some('\u{E71C}'));
    top.cut_right(10.0);
    let bar = top.inset(0.0, 11.0);
    if f.writing {
        ui.field(bar, PATH, tr("Path of a folder"), None);
    } else {
        path(f, bar, ui);
    }

    if w > 0.0 {
        let mut s = a;
        s = s.cut_left(w);
        let bin = s.cut_bottom(ROW + 4.0).inset(8.0, 2.0);
        ui.list(PLACES, s, ROW, f.places.len());
        place(ui, bin, '\u{E74D}', tr("Recycle Bin"), None, false, false, f.side == Some(f.places.len()), Act::Bin);
        a.cut_left(w);
        ui.p.fill(rect(a.x, a.y + 6.0, 1.0, a.h - 12.0), 0.0, c.line);
    }

    match &f.sheet {
        Some(s) => sheet(s, a, ui),
        None => entries(f, a, ui),
    }

    // What is going on, or else what there is.
    foot = foot.inset(16.0, 5.0);
    ui.p.fill(rect(0.0, foot.y - 5.0, ui.area().w, 1.0), 0.0, c.line);
    if let Some(b) = &f.busy {
        let share = if b.at.of_bytes > 0 {
            b.at.bytes as f32 / b.at.of_bytes as f32
        } else if b.at.of_files > 0 {
            b.at.files as f32 / b.at.of_files as f32
        } else {
            0.0
        };
        ui.button(foot.cut_right(90.0), None, tr("Stop"), Kind::Normal, Act::Stop);
        foot.cut_right(14.0);
        let line = foot.cut_right((foot.w * 0.4).min(260.0));
        let line = rect(line.x, line.cy() - 4.0, line.w, 8.0);
        ui.p.fill(line, 4.0, c.track);
        ui.p.fill(rect(line.x, line.y, (line.w * share.clamp(0.0, 1.0)).max(12.0), line.h), 4.0, c.accent);
        foot.cut_right(14.0);
        let what = match b.what {
            _ if f.is_closing() => tr("Closes when this is done"),
            What::Copy => tr("Copying"),
            What::Move => tr("Moving"),
            What::Delete => tr("Deleting"),
            What::Rename | What::NewFolder => "",
        };
        let n = ui.p.measure(what, 13.0, 600);
        ui.text(what, foot.cut_left(n + 10.0), 13.0, 600, c.text);
        ui.text(&b.at.name, foot, 12.5, 400, c.dim);
        return;
    }
    if f.renaming.is_some() {
        ui.button(foot.cut_right(90.0), None, tr("Cancel"), Kind::Normal, Act::Cancel);
        foot.cut_right(8.0);
        ui.button(foot.cut_right(110.0), None, tr("Rename"), Kind::Main, Act::RenameNow);
        foot.cut_right(12.0);
        ui.field(foot.inset(0.0, -1.0), NAME, tr("New name"), Some('\u{E8AC}'));
        return;
    }
    for (g, l, on) in [('\u{E80A}', tr("Pictures"), true), ('\u{E8FD}', tr("List"), false)] {
        let b = foot.cut_right(34.0);
        if f.grid == on {
            ui.p.fill(b.center(32.0, 26.0), 13.0, c.track);
        }
        ui.icon_button(b, g, l, Act::Grid(on));
    }
    foot.cut_right(12.0);
    if !f.dragged.is_empty() {
        let n = plural(f.dragged.len() as u64, "item", "items");
        let to = f.over.as_ref().map(|p| format!("  \u{2192}  {}", crate::names::shown(p))).unwrap_or_default();
        return ui.text(&format!("{n}{to}"), foot, 12.5, 600, c.text);
    }
    let picked = f.list.selection();
    let mut s = plural(f.list.len() as u64, "item", "items");
    if !picked.is_empty() {
        s += &format!("  \u{00B7}  {}", tr("{} selected").replace("{}", &picked.len().to_string()));
        let bytes: u64 = picked.iter().map(|e| e.size).sum();
        if bytes > 0 {
            s += &format!("  \u{00B7}  {}", size(bytes));
        }
    }
    ui.text(&s, foot, 12.5, 400, c.dim);
}

/// The names of the folders around this one, with a dot between them.
fn path(f: &Files, r: Rect, ui: &mut Ui<Act>) {
    let c = ui.c;
    ui.p.fill(r, r.h / 2.0, c.track);
    // Beside the names it can be written.
    ui.spot(r, tr("Path of a folder"), None, Act::Path);
    let mut all = crumbs(f.here());
    let wide = |ui: &Ui<Act>, s: &str, last: bool| ui.p.measure(s, 13.0, if last { 600 } else { 400 }) + 16.0;
    let mut a = r.inset(14.0, 0.0);
    let mut cut = false;
    while all.len() > 1 && all.iter().enumerate().map(|(i, x)| wide(ui, &x.0, i + 1 == all.len()) + 10.0).sum::<f32>() + if cut { 24.0 } else { 0.0 } > a.w {
        all.remove(0);
        cut = true;
    }
    if cut {
        ui.text("\u{2026}", a.cut_left(24.0), 13.0, 400, c.faint);
    }
    let n = all.len();
    for (i, (name, to)) in all.into_iter().enumerate() {
        let last = i + 1 == n;
        let q = a.cut_left(wide(ui, &name, last).min(a.w));
        ui.text(&name, q.inset(8.0, 0.0), 13.0, if last { 600 } else { 400 }, if last { c.text } else { c.dim });
        if !last {
            ui.spot(q.inset(0.0, 4.0), &name, Some(7.0), Act::Place(to));
            ui.p.fill(a.cut_left(10.0).center(4.0, 4.0), 2.0, c.accent.alpha(0.8));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place(ui: &mut Ui<Act>, r: Rect, glyph: char, name: &str, room: Option<(u64, u64)>, here: bool, over: bool, on: bool, act: Act) {
    let c = ui.c;
    if here || over {
        ui.p.fill(r, 12.0, if over { c.accent.alpha(0.3) } else { c.track });
    }
    if on {
        ui.p.stroke(r.inset(1.0, 1.0), 11.0, 2.0, c.accent);
    }
    ui.p.icon(glyph, rect(r.x + 12.0, r.y, 18.0, r.h), 15.0, if here { c.accent } else { c.dim });
    let mut a = rect(r.x + 40.0, r.y, r.w - 52.0, r.h);
    if let Some((free, all)) = room {
        let bar = a.cut_right(34.0).center(32.0, 6.0);
        a.cut_right(6.0);
        let used = 1.0 - free as f32 / all as f32;
        ui.p.fill(bar, 3.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * used).max(6.0), bar.h), 3.0, if used > 0.92 { c.bad } else { c.accent });
    }
    ui.text(name, a, 13.0, if here { 600 } else { 400 }, c.text);
    let label = room.map_or(name.to_string(), |r| format!("{name}, {}", tr("{} free").replace("{}", &size(r.0))));
    ui.spot(r, &label, Some(8.0), act);
}

fn entries(f: &Files, mut a: Rect, ui: &mut Ui<Act>) {
    let c = ui.c;
    ui.spot(a, "", None, Act::Empty);
    if !f.grid {
        let h = a.cut_top(HEAD).inset(PAD, 0.0);
        let cells = cells(rect(h.x, h.y, h.w, h.h));
        for (by, label, r, right) in [
            (By::Name, tr("Name"), Some(rect(cells.name.x - 26.0, h.y, cells.name.w + 26.0, h.h)), false),
            (By::Modified, tr("Changed"), cells.when, false),
            (By::Kind, tr("Kind"), cells.kind, false),
            (By::Size, tr("Size"), cells.size, true),
        ] {
            let Some(r) = r else { continue };
            let on = f.list.sort.by == by;
            let ink = if on { c.text } else { c.dim };
            let w = ui.p.measure(label, 12.0, 600);
            let mut t = r;
            if right {
                let end = if on { 16.0 } else { 0.0 };
                t = rect(r.right() - w - end, r.y, w + end, r.h);
            }
            ui.text(label, t, 12.0, 600, ink);
            if on {
                ui.p.icon(if f.list.sort.down { '\u{E70D}' } else { '\u{E70E}' }, rect(t.x + w + 5.0, r.y, 10.0, r.h), 8.0, c.accent);
            }
            ui.spot(rect(t.x - 6.0, r.y + 3.0, w + 28.0, r.h - 6.0), label, Some(7.0), Act::Sort(Sort { by, down: on && !f.list.sort.down }));
        }
    }
    if let Some(w) = &f.wrong {
        return note(ui, a, '\u{E783}', w, "");
    }
    if f.list.is_empty() {
        if f.ready {
            if f.list.unseen() > 0 {
                note(ui, a, '\u{E71C}', tr("Nothing to show"), &tr("{} hidden").replace("{}", &f.list.unseen().to_string()));
            } else {
                note(ui, a, '\u{E8B7}', tr("This folder is empty"), "");
            }
        }
        return;
    }
    let cols = columns(f.grid, ui.area().w);
    ui.list(FILES, a, if f.grid { TILE.1 } else { ROW }, f.list.len().div_ceil(cols));
}
fn note(ui: &mut Ui<Act>, r: Rect, glyph: char, title: &str, sub: &str) {
    let a = r.center(r.w - 40.0, 90.0);
    ui.p.icon(glyph, rect(a.x, a.y, a.w, 34.0), 26.0, ui.c.faint);
    ui.center(title, rect(a.x, a.y + 42.0, a.w, 22.0), 14.0, 600, ui.c.dim);
    ui.center(sub, rect(a.x, a.y + 66.0, a.w, 18.0), 12.5, 400, ui.c.faint);
}

struct Cells {
    name: Rect,
    when: Option<Rect>,
    kind: Option<Rect>,
    size: Option<Rect>,
}
/// The columns of a row; the narrower the window, the fewer.
fn cells(r: Rect) -> Cells {
    let mut a = r.inset(12.0, 0.0);
    let mut take = |need: f32, w: f32| {
        (r.w > need).then(|| {
            let q = a.cut_right(w);
            a.cut_right(14.0);
            q
        })
    };
    let size = take(330.0, 78.0);
    let kind = take(620.0, 150.0);
    let when = take(450.0, 136.0);
    a.cut_left(32.0);
    Cells { name: a, when, kind, size }
}

pub fn row(f: &Files, list: Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
    match list {
        PLACES => {
            if let Some(p) = f.places.get(i) {
                let q = r.inset(8.0, 1.0);
                place(ui, q, p.glyph, &p.name, p.room, crate::names::same(&p.path, f.here()), f.over.as_ref() == Some(&p.path), f.side == Some(i), Act::Place(p.path.clone()));
            }
        }
        SHEET => sheet_row(f, i, r, ui),
        _ if f.grid => {
            let cols = tiles(r.w);
            let r = r.inset(PAD, 0.0);
            for (k, cell) in r.columns(cols, 0.0).into_iter().enumerate() {
                if let Some(e) = f.list.get(i * cols + k) {
                    tile(f, i * cols + k, e, cell, ui);
                }
            }
        }
        _ => {
            if let Some(e) = f.list.get(i) {
                line(f, i, e, r.inset(PAD, 1.0), ui);
            }
        }
    }
}
/// What lies under an entry: selected, the place of the keyboard, or something is about to be let go on it.
fn ground(f: &Files, i: usize, e: &Entry, q: Rect, radius: f32, ui: &mut Ui<Act>) -> f32 {
    let c = ui.c;
    let path = f.path(e);
    if f.over.as_ref() == Some(&path) {
        ui.p.fill(q, radius, c.accent.alpha(0.3));
    } else if f.list.is_selected(i) {
        ui.p.fill(q, radius, if ui.active { c.accent.alpha(0.2) } else { c.track });
    }
    if f.list.focus_at() == Some(i) && ui.active {
        ui.p.stroke(q, radius, 1.0, c.accent.alpha(0.55));
    }
    if f.is_cut(&path) || e.hidden {
        0.5
    } else {
        1.0
    }
}
fn line(f: &Files, i: usize, e: &Entry, q: Rect, ui: &mut Ui<Act>) {
    let c = ui.c;
    let strong = ground(f, i, e, q, 8.0, ui);
    let at = cells(q);
    let pic = rect(q.x + 12.0, q.cy() - 10.0, 20.0, 20.0);
    picture(f, e, pic, false, strong, ui);
    ui.text(&e.name, at.name, 13.0, 400, c.text.alpha(c.text.a * strong));
    let dim = c.dim.alpha(c.dim.a * strong);
    if let Some(r) = at.when {
        ui.text(&disk::when(e.modified), r, 12.5, 400, dim);
    }
    if let Some(r) = at.kind {
        ui.text(&if e.folder { tr("Folder").to_string() } else { f.icons.kind(e, &f.path(e)) }, r, 12.5, 400, dim);
    }
    if let Some(r) = at.size.filter(|_| !e.folder) {
        ui.right(&size(e.size), r, 12.5, 400, dim);
    }
    ui.spot(q, &e.name, Some(8.0), Act::Entry(i));
}
fn tile(f: &Files, i: usize, e: &Entry, cell: Rect, ui: &mut Ui<Act>) {
    let q = cell.inset(4.0, 3.0);
    let strong = ground(f, i, e, q, 12.0, ui);
    picture(f, e, rect(q.x + 10.0, q.y + 10.0, q.w - 20.0, q.h - 46.0), true, strong, ui);
    let ink = ui.c.text.alpha(ui.c.text.a * strong);
    ui.center(&e.name, rect(q.x + 8.0, q.bottom() - 30.0, q.w - 16.0, 22.0), 12.5, 400, ink);
    ui.spot(q, &e.name, Some(12.0), Act::Entry(i));
}
fn picture(f: &Files, e: &Entry, r: Rect, big: bool, strong: f32, ui: &mut Ui<Act>) {
    let c = ui.c;
    if e.folder {
        folder(ui, if big { r.center(58.0, 46.0) } else { r.center(20.0, 16.0) }, strong);
    } else if ui.p.sees(r) {
        match f.icons.get(e, &f.path(e), big) {
            // An icon is not blown up; a preview has as much room as there is.
            Some(b) => ui.p.image_fit(&b, if b.w.max(b.h) <= 64 && big { r.center(48.0, 48.0) } else { r }, strong),
            None => ui.p.icon('\u{E8A5}', r, if big { 40.0 } else { 16.0 }, c.dim.alpha(c.dim.a * strong)),
        }
    }
    if e.link || e.cloud {
        let s = if big { 18.0 } else { 9.0 };
        ui.p.icon(if e.link { '\u{E71B}' } else { '\u{E753}' }, rect(r.x - 2.0, r.bottom() - s, s, s), s, c.text);
    }
}
/// The folder of Skew: two sheets, the front one lit.
fn folder(ui: &mut Ui<Act>, r: Rect, strong: f32) {
    let c = ui.c;
    let q = r.h * 0.14;
    let back = c.accent.mix(skew_core::color::Color::BLACK, 0.28).alpha(strong);
    ui.p.fill(rect(r.x, r.y, r.w * 0.46, r.h * 0.5), q, back);
    ui.p.fill(rect(r.x, r.y + r.h * 0.14, r.w * 0.92, r.h * 0.8), q, back);
    ui.p.fill(rect(r.x, r.y + r.h * 0.32, r.w, r.h * 0.68), q, c.accent.alpha(strong));
}

fn sheet(s: &Sheet, a: Rect, ui: &mut Ui<Act>) {
    let c = ui.c;
    let mut a = a.inset(24.0, 16.0);
    let mut foot = a.cut_bottom(36.0);
    a.cut_bottom(14.0);
    let mut title = |ui: &mut Ui<Act>, t: &str, sub: &str| {
        ui.text(t, a.cut_top(28.0), 18.0, 600, c.text);
        if !sub.is_empty() {
            ui.text(sub, a.cut_top(22.0), 13.0, 400, c.dim);
        }
        a.cut_top(12.0);
    };
    match s {
        Sheet::Taken { plan, rows, .. } => {
            title(ui, &plural(rows.len() as u64, "name is taken", "names are taken"), &plan.into.to_string_lossy());
            let mut all = a.cut_top(30.0);
            for (l, x) in [(tr("Replace all"), Answer::Replace), (tr("Keep all"), Answer::KeepBoth), (tr("Skip all"), Answer::Skip)] {
                let w = ui.p.measure(l, 12.5, 600) + 24.0;
                let b = all.cut_right(w);
                ui.center(l, b, 12.5, 600, c.accent);
                ui.spot(b, l, Some(8.0), Act::AnswerAll(x));
            }
            ui.text(tr("What is replaced goes to the Recycle Bin"), all, 12.5, 400, c.dim);
            a.cut_top(6.0);
            ui.list(SHEET, a, 56.0, rows.len());
            ui.button(foot.cut_right(120.0), None, tr("Go on"), Kind::Main, Act::Go);
            foot.cut_right(10.0);
            ui.button(foot.cut_right(100.0), None, tr("Cancel"), Kind::Normal, Act::Cancel);
        }
        Sheet::ForGood { items, no_bin } => {
            title(ui, tr("Delete for good?"), if *no_bin { tr("This place has no Recycle Bin. This cannot be undone.") } else { tr("This cannot be undone.") });
            ui.list(SHEET, a, 30.0, items.len());
            // The one that harms nobody is where the hand expects the other.
            ui.button(foot.cut_right(100.0), None, tr("Cancel"), Kind::Main, Act::Cancel);
            foot.cut_right(10.0);
            ui.button(foot.cut_right(150.0), Some('\u{E74D}'), tr("Delete for good"), Kind::Danger, Act::Go);
        }
        Sheet::Problems(l) => {
            title(ui, &plural(l.len() as u64, "thing did not work", "things did not work"), tr("Nothing was lost."));
            ui.list(SHEET, a, 48.0, l.len());
            ui.button(foot.cut_right(100.0), None, tr("Close"), Kind::Main, Act::Cancel);
        }
    }
}
fn sheet_row(f: &Files, i: usize, r: Rect, ui: &mut Ui<Act>) {
    let c = ui.c;
    match &f.sheet {
        Some(Sheet::Taken { rows, .. }) => {
            let Some(t) = rows.get(i) else { return };
            let mut q = r.inset(0.0, 3.0);
            q.cut_right(12.0);
            for (l, a) in [(tr("Replace"), Answer::Replace), (tr("Keep both"), Answer::KeepBoth), (tr("Skip"), Answer::Skip)] {
                let w = ui.p.measure(l, 12.5, 600) + 30.0;
                let b = q.cut_right(w).inset(2.0, 10.0);
                if a == Answer::Replace && !t.replace {
                    ui.center(l, b, 12.5, 400, c.faint.alpha(0.2));
                    continue;
                }
                let on = t.answer == a;
                ui.p.fill(b, b.h / 2.0, if on { c.accent } else { c.track });
                ui.center(l, b, 12.5, 600, if on { c.on_accent } else { c.text });
                ui.spot(b, l, Some(b.h / 2.0), Act::Answer(i, a));
            }
            q.cut_right(12.0);
            ui.text(&t.name, rect(q.x, q.y + 5.0, q.w, 20.0), 13.5, 600, c.text);
            let say = |(n, when): (u64, i64)| format!("{}, {}", size(n), disk::when(when));
            ui.text(&tr("New: {}   There: {}").replacen("{}", &say(t.mine), 1).replacen("{}", &say(t.theirs), 1), rect(q.x, q.y + 26.0, q.w, 18.0), 12.0, 400, c.dim);
        }
        Some(Sheet::ForGood { items, .. }) => {
            if let Some(p) = items.get(i) {
                ui.text(&p.to_string_lossy(), r, 13.0, 400, c.text);
            }
        }
        Some(Sheet::Problems(l)) => {
            if let Some((p, why)) = l.get(i) {
                ui.p.fill(rect(r.x + 2.0, r.y + 9.0, 5.0, 14.0), 2.5, c.bad);
                ui.text(&crate::names::shown(p), rect(r.x + 20.0, r.y + 4.0, r.w - 24.0, 20.0), 13.5, 600, c.text);
                ui.text(&said(why), rect(r.x + 20.0, r.y + 24.0, r.w - 24.0, 18.0), 12.5, 400, c.dim);
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_as_many_tiles_as_the_list_counts() {
        for w in (420..2600).step_by(7).map(|w| w as f32) {
            assert_eq!(columns(true, w), tiles(w - side(w)), "{w}");
        }
    }
}
