//! What the window looks like, and the threads that tell it what is going on.
use crate::model::*;
use crate::open::{arrived, other, quit, Signal};
use skew_compose::{Align, Bitmap, TextStyle};
use skew_core::color::Color;
use skew_core::i18n::{plural, tr};
use skew_core::procs::{percent, By, Care, Group, History, Id, Kind, Proc, Row};
use skew_core::{rect, Rect};
use skew_platform::image::Pixels;
use skew_platform::procs::{self, Ended, Looker};
use skew_platform::{stats, util, wins};
use skew_window::{design, head, run, size, snapshot, App, Button, Cx, How, Item, Kind as Look, Link, Options, Ui};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::Result;

const SIZE: (f32, f32) = (860.0, 660.0);
const ROW: f32 = 36.0;
/// How high a line is.
fn row() -> f32 {
    if design().classic() {
        ROW
    } else {
        design().kit().row_high + 2.0
    }
}
const LIST: &str = "processes";
const FIND: &str = "find";
/// How often everything is looked at.
const TURN: Duration = Duration::from_millis(1000);
/// Names and pictures found within this time appear together.
const TOGETHER: Duration = Duration::from_millis(300);
/// As long as the pointer has moved this short a time ago, rows stay where they are.
const HOLD: Duration = Duration::from_secs(3);

mod g {
    pub const SEARCH: char = '\u{E721}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const RIGHT: char = '\u{E76C}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const STOP: char = '\u{E71A}';
    pub const SHIELD: char = '\u{EA18}';
    pub const SPEED: char = '\u{EC4A}';
}

pub enum Msg {
    Looked(Vec<Proc>),
    Windows(HashMap<u32, Windows>),
    Read(Reading),
    Known(Vec<(String, String, Option<Pixels>)>),
    Ended(Outcome),
    /// Come to the front.
    Front,
}

/// Lets the threads that look around sleep while nobody sees what they find.
#[derive(Default)]
struct Pace {
    state: Mutex<(bool, u64)>,
    bell: Condvar,
}
impl Pace {
    fn shown(&self, on: bool) {
        self.state.lock().unwrap().0 = on;
        self.bell.notify_all();
    }
    /// Look again now.
    fn ring(&self) {
        self.state.lock().unwrap().1 += 1;
        self.bell.notify_all();
    }
    /// Wait for the next turn. `true` if there was a break.
    fn next(&self, time: Duration) -> bool {
        let s = self.state.lock().unwrap();
        let rung = s.1;
        let (s, _) = self.bell.wait_timeout_while(s, time, |s| s.0 && s.1 == rung).unwrap();
        let paused = !s.0;
        drop(self.bell.wait_while(s, |s| !s.0).unwrap());
        paused
    }
}

type Shown = (char, &'static str, String, String, Vec<f32>, By);

struct Tasks {
    m: Model,
    icons: HashMap<String, Option<Rc<Bitmap>>>,
    asked: HashSet<String>,
    ask: Sender<String>,
    pace: Arc<Pace>,
    first: bool,
}

impl Tasks {
    fn new(ask: Sender<String>, pace: Arc<Pace>) -> Tasks {
        let me = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        Tasks { m: Model::new(procs::windows_folder(), me), icons: HashMap::new(), asked: HashSet::new(), ask, pace, first: true }
    }
    /// Ask for the names and pictures of programs that are new here.
    fn wonder(&mut self) {
        for g in self.m.groups.iter().filter(|g| !g.path.is_empty()) {
            if self.asked.insert(g.path.clone()) {
                let _ = self.ask.send(g.path.clone());
            }
        }
    }
    fn carry_out(&mut self, d: Do, cx: &mut Cx<Self>) {
        let pace = self.pace.clone();
        match d {
            Do::Nothing => {}
            Do::Close(v) => v.into_iter().for_each(wins::close),
            Do::End(ids) => cx.link().work(move |l| finish(&l, &pace, ids.into_iter().map(procs::end).collect())),
            Do::Desktop(ids) => cx.link().work(move |l| finish(&l, &pace, ids.into_iter().map(procs::restart_desktop).collect())),
            Do::Quit => cx.link().work(move |_| {
                quit();
                pace.ring();
            }),
            Do::AsAdmin(ids) => cx.link().work(move |_| {
                let list: Vec<String> = ids.iter().map(|i| format!("{}:{}", i.pid, i.born)).collect();
                if let Ok(exe) = std::env::current_exe() {
                    // Windows asks first. What came of it is in the list a moment later.
                    util::run(&exe.to_string_lossy(), &format!("--tasks --end {}", list.join(" ")), true);
                }
                std::thread::sleep(Duration::from_millis(300));
                pace.ring();
            }),
            Do::Reveal(p) => cx.link().work(move |_| util::reveal(&p)),
            Do::Other => cx.link().work(|_| other()),
        }
    }
}
fn finish(l: &Link<Msg>, pace: &Pace, all: Vec<Ended>) {
    let worst = all.into_iter().map(|e| match e {
        Ended::Done | Ended::Gone => Outcome::Done,
        Ended::Stuck => Outcome::Stuck,
        Ended::Vital => Outcome::Vital,
        Ended::Denied => Outcome::Denied,
    });
    l.send(Msg::Ended(worst.max().unwrap_or(Outcome::Done)));
    pace.ring();
}

/// Name, processor, memory, data.
fn columns(r: Rect) -> [Rect; 4] {
    let mut a = r.inset(14.0, 0.0);
    let moved = a.cut_right(104.0);
    let memory = a.cut_right(96.0);
    let cpu = a.cut_right(88.0);
    [a, cpu, memory, moved]
}

impl App for Tasks {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        tr("Task Manager").into()
    }

    fn draw(&self, ui: &mut Ui<Act>) {
        if !ui.classic() {
            return self.themed(ui);
        }
        let (m, c) = (&self.m, ui.c);
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head())).inset(20.0, 0.0);
        let title = tr("Task Manager");
        let w = ui.p.measure(title, 15.0, 600) + 24.0;
        ui.text(title, top.cut_left(w), 15.0, 600, c.text);
        ui.field(top.cut_left(280.0).inset(0.0, 9.0), FIND, tr("Search by name or number"), Some(g::SEARCH));

        self.meters(ui, a.cut_top(112.0).inset(20.0, 0.0));
        a.cut_top(10.0);

        let mut bar = a.cut_top(34.0).inset(20.0, 0.0);
        let count: usize = m.groups.iter().map(|g| g.procs.len()).sum();
        let mut x = bar.x;
        for (label, kind) in [(tr("All"), None), (tr("Apps"), Some(Kind::App)), (tr("Background"), Some(Kind::Background)), ("Windows", Some(Kind::Windows))] {
            let on = m.kind == kind;
            let r = rect(x, bar.y + 3.0, ui.p.measure(label, 12.5, 600) + 30.0, 28.0);
            if on {
                ui.p.fill(r, r.h / 2.0, c.raised);
            }
            ui.center(label, r, 12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
            ui.spot(r, label, Some(r.h / 2.0), Act::Kind(kind));
            x = r.right() + 2.0;
        }
        if count > 0 {
            ui.right(&plural(count as u64, "process", "processes"), bar.cut_right(200.0), 12.0, 400, c.faint);
        }

        let foot = a.cut_bottom(68.0).inset(20.0, 8.0);
        let head = a.cut_top(30.0).inset(8.0, 0.0);
        self.headings(ui, head);
        let list = rect(a.x + 8.0, a.y, a.w - 16.0, a.h);
        if m.rows.is_empty() && !m.groups.is_empty() {
            ui.center(tr("Nothing matches"), list, 13.0, 400, c.faint);
        }
        ui.list(LIST, list, row(), m.rows.len());
        self.foot(ui, foot);
    }

    fn row(&self, _: skew_window::Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        let (m, c) = (&self.m, ui.c);
        let Some(row) = m.rows.get(i).copied() else { return };
        let pick = m.pick(row);
        let on = m.chosen.as_ref() == Some(&pick);
        let q = r.inset(4.0, 1.0);
        let round = if ui.classic() { 9.0 } else { ui.kit().row };
        if on {
            ui.p.fill(q, round, ui.chosen());
        }
        let [name, cells @ ..] = columns(q);
        match row {
            Row::Group(n) => {
                let g = &m.groups[n];
                ui.spot(q, &g.name, Some(round), Act::Choose(pick));
                let mut a = name;
                let fold = a.cut_left(20.0);
                if g.procs.len() > 1 {
                    let open = m.open.contains(&g.key);
                    ui.p.icon(if open { g::DOWN } else { g::RIGHT }, fold, 9.0, c.dim);
                    ui.spot(rect(q.x, q.y, fold.right() - q.x + 4.0, q.h), &g.name, None, Act::Toggle(g.key.clone()));
                }
                if on {
                    self.tools(ui, &mut a);
                }
                let side = if ui.classic() { 20.0 } else { 26.0 };
                let icon = a.cut_left(side).center(side, side);
                ui.picture(self.icons.get(&g.path).and_then(|b| b.as_deref()), &g.name, icon);
                a.cut_left(12.0);
                let w = ui.p.measure(&g.name, 13.0, 500).min(a.w);
                ui.text(&g.name, a, 13.0, 500, c.text);
                a.cut_left(w + 8.0);
                if g.stuck {
                    ui.text(tr("Not responding"), a, 12.0, 600, c.bad);
                } else if g.procs.len() > 1 {
                    ui.text(&g.procs.len().to_string(), a, 12.0, 400, c.faint);
                }
                self.numbers(ui, cells, (g.cpu, g.memory, g.moved), c.text);
            }
            Row::Proc(n, k) => {
                let (g, p) = (&m.groups[n], &m.groups[n].procs[k]);
                ui.spot(q, &format!("{} {}", g.name, p.id.pid), Some(round), Act::Choose(pick));
                let mut a = name;
                a.cut_left(if ui.classic() { 52.0 } else { 58.0 });
                if on {
                    self.tools(ui, &mut a);
                }
                let w = ui.p.measure(&p.name, 12.5, 400).min(a.w);
                ui.text(&p.name, a, 12.5, 400, c.dim);
                a.cut_left(w + 8.0);
                ui.text(&p.id.pid.to_string(), a, 12.0, 400, c.faint);
                self.numbers(ui, cells, (p.cpu, p.memory, p.moved), c.dim);
            }
        }
    }

    fn act(&mut self, a: Act, how: How, cx: &mut Cx<Self>) {
        let chosen = matches!(a, Act::Choose(_));
        if let (Act::Choose(p), true) = (&a, how.double) {
            let k = p.key().to_string();
            return self.act(Act::Toggle(k), How::default(), cx);
        }
        if matches!(a, Act::Sort(_) | Act::Kind(_)) {
            cx.rewind(LIST);
        }
        let d = self.m.act(a);
        self.carry_out(d, cx);
        if chosen && how.button == Button::Right {
            let end = Item::new(g::STOP, tr("End task"), Act::End).hint("Del");
            let mut v = vec![if self.m.care() == Care::Never { Item::Off(tr("End task").into()) } else { end }];
            if self.m.group().is_some_and(|g| !g.path.is_empty()) {
                v.push(Item::new(g::FOLDER, tr("Show in folder"), Act::Reveal));
            }
            v.extend([Item::Line, Item::new(g::SPEED, tr("Task Manager of Windows"), Act::Other)]);
            cx.menu(how.at, v);
        }
    }

    fn key(&mut self, k: skew_window::Key, cx: &mut Cx<Self>) -> bool {
        const PAGE: isize = 10;
        let to = match k.code {
            0x26 => self.m.step(-1),
            0x28 => self.m.step(1),
            0x21 => self.m.step(-PAGE),
            0x22 => self.m.step(PAGE),
            0x24 => self.m.step(isize::MIN / 2),
            0x23 => self.m.step(isize::MAX / 2),
            0x25 | 0x27 => {
                self.m.fold(k.code == 0x27);
                self.m.at()
            }
            0x2E => {
                let d = self.m.act(Act::End);
                self.carry_out(d, cx);
                None
            }
            0x1B if self.m.armed || self.m.note.is_some() => {
                self.m.act(Act::Cancel);
                None
            }
            0x1B if !self.m.query.is_empty() => {
                cx.set_text(FIND, "");
                self.m.search("");
                None
            }
            // Ctrl+F.
            0x46 if k.mods.ctrl => {
                cx.focus(Some(FIND));
                None
            }
            _ => return false,
        };
        if let Some(i) = to {
            // From the search to what it found. Otherwise Delete would go on deleting letters.
            cx.focus(None);
            cx.see(LIST, i);
        }
        true
    }

    fn typed(&mut self, _: skew_window::Id, text: &str, cx: &mut Cx<Self>) {
        self.m.search(text);
        cx.rewind(LIST);
    }

    fn message(&mut self, msg: Msg, cx: &mut Cx<Self>) {
        match msg {
            Msg::Looked(v) => {
                let hold = cx.over() == Some(LIST) && cx.pointer().1 < HOLD;
                self.m.looked(v, hold);
                self.wonder();
                if std::mem::take(&mut self.first) {
                    util::foreground(util::hwnd(cx.window()));
                    arrived();
                }
            }
            // Both come with the next look at the processes, which is never far.
            Msg::Windows(w) => {
                self.m.seen(w);
                cx.still();
            }
            Msg::Read(r) => {
                self.m.read(r);
                cx.still();
            }
            Msg::Known(all) => {
                for (path, name, icon) in all {
                    self.icons.insert(path.clone(), icon.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                    self.m.named(path, name);
                }
            }
            Msg::Ended(o) => self.m.ended(o),
            Msg::Front => {
                wins::activate(cx.window());
                arrived();
                cx.still();
            }
        }
    }

    fn shown(&mut self, on: bool, cx: &mut Cx<Self>) {
        self.pace.shown(on);
        cx.still();
    }
}

impl Tasks {
    /// The same window in the themes: cards for the readings, and what can be done with a line in the line itself.
    fn themed(&self, ui: &mut Ui<Act>) {
        let (m, c, pad) = (&self.m, ui.c, ui.pad());
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head())).inset(pad, 0.0);
        ui.name(&mut top, tr("Task Manager"));
        let kinds = [(tr("All"), None), (tr("Apps"), Some(Kind::App)), (tr("Background"), Some(Kind::Background)), ("Windows", Some(Kind::Windows))];
        let kinds = kinds.map(|(label, kind)| (label, m.kind == kind, Act::Kind(kind)));
        let (w, high) = (ui.choice_width(&kinds), ui.kit().button);
        // In a small window the choice goes below.
        let fits = top.w > w + 150.0;
        let find = top.cut_right(if fits { (top.w - w - 10.0).min(210.0) } else { top.w.min(240.0) });
        ui.field(find.center(find.w, high), FIND, tr("Search by name or number"), Some(g::SEARCH));
        if fits {
            top.cut_right(10.0);
            ui.choice(top.cut_right(w).center(w, high), &kinds);
        } else {
            let r = a.cut_top(high + 12.0);
            ui.choice(rect(r.x + pad, r.y + 6.0, w, high), &kinds);
        }
        a.cut_top(if head() > 52.0 { 4.0 } else { 14.0 });
        let high = if a.h > 420.0 { 132.0 } else { 96.0 };
        self.cards(ui, a.cut_top(high).inset(pad, 0.0));
        a.cut_top(6.0);
        let edge = pad - 4.0;
        if m.says().is_some() && m.group().is_some() {
            let foot = a.cut_bottom(80.0);
            let foot = rect(pad, foot.y + 4.0, foot.w - 2.0 * pad, 64.0);
            ui.card(foot);
            self.foot(ui, foot.inset(18.0, 6.0));
        } else {
            a.cut_bottom(10.0);
        }
        self.headings(ui, a.cut_top(32.0).inset(edge, 0.0));
        let list = rect(a.x + edge, a.y, a.w - 2.0 * edge, a.h);
        if m.rows.is_empty() && !m.groups.is_empty() {
            ui.center(tr("Nothing matches"), list, 13.0, 400, c.faint);
        }
        ui.list(LIST, list, row(), m.rows.len());
    }
    /// What can be done with the chosen line, at the end of its name.
    fn tools(&self, ui: &mut Ui<Act>, a: &mut Rect) {
        // The words below have the same buttons.
        if ui.classic() || self.m.says().is_some() {
            return;
        }
        let high = ui.kit().row_high - 12.0;
        if self.m.care() != Care::Never {
            let label = tr("End task");
            let w = ui.p.measure(label, 13.0, 600) + 30.0;
            ui.button(a.cut_right(w).center(w, high), None, label, Look::Main, Act::End);
            a.cut_right(4.0);
        }
        if self.m.group().is_some_and(|g| !g.path.is_empty()) {
            ui.icon_button(a.cut_right(high).center(high, high), g::FOLDER, tr("Show in folder"), Act::Reveal);
            a.cut_right(6.0);
        }
    }
    fn cards(&self, ui: &mut Ui<Act>, r: Rect) {
        let c = ui.c;
        for (cell, (_, label, value, more, v, by)) in r.columns(4, 12.0).into_iter().zip(self.readings()) {
            let on = self.m.by == by;
            ui.card(cell);
            let mut a = cell.inset(18.0, 14.0);
            ui.text(label, a.cut_top(18.0), 12.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
            let mut big = a.cut_top(32.0);
            // A long number gets smaller before it is cut off.
            let size = (24.0 * big.w / ui.p.measure(&value, 24.0, 600).max(1.0)).clamp(15.0, 24.0);
            let w = ui.p.measure(&value, size, 600);
            ui.text(&value, big, size, 600, c.text);
            big.cut_left(w + 8.0);
            if ui.p.measure(&more, 12.0, 400) <= big.w {
                ui.text(&more, big.offset(0.0, 3.0), 12.0, 400, c.faint);
            }
            a.cut_top(4.0);
            let part = a.w * v.len().saturating_sub(1) as f32 / (History::LEN - 1) as f32;
            ui.p.chart(rect(a.right() - part, a.y, part, a.h), &v, 1.6, if on { c.accent } else { c.dim }, true);
            ui.spot(cell, format!("{label}, {value} {more}").trim_end(), Some(ui.kit().card), Act::Sort(by));
        }
    }
    /// A sign, a name, the number, more about it, the graph, and what a click sorts by.
    fn readings(&self) -> [Shown; 4] {
        let (m, now) = (&self.m, &self.m.now);
        let net = now.down + now.up;
        let zero = |s: String| if s.is_empty() { format!("{}/s", bytes(0)) } else { s };
        // A quiet line is not blown up to a mountain: a megabit per second is the least a graph shows.
        let lines = m.graphs.net.top(125_000.0);
        [
            (g::CPU, tr("Processor"), percent(now.cpu), String::new(), m.graphs.cpu.of(1.0), By::Cpu),
            (
                g::MEMORY,
                tr("Memory"),
                percent(now.used as f32 / now.total.max(1) as f32),
                tr("{} of {}").replacen("{}", &bytes(now.used), 1).replacen("{}", &bytes(now.total), 1),
                m.graphs.memory.of(1.0),
                By::Memory,
            ),
            (g::DISK, tr("Disk"), percent(now.disk), String::new(), m.graphs.disk.of(1.0), By::Moved),
            (g::NETWORK, tr("Network"), zero(speed(net)), String::new(), m.graphs.net.of(lines), By::Moved),
        ]
    }
    /// The whole computer in four readings. A click sorts the list by what is shown there.
    fn meters(&self, ui: &mut Ui<Act>, r: Rect) {
        let (m, c) = (&self.m, ui.c);
        let cells = r.columns(4, 18.0);
        for (i, ((glyph, label, value, more, v, by), cell)) in self.readings().into_iter().zip(cells).enumerate() {
            if i > 0 {
                ui.p.fill(rect(cell.x - 9.5, r.cy() - 24.0, 1.0, 34.0), 0.5, c.line);
            }
            let on = m.by == by;
            let col = if on { c.accent } else { c.dim };
            // The first one begins where everything else in the window does.
            let mut a = cell.inset(0.0, 6.0);
            let mut head = a.cut_top(18.0);
            ui.p.icon(glyph, head.cut_left(16.0), 13.0, col);
            head.cut_left(7.0);
            ui.text(label, head, 12.5, 400, c.dim);
            let mut big = a.cut_top(32.0);
            let w = ui.p.measure(&value, 22.0, 600);
            ui.text(&value, big, 22.0, 600, c.text);
            big.cut_left(w + 8.0);
            if ui.p.measure(&more, 11.5, 400) <= big.w {
                ui.text(&more, big.offset(0.0, 3.0), 11.5, 400, c.faint);
            }
            a.cut_top(4.0);
            // New readings come in at the right, however many there are.
            let part = a.w * v.len().saturating_sub(1) as f32 / (History::LEN - 1) as f32;
            ui.p.fill(rect(a.x, a.bottom() - 1.0, a.w, 1.0), 0.5, c.line);
            ui.p.chart(rect(a.right() - part, a.y + 1.0, part, a.h - 2.0), &v, 1.6, col, on);
            // Who cannot see the graphs hears the numbers.
            ui.spot(cell, format!("{label}, {value} {more}").trim_end(), Some(12.0), Act::Sort(by));
        }
    }
    fn headings(&self, ui: &mut Ui<Act>, r: Rect) {
        let (m, c) = (&self.m, ui.c);
        let [mut name, cpu, memory, moved] = columns(r.inset(4.0, 0.0));
        name.cut_left(20.0);
        for (i, (cell, label, by)) in [(name, tr("Name"), By::Name), (cpu, tr("Processor"), By::Cpu), (memory, tr("Memory"), By::Memory), (moved, tr("Data"), By::Moved)].into_iter().enumerate() {
            let on = m.by == by;
            let (ink, weight) = if on { (c.text, 600) } else { (c.dim, 400) };
            let w = ui.p.measure(label, 12.0, weight);
            let text = if i == 0 { rect(cell.x, cell.y, w + 1.0, cell.h) } else { rect(cell.right() - w - 1.0, cell.y, w + 1.0, cell.h) };
            ui.text(label, text, 12.0, weight, ink);
            if on {
                // Names go down from A, numbers from the largest.
                let up = m.back != (by == By::Name);
                let at = if i == 0 { text.right() + 4.0 } else { text.x - 14.0 };
                ui.p.icon(if up { g::UP } else { g::DOWN }, rect(at, cell.y, 10.0, cell.h), 8.0, c.accent);
            }
            let hit = if i == 0 { rect(cell.x - 6.0, cell.y + 3.0, w + 30.0, cell.h - 6.0) } else { rect(cell.x + 8.0, cell.y + 3.0, cell.w, cell.h - 6.0) };
            ui.spot(hit, label, Some(7.0), Act::Sort(by));
        }
    }
    /// The numbers of one line. The more it takes, the more its place glows.
    fn numbers(&self, ui: &Ui<Act>, cells: [Rect; 3], (cpu, memory, moved): (f32, u64, f64), ink: Color) {
        let c = ui.c;
        let heat = [cpu * 1.5, memory as f32 / self.m.now.total.max(1 << 30) as f32 * 3.0, (moved / 60e6) as f32];
        let zero = percent(0.0);
        let texts = [Some(percent(cpu)).filter(|s| *s != zero).unwrap_or_default(), bytes(memory), speed(moved)];
        for ((cell, heat), text) in cells.into_iter().zip(heat).zip(texts) {
            if heat > 0.04 && c.design.coloured() {
                ui.p.fill(rect(cell.x + 12.0, cell.y + 4.0, cell.w - 4.0, cell.h - 8.0), 9.0, c.accent.alpha((heat * 0.7).clamp(0.08, 0.55)));
            }
            ui.right(&text, cell, 12.5, if heat > 0.25 { 600 } else { 400 }, ink);
        }
    }
    fn foot(&self, ui: &mut Ui<Act>, r: Rect) {
        let (m, c) = (&self.m, ui.c);
        let Some(g) = m.group() else { return };
        let whole = r;
        let mut r = r.inset(0.0, 8.0);
        let care = m.care();
        if care != Care::Never {
            let (glyph, label, act) = if m.note == Some(Note::Denied) {
                (g::SHIELD, tr("As administrator"), Act::AsAdmin)
            } else if m.armed || m.note == Some(Note::Asked) {
                (g::STOP, tr("End anyway"), Act::End)
            } else {
                (g::STOP, tr("End task"), Act::End)
            };
            let w = ui.p.measure(label, 13.0, 600) + 60.0;
            ui.button(r.cut_right(w), Some(glyph), label, Look::Danger, act);
            r.cut_right(8.0);
        }
        if m.armed {
            let label = tr("Cancel");
            let w = ui.p.measure(label, 13.0, 600) + 44.0;
            ui.button(r.cut_right(w), None, label, Look::Normal, Act::Cancel);
            r.cut_right(8.0);
        } else if !g.path.is_empty() && m.note.is_none() {
            let label = tr("Show in folder");
            let w = ui.p.measure(label, 13.0, 600) + 60.0;
            ui.button(r.cut_right(w), Some(g::FOLDER), label, Look::Normal, Act::Reveal);
            r.cut_right(8.0);
        }
        r.cut_right(8.0);
        let name = match &m.chosen {
            Some(p) => match p {
                Pick::Proc(_, id) => format!("{} · {}", g.name, id.pid),
                Pick::Group(_) => g.name.clone(),
            },
            None => return,
        };
        match m.says() {
            Some(s) => {
                // One line where there is room, two where there is not.
                let high = ui.p.height(s, 12.0, 400, r.w).min(33.0);
                let top = whole.cy() - (18.0 + high) / 2.0;
                ui.text(&name, rect(r.x, top, r.w, 18.0), 13.0, 600, c.text);
                let color = if m.armed || m.note.is_some() { c.warn } else { c.dim };
                ui.p.text(s, rect(r.x, top + 18.0, r.w, high + 1.0), TextStyle { size: 12.0, weight: 400, align: Align::Left, color, wrap: true });
            }
            None => ui.text(&name, r, 13.0, 600, c.text),
        }
    }
}

/// Which processes have windows people know about.
fn windows(l: &wins::Lister) -> HashMap<u32, Windows> {
    let mut out: HashMap<u32, Windows> = HashMap::new();
    for w in l.list() {
        let e = out.entry(w.pid).or_default();
        e.hung |= wins::hung(w.hwnd);
        e.list.push(w.hwnd);
    }
    out
}

/// Each kind of question has a thread to itself: a disk that does not answer must not hold up the list of processes.
fn watch(l: &Link<Msg>, pace: &Arc<Pace>, names: std::sync::mpsc::Receiver<String>) {
    let (link, p) = (l.clone(), pace.clone());
    util::thread("processes", move || {
        let mut looker = Looker::default();
        // Two quick looks, as one alone knows no loads.
        let mut wait = Duration::from_millis(250);
        while link.send(Msg::Looked(looker.look())) {
            if p.next(wait) {
                looker.rest();
                looker.look();
                std::thread::sleep(Duration::from_millis(250));
            }
            wait = TURN;
        }
    });
    let (link, p) = (l.clone(), pace.clone());
    util::thread("windows", move || {
        let l = wins::Lister::default();
        while link.send(Msg::Windows(windows(&l))) {
            p.next(TURN);
        }
    });
    let (link, p) = (l.clone(), pace.clone());
    util::thread("load", move || {
        let mut s = stats::Sampler::default();
        s.sample(true, true, true);
        std::thread::sleep(Duration::from_millis(200));
        loop {
            let v = s.sample(true, true, true);
            let disk = v.disks.iter().map(|d| d.busy).fold(0.0, f32::max);
            if !link.send(Msg::Read(Reading { cpu: v.cpu, used: v.mem_used, total: v.mem_total, disk, down: v.down, up: v.up })) {
                return;
            }
            if p.next(TURN) {
                s = stats::Sampler::default();
                s.sample(true, true, true);
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
    let link = l.clone();
    util::thread("names", move || {
        // Several at once: each message paints the window anew, and fifty paintings in a row make Direct3D hold on to 20 MB.
        let (mut found, mut since) = (vec![], Instant::now());
        loop {
            let next = if found.is_empty() { names.recv().ok() } else { names.try_recv().ok() };
            if found.is_empty() {
                since = Instant::now();
            }
            let more = next.is_some();
            if let Some(path) = next {
                let icon = procs::icon(&path, 40);
                found.push((path.clone(), wins::describe(&path), icon));
            }
            if found.is_empty() || (!more || since.elapsed() > TOGETHER) && !link.send(Msg::Known(std::mem::take(&mut found))) {
                return;
            }
        }
    });
}

/// Show the window until it is closed. `front`: somebody asks for it once more.
pub fn show(front: Signal) -> Result<()> {
    let o = Options { name: "Skew.Tasks", size: SIZE, least: (600.0, 420.0) };
    run(o, |l| {
        let pace = Arc::new(Pace::default());
        pace.shown(true);
        let (ask, names) = channel();
        watch(&l, &pace, names);
        util::thread("front", move || while front.wait(None) && l.send(Msg::Front) {});
        Tasks::new(ask, pace)
    })
}

/// `file.png [light] [language] [what]`, with numbers that nobody's computer has.
pub fn picture(args: &[String]) -> Result<()> {
    let has = |s: &str| args.iter().any(|a| a == s);
    skew_core::i18n::set_language(args.iter().find(|a| skew_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
    let (ask, _names) = channel();
    let mut t = Tasks::new(ask, Default::default());
    let w = |s: &str| format!(r"C:\Windows\{s}");
    let p = |s: &str| format!(r"C:\Program Files\{s}");
    // Path, name, load, megabytes, kilobytes per second, processes, windows.
    type Made = (String, &'static str, f32, u64, f64, u32, bool);
    let made: Vec<Made> = vec![
        (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".into(), "Microsoft Edge", 0.182, 1840, 5200.0, 14, true),
        (p(r"Studio\studio.exe"), "Film Studio", 0.314, 3120, 48000.0, 3, true),
        (w("explorer.exe"), "Windows Explorer", 0.011, 212, 90.0, 1, true),
        (w(r"System32\notepad.exe"), "Notepad", 0.0, 38, 0.0, 1, true),
        (p(r"Notes\notes.exe"), "Notes", 0.0, 164, 0.0, 1, true),
        (p(r"Sync\sync.exe"), "Cloud Sync", 0.027, 141, 2300.0, 2, false),
        (p(r"Chat\chat.exe"), "Chat", 0.009, 402, 12.0, 6, false),
        (w(r"System32\svchost.exe"), "Host Process for Windows Services", 0.014, 690, 160.0, 71, false),
        (w(r"System32\dwm.exe"), "Desktop Window Manager", 0.036, 128, 0.0, 1, false),
        (w(r"System32\lsass.exe"), "Local Security Authority Process", 0.002, 21, 3.0, 1, false),
        (w(r"System32\SearchIndexer.exe"), "Microsoft Windows Search Indexer", 0.006, 74, 700.0, 1, false),
        (w(r"System32\spoolsv.exe"), "Spooler SubSystem App", 0.0, 9, 0.0, 1, false),
        (w(r"System32\audiodg.exe"), "Windows Audio Device Graph Isolation", 0.004, 16, 0.0, 1, false),
    ];
    let (mut all, mut wins) = (vec![], HashMap::new());
    for (i, (path, _, cpu, mb, kb, n, app)) in made.iter().enumerate() {
        for k in 0..*n {
            let pid = 1000 + i as u32 * 400 + k * 4;
            // The first ones take most of it.
            let part = |all: f64| if *n == 1 { all } else { all * 0.5f64.powi(k as i32 + 1) * 1.02 };
            all.push(Proc {
                parent: 0,
                id: Id { pid, born: 1 },
                name: path.rsplit('\\').next().unwrap().into(),
                path: path.clone(),
                cpu: part(*cpu as f64) as f32,
                memory: (part(*mb as f64) * 1048576.0) as u64,
                moved: part(kb * 1024.0),
            });
            if *app && k == 0 {
                wins.insert(pid, Windows { list: vec![1], hung: path.contains("Notes") });
            }
        }
    }
    let gb = 1u64 << 30;
    for i in 0..60 {
        let x = i as f32 / 6.0;
        let up = ((i as f32 - 34.0) / 8.0).clamp(0.0, 1.0);
        t.m.read(Reading {
            cpu: 0.16 + 0.05 * (x * 2.3).sin() + 0.03 * (x * 5.1).cos() + 0.42 * up,
            used: 7 * gb + (2.4 * up * gb as f32) as u64,
            total: 16 * gb,
            disk: (0.06 + 0.05 * (x * 3.7).sin() + 0.3 * up * (0.7 + 0.3 * (x * 6.0).sin())).max(0.01),
            down: 900e3 + 700e3 * (x * 1.7).sin().max(-0.9) as f64 + 5e6 * up as f64,
            up: 90e3,
        });
    }
    t.m.seen(wins);
    t.m.looked(all, false);
    for g in made {
        let icon = procs::icon(&g.0, 64).map(|p| Bitmap::new(p.w, p.h, p.bgra));
        t.icons.insert(g.0.clone(), icon);
        t.m.named(g.0, g.1.into());
    }
    let find = |t: &Tasks, s: &str| t.m.groups.iter().find(|g: &&Group| g.name == s).map(|g| g.key.clone()).unwrap_or_default();
    let k = find(&t, "Microsoft Edge");
    if has("open") {
        t.m.act(Act::Toggle(k));
        t.m.act(Act::Choose(Pick::Group(find(&t, "Local Security Authority Process"))));
    } else if has("warn") {
        t.m.act(Act::Choose(Pick::Group(find(&t, "Desktop Window Manager"))));
        t.m.act(Act::End);
    } else {
        t.m.act(Act::Choose(Pick::Group(k)));
    }
    let size = if has("small") { (600.0, 420.0) } else { size(SIZE) };
    skew_platform::image::save_png(args.first().map_or("tasks.png", |s| s.as_str()).as_ref(), &snapshot(&t, size, 2.0, !has("light"), 0.0)?)
}
