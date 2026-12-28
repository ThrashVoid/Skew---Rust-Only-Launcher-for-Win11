//! What the window knows, and what a click means. Nothing here asks Windows for anything.
use skew_core::i18n::tr;
use skew_core::procs::*;
use std::collections::{HashMap, HashSet};

/// The windows of one process.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Windows {
    pub list: Vec<isize>,
    pub hung: bool,
}
/// The whole computer.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Reading {
    pub cpu: f32,
    pub used: u64,
    pub total: u64,
    /// How much of the time the busiest drive was at work, 0–1.
    pub disk: f32,
    pub down: f64,
    pub up: f64,
}
#[derive(Default)]
pub struct Graphs {
    pub cpu: History,
    pub memory: History,
    pub disk: History,
    pub net: History,
}

/// What is chosen: a program, or one of its processes.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Group(String),
    Proc(String, Id),
}
impl Pick {
    pub fn key(&self) -> &str {
        match self {
            Pick::Group(k) | Pick::Proc(k, _) => k,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Sort(By),
    Kind(Option<Kind>),
    Choose(Pick),
    /// Show or hide the processes of a program.
    Toggle(String),
    End,
    Cancel,
    AsAdmin,
    Reveal,
    /// The Task Manager of Windows.
    Other,
}
/// What is left to do once the window has taken note of a click.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Nothing,
    /// Ask these windows to close, as their own button would.
    Close(Vec<isize>),
    /// Parents first, or they would replace their children.
    End(Vec<Id>),
    /// End the desktop, and wait for it to come back.
    Desktop(Vec<Id>),
    /// Skew ends itself, or the taskbar of Windows would stay hidden.
    Quit,
    AsAdmin(Vec<Id>),
    Reveal(String),
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// The program was asked to close, and may be asking back.
    Asked,
    Denied,
    Stuck,
    Vital,
}
/// How ending went, for the worst of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Done,
    Stuck,
    Vital,
    Denied,
}

pub struct Model {
    /// Such as `C:\Windows`.
    windows: String,
    /// This very program.
    ours: String,
    pub groups: Vec<Group>,
    pub rows: Vec<Row>,
    pub by: By,
    pub back: bool,
    pub kind: Option<Kind>,
    pub query: String,
    pub open: HashSet<String>,
    pub chosen: Option<Pick>,
    /// The first of two clicks was made.
    pub armed: bool,
    pub note: Option<Note>,
    pub now: Reading,
    pub graphs: Graphs,
    procs: Vec<Proc>,
    wins: HashMap<u32, Windows>,
    names: HashMap<String, String>,
    order: Order,
}

impl Model {
    pub fn new(windows: String, ours: String) -> Model {
        Model {
            windows,
            ours,
            groups: vec![],
            rows: vec![],
            by: By::Cpu,
            back: false,
            kind: None,
            query: String::new(),
            open: HashSet::new(),
            chosen: None,
            armed: false,
            note: None,
            now: Reading::default(),
            graphs: Graphs::default(),
            procs: vec![],
            wins: HashMap::new(),
            names: HashMap::new(),
            order: Order::default(),
        }
    }
    pub fn read(&mut self, r: Reading) {
        self.now = r;
        self.graphs.cpu.push(r.cpu);
        self.graphs.memory.push(r.used as f32 / r.total.max(1) as f32);
        self.graphs.disk.push(r.disk);
        self.graphs.net.push((r.down + r.up) as f32);
    }
    /// A new look at the processes. `hold`: the pointer is about to click a row.
    pub fn looked(&mut self, procs: Vec<Proc>, hold: bool) {
        self.procs = procs;
        self.build(hold);
    }
    pub fn seen(&mut self, wins: HashMap<u32, Windows>) {
        self.wins = wins;
    }
    pub fn named(&mut self, path: String, name: String) {
        for g in self.groups.iter_mut().filter(|g| g.path == path) {
            g.name.clone_from(&name);
        }
        self.names.insert(path, name);
        self.filter();
    }
    pub fn search(&mut self, query: &str) {
        self.query = query.into();
        self.filter();
    }
    fn build(&mut self, hold: bool) {
        let windowed = self.wins.iter().map(|(pid, w)| (*pid, w.hung)).collect();
        self.groups = group(self.procs.clone(), &self.windows, &windowed, |p| self.names.get(p).cloned());
        self.order.sort(&mut self.groups, self.by, self.back, hold);
        let there = match &self.chosen {
            Some(Pick::Group(k)) => self.groups.iter().any(|g| g.key == *k),
            Some(Pick::Proc(k, id)) => self.groups.iter().any(|g| g.key == *k && g.procs.iter().any(|p| p.id == *id)),
            None => true,
        };
        if !there {
            self.choose(None);
        }
        self.filter();
    }
    fn filter(&mut self) {
        self.rows = rows(&self.groups, &self.query, self.kind, &self.open);
    }
    fn choose(&mut self, p: Option<Pick>) {
        if self.chosen != p {
            (self.chosen, self.armed, self.note) = (p, false, None);
        }
    }
    pub fn pick(&self, r: Row) -> Pick {
        match r {
            Row::Group(g) => Pick::Group(self.groups[g].key.clone()),
            Row::Proc(g, p) => Pick::Proc(self.groups[g].key.clone(), self.groups[g].procs[p].id),
        }
    }
    /// The line of what is chosen, if it is in the list.
    pub fn at(&self) -> Option<usize> {
        let c = self.chosen.as_ref()?;
        self.rows.iter().position(|r| self.pick(*r) == *c)
    }
    /// Up and down with the keys. Returns the line to show.
    pub fn step(&mut self, by: isize) -> Option<usize> {
        let last = self.rows.len().checked_sub(1)?;
        let to = self.at().map_or(if by < 0 { last } else { 0 }, |i| i.saturating_add_signed(by).min(last));
        self.choose(Some(self.pick(self.rows[to])));
        Some(to)
    }
    /// Open or close the program that is chosen.
    pub fn fold(&mut self, open: bool) {
        let Some(c) = self.chosen.clone() else { return };
        if open {
            self.open.insert(c.key().into());
        } else {
            self.open.remove(c.key());
            self.choose(Some(Pick::Group(c.key().into())));
        }
        self.filter();
    }
    pub fn group(&self) -> Option<&Group> {
        let k = self.chosen.as_ref()?.key();
        self.groups.iter().find(|g| g.key == k)
    }
    /// The processes that are meant, the oldest first.
    fn targets(&self) -> Vec<&Proc> {
        let Some(g) = self.group() else { return vec![] };
        let mut v: Vec<&Proc> = match self.chosen {
            Some(Pick::Proc(_, id)) => g.procs.iter().filter(|p| p.id == id).collect(),
            _ => g.procs.iter().collect(),
        };
        v.sort_by_key(|p| p.id.born);
        v
    }
    pub fn care(&self) -> Care {
        self.targets().into_iter().map(|p| care(p, &self.windows, &self.ours)).max().unwrap_or(Care::Never)
    }
    pub fn act(&mut self, a: Act) -> Do {
        match a {
            Act::Sort(by) => {
                // Names begin at A, numbers with the largest; the same click again turns it around.
                self.back = self.by == by && !self.back;
                self.by = by;
                self.order.reset();
                self.build(false);
            }
            Act::Kind(k) => {
                self.kind = k;
                self.filter();
            }
            Act::Choose(p) => self.choose(Some(p)),
            Act::Toggle(k) => {
                if !self.open.remove(&k) {
                    self.open.insert(k);
                } else if matches!(&self.chosen, Some(Pick::Proc(of, _)) if !self.open.contains(of)) {
                    self.choose(None);
                }
                self.filter();
            }
            Act::Cancel => (self.armed, self.note) = (false, None),
            Act::End => return self.end(),
            Act::AsAdmin => {
                self.note = None;
                let v = self.targets().iter().map(|p| p.id).collect::<Vec<_>>();
                if !v.is_empty() && !matches!(self.care(), Care::Never | Care::Ours) {
                    return Do::AsAdmin(v);
                }
            }
            Act::Reveal => {
                if let Some(g) = self.group().filter(|g| !g.path.is_empty()) {
                    return Do::Reveal(g.path.clone());
                }
            }
            Act::Other => return Do::Other,
        }
        Do::Nothing
    }
    fn end(&mut self) -> Do {
        let care = self.care();
        if care == Care::Never {
            return Do::Nothing;
        }
        if care != Care::Free && !self.armed {
            (self.armed, self.note) = (true, None);
            return Do::Nothing;
        }
        let ids: Vec<Id> = self.targets().iter().map(|p| p.id).collect();
        let wins: Vec<isize> = ids.iter().filter_map(|i| self.wins.get(&i.pid)).filter(|w| !w.hung).flat_map(|w| w.list.clone()).collect();
        let asked = self.note == Some(Note::Asked);
        (self.armed, self.note) = (false, None);
        match care {
            Care::Ours => Do::Quit,
            Care::Desktop => Do::Desktop(ids),
            // Somebody may have forgotten to save. The second click does not ask any more.
            Care::Free if !wins.is_empty() && !asked => {
                self.note = Some(Note::Asked);
                Do::Close(wins)
            }
            _ => Do::End(ids),
        }
    }
    pub fn ended(&mut self, o: Outcome) {
        self.note = match o {
            Outcome::Done => None,
            Outcome::Stuck => Some(Note::Stuck),
            Outcome::Vital => Some(Note::Vital),
            Outcome::Denied => Some(Note::Denied),
        };
    }
    /// What there is to say about the choice.
    pub fn says(&self) -> Option<&'static str> {
        self.chosen.as_ref()?;
        let care = self.care();
        Some(match self.note {
            Some(Note::Asked) => tr("Asked to close. It may want to save something first."),
            Some(Note::Denied) => tr("It has more rights than Skew. Windows will ask for an administrator."),
            Some(Note::Stuck) => tr("It hangs inside Windows. Only a restart of the computer ends it."),
            Some(Note::Vital) => tr("Windows cannot run without it, so it cannot be ended."),
            None if care == Care::Never => tr("Windows cannot run without it, so it cannot be ended."),
            None if self.armed => match care {
                Care::Ours => tr("Skew closes, and the Windows taskbar comes back."),
                Care::Desktop => tr("The desktop and open folders close, then the desktop starts again."),
                Care::Screen => tr("The screen goes black for a moment, and some apps may close."),
                _ => tr("A part of Windows stops working until the computer restarts."),
            },
            None => return None,
        })
    }
}

/// `1.5 GB`, `340 MB`.
pub fn bytes(n: u64) -> String {
    let v = n as f64;
    let (v, u) = match n {
        n if n >= 1 << 40 => (v / (1u64 << 40) as f64, "TB"),
        n if n >= 1000 << 20 => (v / (1 << 30) as f64, "GB"),
        n if n >= 1000 << 10 => (v / (1 << 20) as f64, "MB"),
        _ => (v / 1024.0, "KB"),
    };
    let s = if v >= 99.95 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {}", if skew_core::i18n::decimal_comma() { s.replace('.', ",") } else { s }, tr(u))
}
/// Nothing for what is as good as nothing.
pub fn speed(n: f64) -> String {
    if n < 512.0 {
        String::new()
    } else {
        format!("{}/s", bytes(n as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(pid: u32, path: &str, cpu: f32) -> Proc {
        Proc { id: Id { pid, born: 1000 - pid as u64 }, name: path.rsplit('\\').next().unwrap().into(), path: path.into(), cpu, memory: 1 << 20, ..Default::default() }
    }
    const MAIL: &str = r"C:\Apps\mail.exe";
    fn model() -> Model {
        let mut m = Model::new(r"C:\Windows".into(), r"C:\Apps\skew.exe".into());
        m.seen(HashMap::from([(20, Windows { list: vec![7, 8], hung: false }), (30, Windows { list: vec![9], hung: true })]));
        let all = [
            p(20, MAIL, 0.5),
            p(21, MAIL, 0.1),
            p(30, r"C:\Apps\stuck.exe", 0.4),
            p(40, r"C:\Apps\sync.exe", 0.3),
            p(50, r"C:\Windows\explorer.exe", 0.2),
            p(60, r"C:\Apps\skew.exe", 0.05),
            p(61, r"C:\Apps\skew.exe", 0.0),
            p(70, r"C:\Windows\System32\svchost.exe", 0.04),
            p(80, r"C:\Windows\System32\lsass.exe", 0.03),
        ];
        m.looked(all.to_vec(), false);
        m
    }
    fn end(m: &mut Model, path: &str) -> Do {
        m.act(Act::Choose(Pick::Group(path.to_lowercase())));
        m.act(Act::End)
    }
    fn id(pid: u32) -> Id {
        Id { pid, born: 1000 - pid as u64 }
    }
    #[test]
    fn a_program_with_windows_is_asked_first() {
        let mut m = model();
        assert_eq!(end(&mut m, MAIL), Do::Close(vec![7, 8]));
        assert_eq!(m.note, Some(Note::Asked));
        assert_eq!(m.act(Act::End), Do::End(vec![id(21), id(20)]), "the older one first");
    }
    #[test]
    fn asking_one_does_not_count_for_another() {
        let mut m = model();
        end(&mut m, MAIL);
        m.act(Act::Choose(Pick::Group(r"c:\apps\sync.exe".into())));
        m.act(Act::Choose(Pick::Group(MAIL.to_lowercase())));
        assert_eq!(m.act(Act::End), Do::Close(vec![7, 8]));
    }
    #[test]
    fn what_hangs_or_has_no_window_is_ended_at_once() {
        let mut m = model();
        assert_eq!(end(&mut m, r"C:\Apps\stuck.exe"), Do::End(vec![id(30)]));
        assert_eq!(end(&mut m, r"C:\Apps\sync.exe"), Do::End(vec![id(40)]));
        m.act(Act::Choose(Pick::Proc(MAIL.to_lowercase(), id(21))));
        assert_eq!(m.act(Act::End), Do::End(vec![id(21)]), "only this one of them");
    }
    #[test]
    fn parts_of_windows_take_a_second_click() {
        let mut m = model();
        assert_eq!(end(&mut m, r"C:\Windows\explorer.exe"), Do::Nothing);
        assert!(m.armed && m.says().is_some());
        assert_eq!(m.act(Act::End), Do::Desktop(vec![id(50)]));
        assert_eq!(end(&mut m, r"C:\Windows\System32\svchost.exe"), Do::Nothing);
        // Something else was chosen in between: it starts over.
        assert_eq!(end(&mut m, r"C:\Windows\explorer.exe"), Do::Nothing);
        m.act(Act::Cancel);
        assert_eq!(m.act(Act::End), Do::Nothing);
    }
    #[test]
    fn skew_is_never_killed_but_asked_to_quit() {
        let mut m = model();
        end(&mut m, r"C:\Apps\skew.exe");
        assert_eq!(m.act(Act::End), Do::Quit);
        // The one that would bring the taskbar back must not be ended on its own either.
        m.act(Act::Choose(Pick::Proc(r"c:\apps\skew.exe".into(), id(61))));
        m.act(Act::End);
        assert_eq!(m.act(Act::End), Do::Quit);
        assert_eq!(m.act(Act::AsAdmin), Do::Nothing);
    }
    #[test]
    fn nothing_ends_what_windows_needs() {
        let mut m = model();
        for _ in 0..3 {
            assert_eq!(end(&mut m, r"C:\Windows\System32\lsass.exe"), Do::Nothing);
            assert_eq!(m.act(Act::AsAdmin), Do::Nothing);
        }
        assert!(m.says().is_some());
    }
    #[test]
    fn the_choice_goes_with_the_process() {
        let mut m = model();
        end(&mut m, MAIL);
        m.looked(vec![p(40, r"C:\Apps\sync.exe", 0.1)], false);
        assert_eq!((m.chosen.clone(), m.note), (None, None));
        assert_eq!(m.act(Act::End), Do::Nothing);
    }
    #[test]
    fn keys_walk_the_list() {
        let mut m = model();
        assert_eq!(m.step(1), Some(0));
        m.fold(true);
        assert_eq!((m.step(1), m.step(1)), (Some(1), Some(2)));
        assert!(matches!(m.chosen, Some(Pick::Proc(..))));
        m.fold(false);
        assert_eq!((m.at(), m.rows.len()), (Some(0), m.groups.len()));
        assert_eq!((m.step(-1), m.step(100)), (Some(0), Some(m.rows.len() - 1)));
        m.search("no such thing");
        assert_eq!(m.step(1), None);
    }
    #[test]
    fn the_same_heading_twice_turns_the_list_around() {
        let mut m = model();
        let first = m.groups[0].key.clone();
        m.act(Act::Sort(By::Cpu));
        assert_eq!((m.back, &m.groups.last().unwrap().key), (true, &first));
        m.act(Act::Sort(By::Name));
        assert_eq!((m.back, m.groups[0].name.as_str()), (false, "explorer"));
    }
    #[test]
    fn sizes() {
        assert_eq!([0, 900 << 10, 1500 << 20, 340 << 20, 3 << 40].map(bytes), ["0 KB", "900 KB", "1.5 GB", "340 MB", "3.0 TB"]);
        assert_eq!((speed(100.0), speed(2048.0)), (String::new(), "2 KB/s".into()));
    }
}
