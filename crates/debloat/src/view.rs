//! What the window looks like.
use crate::model::*;
use crate::work;
use skew_compose::{Align, Bitmap, TextStyle};
use skew_core::color::Color;
use skew_core::debloat::*;
use skew_core::i18n::{plural, tr};
use skew_core::{rect, Rect};
use skew_platform::image::{self, Pixels};
use skew_platform::{apps, util};
use skew_window::{design, head, run, size, snapshot, App, Cx, How, Kind as Look, Link, Options, Ui};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use windows::core::Result;

const SIZE: (f32, f32) = (980.0, 680.0);
const LEAST: (f32, f32) = (760.0, 480.0);
const ROW: f32 = 40.0;
const SIDE: f32 = 336.0;
/// The list at the left, which only the themes have.
const PAGES: f32 = 230.0;
fn row() -> f32 {
    if design().classic() {
        ROW
    } else {
        design().kit().row_high + 2.0
    }
}
/// How many apps the question names.
const NAMES: usize = 8;
/// Every page has a list of its own, so each keeps its place.
const LISTS: [&str; 4] = ["changes", "review", "apps", "undo"];

pub const TITLE: &str = "Debloat";

mod g {
    pub const SHIELD: char = '\u{EA18}';
    pub const WARN: char = '\u{E7BA}';
    pub const CLOCK: char = '\u{E823}';
    pub const UNDO: char = '\u{E7A7}';
    pub const BIN: char = '\u{E74D}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E72A}';
    pub const STORE: char = '\u{E719}';
    pub const ALL: char = '\u{E71D}';
}

pub enum Msg {
    States(HashMap<&'static str, State>),
    Packages(Vec<Package>, Vec<Removed>),
    Icon(String, Pixels),
    Finished { jobs: Vec<(&'static str, Job)>, states: HashMap<&'static str, State>, declined: bool, left: bool },
    Gone(bool),
}

struct Debloat {
    m: Model,
    icons: HashMap<String, Rc<Bitmap>>,
    asked: HashSet<String>,
}

fn look_at_apps(l: &Link<Msg>) {
    l.work(|l| {
        // Only this thread waits for the shell, which needs COM.
        util::thread("apps", move || {
            l.send(Msg::Packages(work::packages(), work::removed()));
        });
    });
}

impl Debloat {
    fn new() -> Debloat {
        Debloat { m: Model::default(), icons: HashMap::new(), asked: HashSet::new() }
    }
    fn list(&self) -> &'static str {
        LISTS[match self.m.page() {
            Page::Changes => 0,
            Page::Review => 1,
            Page::Apps => 2,
            Page::Undo => 3,
        }]
    }
    fn carry_out(&mut self, d: Do, cx: &mut Cx<Self>) {
        let owner = cx.window();
        match d {
            Do::Nothing => {}
            Do::Jobs(jobs) => cx.link().work(move |l| {
                let left = work::strayed(&jobs, &work::states());
                let declined = work::work(owner, &jobs);
                l.send(Msg::Finished { jobs, states: work::states(), declined, left });
            }),
            Do::Remove(list) => cx.link().work(move |l| {
                util::thread("remove", move || {
                    let fine = work::remove(&list);
                    l.send(Msg::Gone(fine));
                });
            }),
            Do::Get(family) => cx.link().work(move |_| work::get(&family)),
        }
    }
    fn wonder(&mut self, cx: &mut Cx<Self>) {
        let new: Vec<String> = self.m.apps.iter().filter(|a| self.asked.insert(a.id.clone())).map(|a| a.id.clone()).collect();
        if new.is_empty() {
            return;
        }
        let l = cx.link();
        util::thread("icons", move || {
            for id in new {
                if let Some(p) = apps::icon(&id, 48) {
                    if !l.send(Msg::Icon(id, p)) {
                        return;
                    }
                }
            }
        });
    }
}

fn wrapped(ui: &Ui<Act>, s: &str, r: &mut Rect, size: f32, color: Color) {
    let h = ui.p.height(s, size, 400, r.w).ceil() + 1.0;
    ui.p.text(s, r.cut_top(h), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
}
fn wide(ui: &Ui<Act>, label: &str, glyph: bool) -> f32 {
    ui.p.measure(label, 13.0, 600) + if glyph { 62.0 } else { 44.0 }
}
fn when(w: When) -> &'static str {
    match w {
        When::Now => tr("Works at once"),
        When::SignIn => tr("Works after signing in again"),
        When::Restart => tr("Works after a restart"),
    }
}
fn sign(g: Group) -> char {
    match g {
        Group::Ads => '\u{E767}',
        Group::Privacy => '\u{E72E}',
        Group::Ai => '\u{E945}',
        Group::Background => '\u{EC4A}',
        Group::Explorer => '\u{E8B7}',
        Group::Input => '\u{E765}',
    }
}
/// `planned`: it is not there yet.
fn switch(ui: &Ui<Act>, r: Rect, on: bool, planned: bool) {
    if !ui.classic() {
        return ui.switch(r, on, planned);
    }
    let c = ui.c;
    let t = ui.p.crisp(rect(r.right() - 42.0, r.cy() - 12.0, 42.0, 24.0));
    let knob = rect(if on { t.right() - 20.5 } else { t.x + 3.5 }, t.y + 3.5, 17.0, 17.0);
    if planned {
        ui.p.stroke(t, 12.0, 1.6, c.accent);
        ui.p.fill(knob, 8.5, c.accent);
    } else {
        ui.p.fill(t, 12.0, if on { c.accent } else { c.track });
        ui.p.fill(knob, 8.5, if on { c.on_accent } else { c.dim });
    }
}

impl App for Debloat {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        tr(TITLE).into()
    }

    fn draw(&self, ui: &mut Ui<Act>) {
        if !ui.classic() {
            return self.themed(ui);
        }
        let (m, c, page) = (&self.m, ui.c, self.m.page());
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head())).inset(20.0, 0.0);
        let title = tr(TITLE);
        let w = ui.p.measure(title, 15.0, 600) + 28.0;
        ui.text(title, top.cut_left(w), 15.0, 600, c.text);
        let changed = m.ours().len();
        let undo = if changed > 0 { format!("{}  {changed}", tr("Undo")) } else { tr("Undo").into() };
        for (label, p) in [(tr("Changes").to_string(), Page::Changes), (tr("Remove apps").into(), Page::Apps), (undo, Page::Undo)] {
            let on = page == p || page == Page::Review && p == Page::Changes;
            let r = top.cut_left(ui.p.measure(&label, 13.0, 600) + 32.0).center(ui.p.measure(&label, 13.0, 600) + 28.0, 30.0);
            if on {
                ui.p.fill(r, r.h / 2.0, c.raised);
            }
            ui.center(&label, r, 13.0, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
            ui.spot(r, &label, Some(r.h / 2.0), Act::Go(p));
        }

        let foot = a.cut_bottom(64.0).inset(24.0, 14.0);
        self.foot(ui, foot);
        a.cut_top(4.0);
        self.page(ui, a);
    }

    fn row(&self, _: skew_window::Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        let (m, c, page) = (&self.m, ui.c, self.m.page());
        let Some(line) = m.lines().get(i).cloned() else { return };
        let q = r.inset(4.0, 1.0);
        let round = if ui.classic() { 11.0 } else { ui.kit().row };
        let mut a = q.inset(12.0, 0.0);
        match line {
            Line::Head(s) => {
                a.cut_top(8.0);
                if ui.classic() {
                    ui.p.fill(rect(a.x + 1.0, a.cy() - 3.0, 6.0, 6.0), 3.0, c.accent);
                    a.cut_left(16.0);
                }
                ui.text(tr(s), a, 12.5, 600, c.dim);
            }
            Line::Tweak(t) => {
                let (s, planned) = (m.state(t.id), m.planned.contains(t.id));
                let name = tr(t.name);
                match page {
                    Page::Changes => {
                        if m.looked == Some(t.id) {
                            ui.p.fill(q, round, ui.chosen());
                        }
                        ui.spot(q, name, Some(round), Act::Look(t.id));
                        let hit = a.cut_right(48.0);
                        switch(ui, hit, m.will_be_on(t), planned);
                        ui.spot(rect(hit.x, q.y, q.right() - hit.x, q.h), name, None, Act::Flip(t.id));
                        let note = if s.partly { tr("Only partly") } else { "" };
                        let w = ui.p.measure(note, 12.0, 400) + 8.0;
                        ui.right(note, a.cut_right(w), 12.0, 400, c.warn);
                        if t.hive.admin() {
                            ui.p.icon(g::SHIELD, a.cut_right(24.0), 13.0, c.faint);
                        }
                        a.cut_left(if ui.classic() { 16.0 } else { 0.0 });
                        ui.text(name, a, 13.0, if planned { 600 } else { 400 }, c.text);
                    }
                    Page::Undo => {
                        let label = tr("Undo");
                        let w = wide(ui, label, true);
                        ui.button(a.cut_right(w).inset(0.0, 5.0), Some(g::UNDO), label, Look::Normal, Act::Back(t.id.into()));
                        a.cut_right(12.0);
                        if s.partly {
                            let note = tr("Only partly");
                            ui.right(note, a.cut_right(ui.p.measure(note, 12.0, 400) + 8.0), 12.0, 400, c.warn);
                        }
                        if t.hive.admin() {
                            ui.p.icon(g::SHIELD, a.cut_right(24.0), 13.0, c.faint);
                        }
                        ui.text(name, a, 13.0, 400, c.text);
                    }
                    _ => {
                        let on = m.will_be_on(t);
                        ui.p.icon(if t.loses { g::WARN } else { g::CHECK }, a.cut_left(16.0), 13.0, if t.loses { c.warn } else { c.accent });
                        a.cut_left(10.0);
                        let label = if m.job(t.id) == Job::On { name.to_string() } else { format!("{name} · {}", if on { tr("On") } else { tr("Off") }) };
                        let w = ui.p.measure(&label, 13.5, 600).min(a.w) + 14.0;
                        ui.text(&label, a, 13.5, 600, c.text);
                        a.cut_left(w);
                        ui.right(if t.loses { tr(t.but) } else { when(t.when) }, a, 12.0, 400, if t.loses { c.warn } else { c.faint });
                    }
                }
            }
            Line::Value(t, i) => {
                let v = &t.values[i];
                a.cut_left(26.0);
                let now = m.state(t.id).now.get(i).cloned().flatten();
                let to = shown(&m.after(t, i));
                let w = ui.p.measure(&to, 12.5, 600) + 2.0;
                ui.right(&to, a.cut_right(w), 12.5, 600, c.accent);
                ui.p.icon(g::RIGHT, a.cut_right(26.0), 10.0, c.faint);
                let from = shown(&now);
                ui.right(&from, a.cut_right(ui.p.measure(&from, 12.5, 400) + 12.0), 12.5, 400, c.dim);
                let name = if v.name.is_empty() { "@" } else { v.name };
                let w = ui.p.measure(name, 12.5, 400).min(a.w) + 12.0;
                ui.text(name, a.cut_left(w), 12.5, 400, c.dim);
                ui.text(&format!(r"{}\{}", t.hive.short(), v.path), a, 11.5, 400, c.faint);
            }
            Line::App(n) => {
                let p = &m.apps[n];
                let on = m.marked.contains(&p.full);
                ui.spot(q, &p.name, Some(round), Act::Mark(p.full.clone()));
                let b = a.cut_left(20.0).center(18.0, 18.0);
                if on {
                    ui.p.fill(b, 6.0, c.bad);
                    ui.p.icon(g::CHECK, b, 11.0, c.solid);
                } else {
                    ui.p.stroke(b, 6.0, 1.4, c.faint);
                }
                a.cut_left(14.0);
                ui.picture(self.icons.get(&p.id).map(|b| &**b), &p.name, a.cut_left(24.0).center(24.0, 24.0));
                a.cut_left(12.0);
                ui.text(&p.name, a, 13.0, if on { 600 } else { 400 }, c.text);
            }
            Line::Removed(n) => {
                let p = &m.removed[n];
                let label = tr("Get it again");
                let w = wide(ui, label, true);
                ui.button(a.cut_right(w).inset(0.0, 5.0), Some(g::STORE), label, Look::Normal, Act::Get(p.family.clone()));
                ui.text(&p.name, a, 13.0, 400, c.text);
            }
        }
    }

    fn sheet(&self) -> Option<(f32, f32)> {
        let n = self.m.marked.len();
        self.m.armed.then(|| (460.0, 176.0 + NAMES.min(n) as f32 * 22.0 + if n > NAMES { 22.0 } else { 0.0 }))
    }
    fn draw_sheet(&self, r: Rect, ui: &mut Ui<Act>) {
        let c = ui.c;
        let mut a = r.inset(24.0, 20.0);
        let mut foot = a.cut_bottom(36.0);
        for (label, glyph, kind, act) in [(tr("Remove for good"), Some(g::BIN), Look::Danger, Act::Remove), (tr("Cancel"), None, Look::Normal, Act::Cancel)] {
            ui.button(foot.cut_right(wide(ui, label, glyph.is_some())), glyph, label, kind, act);
            foot.cut_right(10.0);
        }
        ui.text(tr("Remove for good?"), a.cut_top(28.0), 17.0, 600, c.text);
        wrapped(ui, tr("Their settings and what they have saved on this computer are deleted. Undo does not bring that back."), &mut a, 12.5, c.warn);
        a.cut_top(10.0);
        let names: Vec<&str> = self.m.apps.iter().filter(|a| self.m.marked.contains(&a.full)).map(|a| a.name.as_str()).collect();
        for n in names.iter().take(NAMES) {
            ui.text(n, a.cut_top(22.0), 13.0, 600, c.text);
        }
        if names.len() > NAMES {
            ui.text(&format!("+ {}", names.len() - NAMES), a.cut_top(22.0), 13.0, 400, c.dim);
        }
    }
    fn leave_sheet(&mut self, _: &mut Cx<Self>) {
        self.m.act(Act::Cancel);
    }

    fn act(&mut self, a: Act, _: How, cx: &mut Cx<Self>) {
        let before = self.m.page();
        if let Act::Only(_) = a {
            cx.rewind(LISTS[0]);
        }
        let d = self.m.act(a);
        if self.m.page() != before && self.m.page() == Page::Review {
            cx.rewind(self.list());
        }
        self.carry_out(d, cx);
    }

    fn key(&mut self, k: skew_window::Key, cx: &mut Cx<Self>) -> bool {
        let page = self.m.page();
        match k.code {
            0x1B if page == Page::Review => self.act(Act::Go(Page::Changes), How::default(), cx),
            0x26 | 0x28 if page == Page::Changes => {
                let lines = self.m.lines();
                let at = lines.iter().position(|l| matches!(l, Line::Tweak(t) if Some(t.id) == self.m.looked)).unwrap_or(0);
                let next = |i: usize| match lines.get(i) {
                    Some(Line::Tweak(t)) => Some((i, t.id)),
                    _ => None,
                };
                let to = if k.code == 0x28 { (at + 1..lines.len()).find_map(next) } else { (0..at).rev().find_map(next) };
                if let Some((i, id)) = to {
                    self.m.act(Act::Look(id));
                    cx.see(self.list(), i);
                }
            }
            0x20 if page == Page::Changes => {
                if let Some(id) = self.m.looked {
                    self.act(Act::Flip(id), How::default(), cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn message(&mut self, msg: Msg, cx: &mut Cx<Self>) {
        match msg {
            Msg::States(s) => self.m.known(s),
            Msg::Packages(p, r) => {
                self.m.found(p);
                self.m.removed = r;
                self.wonder(cx);
            }
            Msg::Icon(id, p) => {
                self.icons.insert(id, Bitmap::new(p.w, p.h, p.bgra));
                if self.m.page() != Page::Apps {
                    cx.still();
                }
            }
            Msg::Finished { jobs, states, declined, left } => self.m.finished(&jobs, states, declined, left),
            Msg::Gone(fine) => {
                self.m.busy = false;
                self.m.marked.clear();
                self.m.said = Some(if fine { Said::Removed } else { Said::NotRemoved });
                look_at_apps(&cx.link());
            }
        }
    }

    fn active(&mut self, on: bool, cx: &mut Cx<Self>) {
        // Somebody may have been in the settings of Windows, or in its store.
        if on && !self.m.busy {
            let l = cx.link();
            l.work(|l| {
                l.send(Msg::States(work::states()));
            });
            if self.m.apps_known {
                look_at_apps(&cx.link());
            }
        }
    }

    fn closing(&mut self, _: &mut Cx<Self>) -> bool {
        // Halfway is no harm, but there is no reason for it either.
        !self.m.busy
    }
}

impl Debloat {
    /// The same window in the themes: everything there is stands in a list at the left.
    fn themed(&self, ui: &mut Ui<Act>) {
        let (m, c, pad) = (&self.m, ui.c, ui.pad());
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head())).inset(pad, 0.0);
        ui.name(&mut top, tr(TITLE));
        // In a small window the list steps back to what fits.
        let whole = a.cut_left(PAGES);
        ui.side_line(whole);
        let mut left = whole.inset(12.0, if head() > 52.0 { 4.0 } else { 12.0 });
        let high = ui.kit().row_high.min((left.h - 16.0) / 9.0);
        let on = |g: Option<Group>| m.offered().filter(|t| g.is_none_or(|g| t.group == g) && m.state(t.id).on).count();
        let count = |n: usize| if n > 0 { n.to_string() } else { String::new() };
        let here = matches!(m.page(), Page::Changes | Page::Review);
        ui.side(left.cut_top(high), g::ALL, tr("Changes"), &count(on(None)), here && m.only.is_none(), Act::Only(None));
        for g in Group::ALL.into_iter().filter(|g| m.offered().any(|t| t.group == *g)) {
            ui.side(left.cut_top(high), sign(g), tr(g.name()), &count(on(Some(g))), here && m.only == Some(g), Act::Only(Some(g)));
        }
        left.cut_top(8.0);
        ui.p.fill(left.cut_top(1.0).inset(12.0, 0.0), 0.0, c.line);
        left.cut_top(7.0);
        ui.side(left.cut_top(high), g::BIN, tr("Remove apps"), &count(m.apps.len()), m.page() == Page::Apps, Act::Go(Page::Apps));
        ui.side(left.cut_top(high), g::UNDO, tr("Undo"), &count(m.ours().len()), m.page() == Page::Undo, Act::Go(Page::Undo));

        let foot = a.cut_bottom(ui.kit().button + 26.0);
        self.foot(ui, rect(foot.x + 24.0, foot.y + 10.0, foot.w - 24.0 - pad, ui.kit().button));
        a.cut_top(if head() > 52.0 { 2.0 } else { 12.0 });
        self.page(ui, a);
    }
    fn page(&self, ui: &mut Ui<Act>, mut a: Rect) {
        let (m, c, page) = (&self.m, ui.c, self.m.page());
        let themed = !ui.classic();
        match page {
            Page::Changes if themed => {
                let mut side = a.cut_right(SIDE.min(a.w * 0.45));
                side.cut_right(ui.pad());
                side.cut_left(8.0);
                side.cut_bottom(4.0);
                self.side(ui, side);
                let r = a.cut_top(44.0).inset(24.0, 0.0);
                ui.text(tr(m.only.map_or("Changes", |g| g.name())), r, 22.0, 600, c.text);
            }
            Page::Changes => {
                let mut side = a.cut_right(SIDE.min(a.w * 0.42));
                side.cut_right(24.0);
                side.cut_left(16.0);
                self.side(ui, side);
            }
            Page::Review => {
                let mut r = a.cut_top(66.0).inset(24.0, 4.0);
                ui.text(tr("This will change"), r.cut_top(if themed { 30.0 } else { 26.0 }), if themed { 22.0 } else { 18.0 }, 600, c.text);
                ui.text(tr("Skew writes down each value before it changes it. Undo brings them back at any time, also after a crash or a restart."), r, 12.5, 400, c.dim);
            }
            Page::Apps => {
                let mut r = a.cut_top(66.0).inset(24.0, 6.0);
                ui.p.fill(r, if themed { ui.kit().row } else { 12.0 }, c.warn.alpha(0.13));
                r = r.inset(22.0, 8.0);
                ui.p.icon(g::WARN, r.cut_left(24.0), 17.0, c.warn);
                r.cut_left(12.0);
                ui.text(tr("Removing an app cannot be undone"), r.cut_top(19.0), 13.0, 600, c.text);
                ui.text(tr("What it has saved on this computer is deleted too. Most of them can be installed again from the Microsoft Store."), r, 12.0, 400, c.dim);
            }
            Page::Undo => {
                let mut r = a.cut_top(66.0).inset(24.0, 4.0);
                ui.text(tr("What Skew has changed"), r.cut_top(if themed { 30.0 } else { 26.0 }), if themed { 22.0 } else { 18.0 }, 600, c.text);
                ui.text(tr("Undo puts back exactly what was there before. What somebody else has changed since is left alone."), r, 12.5, 400, c.dim);
            }
        }
        let rows = m.lines().len();
        let list = rect(a.x + 12.0, a.y, a.w - 24.0, a.h);
        let nothing = match page {
            _ if rows > 0 => "",
            Page::Apps if m.apps_known => tr("There is nothing here that Skew would remove"),
            Page::Undo => tr("Nothing so far"),
            _ => "",
        };
        ui.center(nothing, list, 13.5, 400, c.faint);
        ui.list(self.list(), list, row(), rows);
    }
    /// What the chosen change does, before anybody switches it.
    fn side(&self, ui: &mut Ui<Act>, mut r: Rect) {
        let (m, c) = (&self.m, ui.c);
        let Some(t) = m.looked.and_then(find) else { return };
        if ui.classic() {
            ui.p.fill(r, 24.0, c.card);
        } else {
            ui.card(r);
        }
        r.cut_bottom(14.0);
        r = r.inset(20.0, 0.0);
        r.cut_top(18.0);
        let name = tr(t.name);
        let h = ui.p.height(name, 17.0, 600, r.w).ceil() + 1.0;
        ui.p.text(name, r.cut_top(h), TextStyle { size: 17.0, weight: 600, align: Align::Left, color: c.text, wrap: true });
        r.cut_top(8.0);
        wrapped(ui, tr(t.what), &mut r, 13.0, c.text);
        r.cut_top(12.0);
        let col = if t.loses { c.warn } else { c.dim };
        let admin = if t.hive == Hive::Policy { tr("Windows asks for an administrator") } else { tr("For the whole computer. Windows asks for an administrator") };
        for (glyph, text, col) in [(g::WARN, if t.but.is_empty() { "" } else { tr(t.but) }, col), (g::CLOCK, when(t.when), c.dim), (g::SHIELD, if t.hive.admin() { admin } else { "" }, c.dim)] {
            if text.is_empty() {
                continue;
            }
            let mut line = r;
            line.cut_left(26.0);
            let y = line.y;
            wrapped(ui, text, &mut line, 12.5, col);
            ui.p.icon(glyph, rect(r.x, y, 16.0, 17.0), 13.0, col);
            r.cut_top(line.y - y + 8.0);
        }
        // Who did it, if it is on.
        let s = m.state(t.id);
        let who = match (&s.ours, s.on) {
            (Some(_), _) if s.partly => tr("Something has changed a part of it since Skew did."),
            (Some(_), _) => tr("Changed by Skew. The earlier values are kept."),
            (None, true) => tr("It was like this before Skew."),
            _ => "",
        };
        if !who.is_empty() {
            r.cut_top(4.0);
            wrapped(ui, who, &mut r, 12.5, c.accent);
        }
        r.cut_top(12.0);
        ui.p.fill(r.cut_top(1.0), 0.5, c.line);
        r.cut_top(12.0);
        ui.text(tr("Values in the registry"), r.cut_top(20.0), 11.5, 600, c.faint);
        for (i, v) in t.values.iter().enumerate() {
            if r.h < 18.0 {
                break;
            }
            let mut line = r.cut_top(18.0);
            let now = shown(&s.now.get(i).cloned().flatten());
            let text = if m.planned.contains(t.id) || !s.on { format!("{now}  →  {}", if m.planned.contains(t.id) { shown(&m.after(t, i)) } else { shown(&v.on.raw()) }) } else { now };
            let w = ui.p.measure(&text, 11.5, 400) + 2.0;
            ui.right(&text, line.cut_right(w), 11.5, 400, c.dim);
            line.cut_right(8.0);
            ui.text(if v.name.is_empty() { "@" } else { v.name }, line, 11.5, 400, c.faint);
        }
    }

    fn foot(&self, ui: &mut Ui<Act>, mut r: Rect) {
        let (m, c) = (&self.m, ui.c);
        if m.busy {
            ui.text(tr("Working…"), r, 13.0, 600, c.dim);
            return;
        }
        // Three long names leave no room for the line on the left in a small window. The least needed one steps aside then.
        let names = [("Look through", true), ("Choose none", false), ("Choose what Skew suggests", false)];
        let room = names.iter().map(|(n, glyph)| wide(ui, tr(n), *glyph) + 10.0).sum::<f32>() + 230.0 < r.w;
        let mut button = |ui: &mut Ui<Act>, glyph: Option<char>, label: &str, kind: Look, act: Act| {
            let w = wide(ui, label, glyph.is_some());
            ui.button(r.cut_right(w), glyph, label, kind, act);
            r.cut_right(10.0);
        };
        let mut status = (String::new(), c.dim);
        match m.page() {
            Page::Changes => {
                let n = m.plan().len();
                if n > 0 {
                    button(ui, Some(g::RIGHT), tr("Look through"), Look::Main, Act::Go(Page::Review));
                    button(ui, None, tr("Choose none"), Look::Normal, Act::Clear);
                    status.0 = tr("{} chosen. Nothing has been changed yet.").replacen("{}", &n.to_string(), 1);
                }
                if m.suggested().next().is_some() && (n == 0 || room) {
                    button(ui, None, tr("Choose what Skew suggests"), if n > 0 { Look::Normal } else { Look::Main }, Act::Suggest);
                }
            }
            Page::Review => {
                let admin = m.plan().iter().any(|t| t.hive.admin());
                button(ui, Some(if admin { g::SHIELD } else { g::CHECK }), tr("Change it"), Look::Main, Act::Apply);
                button(ui, None, tr("Back"), Look::Normal, Act::Go(Page::Changes));
                if admin {
                    status.0 = tr("Windows will ask for an administrator.").into();
                }
            }
            Page::Apps => {
                let n = m.marked.len() as u64;
                if n > 0 {
                    button(ui, Some(g::BIN), tr("Remove…"), Look::Danger, Act::Remove);
                    status.0 = plural(n, "app", "apps");
                }
            }
            Page::Undo => {
                if !m.ours().is_empty() {
                    button(ui, Some(g::UNDO), tr("Undo everything"), Look::Main, Act::BackAll);
                }
            }
        }
        if let Some(s) = m.said {
            let bad = matches!(s, Said::Declined | Said::Failed | Said::NotRemoved);
            let text = match s {
                Said::Done(When::Now) | Said::Undone(When::Now) => tr("Done."),
                Said::Done(When::SignIn) | Said::Undone(When::SignIn) => tr("Done. Sign out and in again to see all of it."),
                Said::Done(When::Restart) | Said::Undone(When::Restart) => tr("Done. Restart the computer to see all of it."),
                Said::Left => tr("Undone, except for values that somebody else has changed since."),
                Said::Declined => tr("Without an administrator only a part could be done. The rest is as it was."),
                Said::Failed => tr("Windows did not allow all of it. What did not work is as it was, or can be undone."),
                Said::Removed => tr("Removed."),
                Said::NotRemoved => tr("Windows did not remove all of them."),
            };
            status = (text.into(), if bad { c.warn } else { c.good });
        }
        ui.text(&status.0, r, 12.5, 400, status.1);
    }
}

pub fn show() -> Result<()> {
    let o = Options { name: "Skew.Debloat", size: SIZE, least: LEAST };
    run(o, |l| {
        l.work(|l| {
            l.send(Msg::States(work::states()));
        });
        look_at_apps(&l);
        Debloat::new()
    })
}

/// `file.png [light] [language] [small] [review|apps|undo]`, as on a computer nobody has.
pub fn picture(args: &[String]) -> Result<()> {
    let has = |s: &str| args.iter().any(|a| a == s);
    skew_core::i18n::set_language(args.iter().find(|a| skew_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
    let mut d = Debloat::new();
    let made = |t: &'static Tweak, on: bool, ours: bool| {
        let raw = |on: bool| t.values.iter().map(|v| if on { v.on } else { v.usual }.raw()).collect::<Vec<_>>();
        let list = t.values.iter().map(|v| Saved { path: v.path.into(), name: v.name.into(), was: v.usual.raw(), now: v.on.raw(), made: vec![] }).collect();
        (t.id, State { on, ours: ours.then(|| Note { id: t.id.into(), on: true, at: 0, list }), partly: false, now: raw(on) })
    };
    let ours = ["ad-id", "extensions", "edge-background", "feedback", "game-capture"];
    d.m.known(TWEAKS.iter().map(|t| made(t, ours.contains(&t.id) || t.id == "hidden-files", ours.contains(&t.id))).collect());
    let package = |id: &str, name: &str, rarely| Package { full: id.into(), name: name.into(), id: id.into(), rarely };
    d.m.found(vec![
        package("a", "Clipchamp", true),
        package("b", "Copilot", true),
        package("c", "Feedback Hub", true),
        package("d", "News", true),
        package("e", "Solitaire & Casual Games", true),
        package("f", "Microsoft Teams", true),
        package("g", "Weather", true),
        package("h", "Outlook", false),
        package("i", "Phone Link", false),
        package("j", "Sticky Notes", false),
        package("k", "Xbox", false),
    ]);
    d.m.removed = vec![Removed { family: "x".into(), name: "Power Automate".into() }];
    if has("apps") {
        d.m.act(Act::Go(Page::Apps));
        for a in ["a", "d", "e"] {
            d.m.act(Act::Mark(a.into()));
        }
        d.m.act(Act::Remove);
    } else if has("undo") {
        d.m.act(Act::Go(Page::Undo));
    } else if has("fresh") {
        d.m.act(Act::Look("web-search"));
    } else {
        for id in ["start-ads", "app-installs", "web-search", "recall"] {
            d.m.act(Act::Flip(id));
        }
        d.m.act(Act::Look("web-search"));
        if has("review") {
            d.m.act(Act::Go(Page::Review));
        }
    }
    let size = if has("small") { LEAST } else { size(SIZE) };
    image::save_png(args.first().map_or("debloat.png", |s| s.as_str()).as_ref(), &snapshot(&d, size, 2.0, !has("light"), 0.0)?)
}
