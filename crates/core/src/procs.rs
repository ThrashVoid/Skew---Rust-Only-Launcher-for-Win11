//! What the task manager decides: how busy a process was, which ones belong together, in which order
//! they stand, and which must not be ended.
use std::collections::{HashMap, HashSet, VecDeque};

/// A process for as long as it lives. Windows gives its number to another one afterwards, so the number alone is not enough
/// to end something by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Id {
    pub pid: u32,
    /// When it began, as Windows counts: 100 ns since 1601.
    pub born: u64,
}

/// One process as Windows reports it. Times and bytes count from its beginning.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Raw {
    pub id: Id,
    /// The number of the one that started it.
    pub parent: u32,
    /// The name of its file.
    pub name: String,
    /// Processor time in 100 ns, all cores together.
    pub used: u64,
    /// Memory that nobody else shares and that is in use right now, as the Task Manager of Windows shows it.
    pub memory: u64,
    /// Bytes read and written, wherever to: files, network, other programs.
    pub moved: u64,
}

/// The same over the time since the last look.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Proc {
    pub id: Id,
    /// The number of the one that started it, which may have ended since.
    pub parent: u32,
    pub name: String,
    /// The whole path, where Windows tells it.
    pub path: String,
    /// Share of the whole processor, 0–1.
    pub cpu: f32,
    pub memory: u64,
    /// Bytes per second.
    pub moved: f64,
}

/// Turns counters into rates.
#[derive(Default)]
pub struct Meter {
    last: HashMap<Id, (u64, u64)>,
    at: Option<u64>,
}
impl Meter {
    /// `at`: a clock in 100 ns that never goes back. `cores`: how many there are.
    pub fn turn(&mut self, raw: Vec<Raw>, at: u64, cores: u32) -> Vec<Proc> {
        let time = self.at.replace(at).map_or(0, |was| at.saturating_sub(was)) as f64;
        let was = std::mem::take(&mut self.last);
        let out = raw.into_iter().map(|r| {
            self.last.insert(r.id, (r.used, r.moved));
            // One that was not there at the last look began after it, so all it did was done since.
            let (used, moved) = was.get(&r.id).copied().unwrap_or_default();
            let rate = |now: u64, was: u64| if time > 0.0 { now.saturating_sub(was) as f64 / time } else { 0.0 };
            let cpu = (rate(r.used, used) / cores.max(1) as f64).min(1.0) as f32;
            Proc { id: r.id, parent: r.parent, name: r.name, path: String::new(), cpu, memory: r.memory, moved: rate(r.moved, moved) * 1e7 }
        });
        out.collect()
    }
    /// Nobody was looking for a while: the next look only takes notes.
    pub fn rest(&mut self) {
        *self = Meter::default();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Kind {
    /// It has a window.
    App,
    #[default]
    Background,
    /// It came with Windows.
    Windows,
}

/// What ending a process would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Care {
    Free,
    /// It belongs to Skew itself.
    Ours,
    /// The desktop and the folders. It starts again.
    Desktop,
    /// Everything on the screen goes away for a moment, and some programs do not survive that.
    Screen,
    /// Something in Windows stops working until the next start.
    Service,
    /// Windows would stop with a blue screen, or sign out at once.
    Never,
}

/// Without these there is no Windows.
const VITAL: [&str; 16] = [
    "system",
    "system idle process",
    "secure system",
    "registry",
    "memory compression",
    "memcompression",
    "vmmem",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "ntoskrnl.exe",
    "fontdrvhost.exe",
];

fn low(s: &str) -> String {
    s.replace('/', "\\").to_lowercase()
}
/// Is the file in the folder of Windows, or in one below it? `windows`: such as `C:\Windows`.
fn within(path: &str, windows: &str) -> bool {
    let w = low(windows);
    let w = w.trim_end_matches('\\');
    !w.is_empty() && low(path).strip_prefix(w).is_some_and(|r| r.starts_with('\\'))
}

/// `path` may be empty: Windows keeps the paths of its most important processes to itself, and in that case the name counts.
/// Something with such a name from another folder only pretends.
pub fn care(p: &Proc, windows: &str, ours: &str) -> Care {
    if p.id.pid <= 4 {
        return Care::Never;
    }
    if !ours.is_empty() && low(&p.path) == low(ours) {
        return Care::Ours;
    }
    if !p.path.is_empty() && !within(&p.path, windows) {
        return Care::Free;
    }
    match p.name.to_lowercase().as_str() {
        n if VITAL.contains(&n) => Care::Never,
        "dwm.exe" => Care::Screen,
        "explorer.exe" => Care::Desktop,
        "svchost.exe" => Care::Service,
        _ => Care::Free,
    }
}

/// All processes of one program.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    pub key: String,
    /// What people call it.
    pub name: String,
    pub path: String,
    pub kind: Kind,
    /// The busiest first.
    pub procs: Vec<Proc>,
    pub cpu: f32,
    pub memory: u64,
    pub moved: f64,
    /// One of its windows does not answer.
    pub stuck: bool,
}
impl Group {
    /// The strictest of all its processes.
    pub fn care(&self, windows: &str, ours: &str) -> Care {
        self.procs.iter().map(|p| care(p, windows, ours)).max().unwrap_or(Care::Never)
    }
}

/// Many programs show web pages in processes that carry the name of Edge. Those count for the program that started them, as in
/// Windows, or a player would seem to need next to nothing and "WebView2" half a gigabyte.
const WEB: &str = "msedgewebview2.exe";
/// Where in the list the program is that each process works for: itself, except for the web pages of others.
fn hosts(procs: &[Proc], windows: &str) -> Vec<usize> {
    let by_pid: HashMap<u32, usize> = procs.iter().enumerate().map(|(i, p)| (p.id.pid, i)).collect();
    let web = |i: usize| procs[i].name.eq_ignore_ascii_case(WEB);
    let host = |i: usize| {
        let mut at = i;
        // They start each other, but never this deep.
        for _ in 0..8 {
            if !web(at) {
                break;
            }
            // A number that was given to somebody younger says nothing about who started this one.
            match by_pid.get(&procs[at].parent) {
                Some(&up) if up != at && procs[up].id.born <= procs[at].id.born => at = up,
                _ => return i,
            }
        }
        if web(at) || at != i && !matches!(care(&procs[at], windows, ""), Care::Free) {
            i
        } else {
            at
        }
    };
    (0..procs.len()).map(host).collect()
}

/// Put the processes of one program together. `windowed`: which processes have windows, and whether those hang.
/// `title`: the readable name of a program, if it is known yet.
pub fn group(procs: Vec<Proc>, windows: &str, windowed: &HashMap<u32, bool>, title: impl Fn(&str) -> Option<String>) -> Vec<Group> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Group> = vec![];
    let hosts = hosts(&procs, windows);
    let keys: Vec<String> = hosts.iter().map(|h| &procs[*h]).map(|p| low(if p.path.is_empty() { &p.name } else { &p.path })).collect();
    // The program itself first, so that it gives the group its name.
    for (h, key) in hosts.iter().zip(&keys) {
        let p = &procs[*h];
        // This one stands for the time in which nothing is done.
        if p.id.pid == 0 {
            continue;
        }
        at.entry(key.clone()).or_insert_with(|| {
            let stem = p.name.strip_suffix(".exe").or(p.name.strip_suffix(".EXE")).unwrap_or(&p.name);
            let known = Some(p.path.as_str()).filter(|p| !p.is_empty()).and_then(&title);
            let own = care(p, windows, "") == Care::Never || within(&p.path, windows) || p.path.is_empty();
            out.push(Group { name: known.unwrap_or_else(|| stem.to_string()), key: key.clone(), path: p.path.clone(), kind: if own { Kind::Windows } else { Kind::Background }, ..Default::default() });
            out.len() - 1
        });
    }
    for (p, key) in procs.into_iter().zip(&keys) {
        let Some(&i) = at.get(key).filter(|_| p.id.pid != 0) else { continue };
        let g = &mut out[i];
        if let Some(hangs) = windowed.get(&p.id.pid) {
            g.kind = Kind::App;
            g.stuck |= hangs;
        }
        g.cpu += p.cpu;
        g.memory += p.memory;
        g.moved += p.moved;
        g.procs.push(p);
    }
    for g in &mut out {
        g.cpu = g.cpu.min(1.0);
        g.procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)).then(a.id.cmp(&b.id)));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum By {
    Name,
    #[default]
    Cpu,
    Memory,
    Moved,
}

/// The order of the list. Numbers change every second, but a row must not run away from under the pointer.
#[derive(Default)]
pub struct Order {
    keys: Vec<String>,
    /// Load of the last seconds, so that a short spike does not send a row to the top and back.
    calm: HashMap<String, f64>,
}
impl Order {
    /// `hold`: somebody is about to click. What is there stays where it is, and what is new goes to the end.
    pub fn sort(&mut self, list: &mut [Group], by: By, back: bool, hold: bool) {
        let was = std::mem::take(&mut self.calm);
        for g in list.iter() {
            let now = match by {
                By::Cpu => g.cpu as f64,
                By::Memory => g.memory as f64,
                By::Moved => g.moved,
                By::Name => 0.0,
            };
            self.calm.insert(g.key.clone(), was.get(&g.key).map_or(now, |w| (w + now) / 2.0));
        }
        let calm = &self.calm;
        list.sort_by(|a, b| {
            let r = calm[&b.key].total_cmp(&calm[&a.key]).then(b.memory.cmp(&a.memory).then_with(|| a.key.cmp(&b.key)));
            let r = if by == By::Name { a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.key.cmp(&b.key)) } else { r };
            if back {
                r.reverse()
            } else {
                r
            }
        });
        if hold {
            let place: HashMap<&str, usize> = self.keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
            list.sort_by_key(|g| place.get(g.key.as_str()).copied().unwrap_or(usize::MAX));
        }
        self.keys = list.iter().map(|g| g.key.clone()).collect();
    }
    /// Something else is being compared.
    pub fn reset(&mut self) {
        *self = Order::default();
    }
}

/// One line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The place of the group.
    Group(usize),
    /// And of the process in it.
    Proc(usize, usize),
}
/// The lines to show: what fits the words typed and the kind, with the processes of what is open.
pub fn rows(list: &[Group], query: &str, kind: Option<Kind>, open: &HashSet<String>) -> Vec<Row> {
    let q = query.trim();
    let fits = |g: &Group| {
        let number = |p: &Proc| p.id.pid.to_string() == q;
        q.is_empty() || crate::search::score(q, &g.name).is_some() || g.procs.iter().any(|p| number(p) || crate::search::score(q, &p.name).is_some())
    };
    let mut out = vec![];
    for (i, g) in list.iter().enumerate().filter(|(_, g)| kind.is_none_or(|k| g.kind == k) && fits(g)) {
        out.push(Row::Group(i));
        if g.procs.len() > 1 && open.contains(&g.key) {
            out.extend((0..g.procs.len()).map(|n| Row::Proc(i, n)));
        }
    }
    out
}

/// The last readings of one thing, for a graph.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    values: VecDeque<f32>,
}
impl History {
    pub const LEN: usize = 60;
    pub fn push(&mut self, v: f32) {
        if self.values.len() == Self::LEN {
            self.values.pop_front();
        }
        self.values.push_back(if v.is_finite() { v.max(0.0) } else { 0.0 });
    }
    /// From 0 to 1, oldest first; as many as there are.
    pub fn of(&self, most: f32) -> Vec<f32> {
        self.values.iter().map(|v| (v / most.max(f32::MIN_POSITIVE)).min(1.0)).collect()
    }
    pub fn len(&self) -> usize {
        self.values.len()
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
    /// The top of a graph for something without a limit: the largest reading, but never less than `least`.
    pub fn top(&self, least: f32) -> f32 {
        self.values.iter().copied().fold(least, f32::max)
    }
}
impl Default for History {
    fn default() -> Self {
        History { values: VecDeque::with_capacity(Self::LEN) }
    }
}

/// Below ten with a digit after the point, and never `0.0` for something that does work.
pub fn percent(share: f32) -> String {
    let p = share.clamp(0.0, 1.0) * 100.0;
    let s = match p {
        p if p < 0.05 => "0".into(),
        p if p < 9.95 => format!("{p:.1}"),
        p => format!("{p:.0}"),
    };
    crate::i18n::percent(if crate::i18n::decimal_comma() { s.replace('.', ",") } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: &str = r"C:\Windows";
    fn raw(pid: u32, born: u64, used: u64, moved: u64) -> Raw {
        Raw { id: Id { pid, born }, parent: 0, name: format!("{pid}.exe"), used, memory: 1, moved }
    }
    fn at(name: &str, path: &str) -> Proc {
        Proc { id: Id { pid: 100, born: 1 }, name: name.into(), path: path.into(), ..Default::default() }
    }
    fn busy(pid: u32, path: &str, cpu: f32) -> Proc {
        Proc { id: Id { pid, born: 1 }, name: path.rsplit('\\').next().unwrap().into(), path: path.into(), cpu, memory: 10, ..Default::default() }
    }

    #[test]
    fn a_share_is_of_all_cores_and_of_the_time_since() {
        let mut m = Meter::default();
        let v = m.turn(vec![raw(9, 1, 50_000_000, 7)], 0, 4);
        assert_eq!((v[0].cpu, v[0].moved), (0.0, 0.0), "the first look has nothing to compare with");
        // One second in which one of four cores was busy, and 1000 bytes went by.
        let v = m.turn(vec![raw(9, 1, 60_000_000, 1007)], 10_000_000, 4);
        assert_eq!((v[0].cpu, v[0].moved), (0.25, 1000.0));
        // The same work in twice the time.
        assert_eq!(m.turn(vec![raw(9, 1, 70_000_000, 1007)], 30_000_000, 4)[0].cpu, 0.125);
    }
    #[test]
    fn a_number_used_again_is_another_process() {
        let mut m = Meter::default();
        m.turn(vec![raw(9, 1, 90_000_000, 0)], 0, 1);
        // Began since, so its own time counts and nothing of the old one's.
        assert_eq!(m.turn(vec![raw(9, 2, 5_000_000, 0)], 10_000_000, 1)[0].cpu, 0.5);
        m.rest();
        assert_eq!(m.turn(vec![raw(9, 2, 9_000_000, 0)], 20_000_000, 1)[0].cpu, 0.0, "after a break there is nothing to compare with");
    }
    #[test]
    fn what_windows_cannot_do_without_is_never_ended() {
        let c = |n: &str, p: &str| care(&at(n, p), WIN, r"C:\Apps\skew.exe");
        for n in ["csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "smss.exe", "Registry", "Memory Compression", "Secure System"] {
            assert_eq!(c(n, ""), Care::Never, "{n}");
        }
        assert_eq!(c("LSASS.EXE", r"c:\windows\System32\lsass.exe"), Care::Never);
        assert_eq!(care(&Proc { id: Id { pid: 4, born: 0 }, ..at("anything", r"D:\x.exe") }, WIN, ""), Care::Never);
        assert_eq!(c("svchost.exe", r"C:\Windows\System32\svchost.exe"), Care::Service);
        assert_eq!(c("explorer.exe", r"C:\Windows\explorer.exe"), Care::Desktop);
        assert_eq!(c("dwm.exe", ""), Care::Screen);
        assert_eq!(c("skew.exe", r"c:\apps\SKEW.exe"), Care::Ours);
        assert_eq!(c("notepad.exe", r"C:\Windows\notepad.exe"), Care::Free);
    }
    #[test]
    fn a_borrowed_name_protects_nobody() {
        for p in [r"C:\Users\a\AppData\Local\Temp\csrss.exe", r"C:\Windows2\csrss.exe", r"D:\Windows\csrss.exe"] {
            assert_eq!(care(&at("csrss.exe", p), WIN, ""), Care::Free, "{p}");
        }
    }
    #[test]
    fn one_line_for_a_program_with_many_processes() {
        let v = vec![busy(0, "idle", 0.9), busy(5, r"C:\B\b.exe", 0.1), busy(6, r"C:\b\B.exe", 0.2), busy(7, r"C:\Windows\x.exe", 0.0), busy(8, r"C:\D\b.exe", 0.0)];
        let g = group(v, WIN, &HashMap::from([(5, true)]), |p| (p == r"C:\B\b.exe").then(|| "Browser".into()));
        assert_eq!(g.len(), 3, "the same name in another folder is another program");
        assert_eq!((g[0].name.as_str(), g[0].procs.len(), g[0].kind, g[0].stuck, g[0].memory), ("Browser", 2, Kind::App, true, 20));
        assert!((g[0].cpu - 0.3).abs() < 1e-6);
        assert_eq!(g[0].procs[0].id.pid, 6);
        assert_eq!((g[1].kind, g[2].kind, g[2].name.as_str()), (Kind::Windows, Kind::Background, "b"));
    }
    #[test]
    fn web_pages_count_for_the_program_that_shows_them() {
        const WEB: &str = r"C:\Program Files (x86)\Microsoft\EdgeWebView\msedgewebview2.exe";
        let web = |pid, parent, born| Proc { parent, id: Id { pid, born }, ..busy(pid, WEB, 0.1) };
        let sizes = |v: Vec<Proc>| group(v, WIN, &HashMap::new(), |_| None).into_iter().map(|g| (g.name, g.procs.len())).collect::<Vec<_>>();
        let player = Proc { id: Id { pid: 9, born: 5 }, ..busy(9, r"C:\P\player.exe", 0.1) };
        assert_eq!(sizes(vec![web(20, 10, 7), web(10, 9, 6), player.clone(), web(30, 77, 6)]), [("player".to_string(), 3), ("msedgewebview2".to_string(), 1)]);
        assert_eq!(sizes(vec![web(10, 9, 4), player]), [("msedgewebview2".to_string(), 1), ("player".to_string(), 1)], "the number was given away again");
        let shell = busy(3, r"C:\Windows\explorer.exe", 0.0);
        assert_eq!(sizes(vec![shell, web(10, 3, 6)]).len(), 2, "whoever only starts programs is not one");
        assert_eq!(sizes(vec![web(10, 11, 6), web(11, 10, 6)]).len(), 1, "a circle ends");
    }
    #[test]
    fn a_group_is_as_delicate_as_its_most_delicate_part() {
        let g = Group { procs: vec![at("a.exe", r"C:\a.exe"), at("svchost.exe", "")], ..Default::default() };
        assert_eq!(g.care(WIN, ""), Care::Service);
        assert_eq!(Group::default().care(WIN, ""), Care::Never);
    }
    fn names(l: &[Group]) -> String {
        l.iter().map(|g| g.key.as_str()).collect()
    }
    fn load(v: &[(&str, f32)]) -> Vec<Group> {
        v.iter().map(|(k, c)| Group { key: k.to_string(), name: k.to_string(), cpu: *c, ..Default::default() }).collect()
    }
    #[test]
    fn rows_stay_while_somebody_is_about_to_click() {
        let mut o = Order::default();
        let mut l = load(&[("a", 0.1), ("b", 0.5), ("c", 0.3)]);
        o.sort(&mut l, By::Cpu, false, false);
        assert_eq!(names(&l), "bca");
        let mut l = load(&[("a", 0.9), ("c", 0.0), ("d", 1.0), ("b", 0.0)]);
        o.sort(&mut l, By::Cpu, false, true);
        assert_eq!(names(&l), "bcad");
        o.sort(&mut l, By::Cpu, false, false);
        assert_eq!(names(&l), "dabc");
        o.sort(&mut l, By::Name, true, false);
        assert_eq!(names(&l), "dcba");
    }
    #[test]
    fn a_short_spike_does_not_reach_the_top() {
        let mut o = Order::default();
        o.sort(&mut load(&[("a", 0.4), ("b", 0.0)]), By::Cpu, false, false);
        let mut l = load(&[("a", 0.4), ("b", 0.5)]);
        o.sort(&mut l, By::Cpu, false, false);
        assert_eq!(names(&l), "ab");
        o.sort(&mut l, By::Cpu, false, false);
        o.sort(&mut l, By::Cpu, false, false);
        assert_eq!(names(&l), "ba", "but what stays busy does");
    }
    #[test]
    fn finds_by_name_file_and_number() {
        let v = vec![busy(51, r"C:\B\b.exe", 0.1), busy(6, r"C:\B\b.exe", 0.2), busy(7, r"C:\C\cat.exe", 0.0)];
        let g = group(v, WIN, &HashMap::new(), |p| p.contains("b.exe").then(|| "Browser".into()));
        let r = |q: &str, k, open: &[&str]| rows(&g, q, k, &open.iter().map(|s| s.to_string()).collect());
        assert_eq!(r("", None, &[]), [Row::Group(0), Row::Group(1)]);
        assert_eq!(r("brow", None, &[r"c:\b\b.exe", r"c:\c\cat.exe"]), [Row::Group(0), Row::Proc(0, 0), Row::Proc(0, 1)]);
        assert_eq!(r("51", None, &[]), [Row::Group(0)]);
        assert_eq!(r("cat.exe", None, &[r"c:\c\cat.exe"]), [Row::Group(1)], "a single process has nothing to open");
        assert!(r("", Some(Kind::App), &[]).is_empty());
    }
    #[test]
    fn graphs() {
        let mut h = History::default();
        (0..100).for_each(|i| h.push(i as f32));
        h.push(f32::NAN);
        assert_eq!((h.len(), h.top(1.0), h.top(500.0)), (History::LEN, 99.0, 500.0));
        assert!(h.of(50.0).iter().all(|v| (0.0..=1.0).contains(v)));
        assert!(History::default().of(0.0).is_empty());
    }
    #[test]
    fn percentages() {
        assert_eq!(percent(0.0004), "0%");
        assert_eq!(percent(0.0012), "0.1%");
        assert_eq!(percent(0.0996), "10%");
        assert_eq!(percent(1.5), "100%");
    }
}
