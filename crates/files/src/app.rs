//! The window of the file manager: what it knows, and what happens when something is clicked.
use crate::disk::{read, Windows};
use crate::icons::{Got, Icons};
use crate::list::{Entry, List, Sort};
use crate::ops::{self, Answer, How, Plan, Problem, Progress, Report};
use crate::trail::Trail;
use crate::undo::{History, What};
use crate::{names, view};
use skew_core::config::Config;
use skew_core::i18n::tr;
use skew_core::{media, profile, Rect};
use skew_platform::{apps, clipboard, disk, util};
use skew_window::{App, Button, Cx, Drag, Id, Item, Key, Link, Mods, Phase, Ui};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Entry(usize),
    /// The free space around the entries.
    Empty,
    Place(PathBuf),
    /// Only Explorer shows it.
    Bin,
    Back,
    Forward,
    Up,
    /// Write the path instead of clicking it.
    Path,
    Sort(Sort),
    Grid(bool),
    Hidden(bool),
    Open,
    OpenWith,
    Cut,
    Copy,
    Paste,
    Rename,
    RenameNow,
    NewFolder,
    Delete,
    DeleteForGood,
    CopyPath,
    Terminal,
    Undo,
    Redo,
    WindowsMenu,
    Properties,
    /// What to do with one taken name, or with all.
    Answer(usize, Answer),
    AnswerAll(Answer),
    Go,
    Cancel,
    Stop,
}
pub enum Msg {
    Read(u64, Result<Vec<Entry>, String>),
    Changed(u64),
    Again(u64),
    Places(Vec<Place>),
    Icons(Vec<Got>),
    Planned(What, bool, Result<Plan, Problem>),
    Progress(Progress),
    Done(What, Turn, Report),
}
/// Whether something is done for the first time, taken back, or done again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    New,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub glyph: char,
    /// Free and all bytes of a drive.
    pub room: Option<(u64, u64)>,
}
/// One name that is taken, as it is shown.
pub struct Taken {
    pub name: String,
    pub mine: (u64, i64),
    pub theirs: (u64, i64),
    pub replace: bool,
    pub answer: Answer,
}
/// Something to settle before anything else.
pub enum Sheet {
    Taken { plan: Plan, what: What, cut: bool, rows: Vec<Taken> },
    ForGood { items: Vec<PathBuf>, no_bin: bool },
    Problems(Vec<(PathBuf, Problem)>),
}
pub struct Busy {
    pub what: What,
    pub at: Progress,
    stop: Arc<AtomicBool>,
}

pub struct Files {
    link: Option<Link<Msg>>,
    pub trail: Trail,
    pub list: List,
    /// Counts the folders and the looks at them; an answer to an older question is dropped.
    turn: u64,
    pub wrong: Option<String>,
    pub ready: bool,
    pub places: Vec<Place>,
    /// The place at the side the keyboard is on; the Recycle Bin comes after the last one.
    pub side: Option<usize>,
    pub grid: bool,
    pub icons: Icons,
    watch: Option<disk::Watch>,
    again: bool,
    pub sheet: Option<Sheet>,
    pub busy: Option<Busy>,
    pub history: History,
    pub renaming: Option<String>,
    pub writing: bool,
    /// What is being dragged, and over what.
    pub dragged: Vec<PathBuf>,
    pub over: Option<PathBuf>,
    /// Handed to Windows a moment ago; if it comes back to us, it is ours to move.
    out: Option<(Vec<PathBuf>, Instant)>,
    cut: Vec<PathBuf>,
    typed: (String, Instant),
    /// To select once they can be seen.
    pick: Vec<String>,
    closing: bool,
}

pub const FILES: Id = "files";
pub const PLACES: Id = "places";
pub const SHEET: Id = "sheet";
pub const FIND: Id = "find";
pub const PATH: Id = "path";
pub const NAME: Id = "name";

impl Files {
    pub fn new(link: Option<Link<Msg>>, at: PathBuf, pick: Option<String>) -> Files {
        let mut f = Files {
            link,
            trail: Trail::new(at),
            list: List::default(),
            turn: 0,
            wrong: None,
            ready: false,
            places: vec![],
            side: None,
            grid: false,
            icons: Icons::default(),
            watch: None,
            again: false,
            sheet: None,
            busy: None,
            history: History::default(),
            renaming: None,
            writing: false,
            dragged: vec![],
            over: None,
            out: None,
            cut: vec![],
            typed: (String::new(), Instant::now()),
            pick: pick.into_iter().collect(),
            closing: false,
        };
        if let Some(l) = f.link.clone() {
            f.icons.start(move |g| l.send(Msg::Icons(g)));
            f.look_for_places();
            f.enter();
        }
        f
    }
    pub fn here(&self) -> &Path {
        self.trail.here()
    }
    pub fn path(&self, e: &Entry) -> PathBuf {
        self.here().join(&e.name)
    }
    pub fn selection(&self) -> Vec<PathBuf> {
        self.list.selection().into_iter().map(|e| self.path(e)).collect()
    }
    /// Cut, and still waiting to be pasted.
    pub fn is_cut(&self, p: &Path) -> bool {
        self.cut.iter().any(|c| c == p)
    }

    // Folders.

    /// Tab goes from the files to the places at the side, and from there to the buttons. `None` when the key is for the files.
    fn side_key(&mut self, code: VIRTUAL_KEY, m: Mods, cx: &mut Cx<Self>) -> Option<bool> {
        let last = self.places.len();
        let Some(at) = self.side else {
            if code != VK_TAB || m.ctrl || m.alt || cx.ringed() || view::side(cx.size.0) == 0.0 {
                return None;
            }
            self.go_side(self.places.iter().position(|p| names::same(&p.path, self.here())).unwrap_or(0), cx);
            return Some(true);
        };
        match code {
            _ if m.ctrl || m.alt => {}
            VK_UP => return Some(self.go_side(at.saturating_sub(1), cx)),
            VK_DOWN => return Some(self.go_side((at + 1).min(last), cx)),
            VK_HOME => return Some(self.go_side(0, cx)),
            VK_END => return Some(self.go_side(last, cx)),
            VK_RETURN | VK_SPACE => {
                let act = self.places.get(at).map_or(Act::Bin, |p| Act::Place(p.path.clone()));
                self.hit(act, cx);
                // Still there, for the next one.
                self.side = Some(at);
                return Some(true);
            }
            VK_TAB => {
                self.side = None;
                return Some(m.shift);
            }
            VK_ESCAPE | VK_RIGHT => {
                self.side = None;
                return Some(true);
            }
            VK_SHIFT => return Some(false),
            _ => {}
        }
        self.side = None;
        None
    }
    fn go_side(&mut self, to: usize, cx: &mut Cx<Self>) -> bool {
        self.side = Some(to);
        if to < self.places.len() {
            cx.see(PLACES, to);
        } else {
            cx.say(tr("Recycle Bin"));
        }
        true
    }
    fn look_for_places(&self) {
        let Some(l) = &self.link else { return };
        l.work(|l| {
            let names = [tr("Home"), tr("Desktop"), tr("Documents"), tr("Downloads"), tr("Pictures"), tr("Music"), tr("Videos")];
            let glyphs = ['\u{E80F}', '\u{E8FC}', '\u{E8A5}', '\u{E896}', '\u{E8B9}', '\u{E8D6}', '\u{E714}'];
            let mut v: Vec<Place> = disk::own_folders().into_iter().enumerate().filter_map(|(i, p)| Some(Place { name: names[i].into(), path: p?, glyph: glyphs[i], room: None })).collect();
            // The own folders are there at once; a drive that is asleep takes its time.
            l.send(Msg::Places(v.clone()));
            v.extend(disk::drives().into_iter().map(|d| {
                let letter = names::shown(&d.path);
                Place {
                    name: if d.label.is_empty() { letter } else { format!("{} ({letter})", d.label) },
                    path: d.path,
                    glyph: match d.kind {
                        disk::DriveKind::Fixed => '\u{EDA2}',
                        disk::DriveKind::Removable => '\u{E88E}',
                        disk::DriveKind::Network => '\u{E8CE}',
                        disk::DriveKind::Disc => '\u{E958}',
                    },
                    room: (d.size > 0).then_some((d.free, d.size)),
                }
            }));
            l.send(Msg::Places(v));
        });
    }
    /// The folder is another one now.
    fn enter(&mut self) {
        self.turn += 1;
        self.watch = None;
        self.icons.turn();
        self.reload();
        let (Some(l), turn, at) = (self.link.clone(), self.turn, self.here().to_path_buf()) else { return };
        if !disk::leaves(&at) {
            self.watch = disk::Watch::new(&at, move || _ = l.send(Msg::Changed(turn))).ok();
        }
    }
    fn reload(&mut self) {
        let Some(l) = &self.link else { return };
        let (turn, at) = (self.turn, self.here().to_path_buf());
        l.work(move |l| _ = l.send(Msg::Read(turn, read(&at).map_err(|e| said(&e.into())))));
    }
    fn go(&mut self, to: PathBuf, cx: &mut Cx<Self>) {
        self.trail.go(to);
        self.arrive(None, cx);
    }
    fn arrive(&mut self, pick: Option<PathBuf>, cx: &mut Cx<Self>) {
        self.pick = pick.iter().map(|p| names::shown(p)).collect();
        self.renaming = None;
        self.writing = false;
        self.ready = false;
        cx.set_text(FIND, "");
        cx.focus(None);
        self.enter();
    }
    fn open(&mut self, cx: &mut Cx<Self>) {
        let all: Vec<Entry> = self.list.selection().into_iter().cloned().collect();
        if let [e] = &all[..] {
            if e.folder {
                return self.go(self.path(e), cx);
            }
        }
        // One window shows all of the pictures and videos, however many there are.
        let (media, all): (Vec<Entry>, Vec<Entry>) = all.into_iter().partition(|e| !e.folder && media::kind(&e.name).is_some());
        if !media.is_empty() {
            let media: Vec<PathBuf> = media.iter().map(|e| self.path(e)).collect();
            disk::shell_thread("open", move || {
                media.iter().take(20).for_each(|p| apps::opened(&p.to_string_lossy()));
                view_media(media);
            });
        }
        // Whoever presses Enter with everything selected did not mean that.
        for e in all.iter().take(20) {
            let p = self.path(e).to_string_lossy().into_owned();
            if e.folder {
                new_window(&p);
            } else {
                // Windows may take its time to find out what opens it.
                disk::shell_thread("open", move || {
                    if util::open(&p) {
                        apps::opened(&p);
                    }
                });
            }
        }
    }

    // Changing files.

    /// Starts work that changes files. There is one at a time, or undoing would not know what came last.
    fn work(&mut self, what: What, turn: Turn, f: impl FnOnce(ops::Watch) -> Report + Send + 'static) {
        let Some(l) = self.link.clone().filter(|_| self.busy.is_none()) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        self.busy = Some(Busy { what, at: Progress::default(), stop: stop.clone() });
        l.work(move |l| {
            let mut last = Instant::now();
            let r = f(&mut |p| {
                if last.elapsed() > Duration::from_millis(80) {
                    last = Instant::now();
                    l.send(Msg::Progress(p.clone()));
                }
                !stop.load(Relaxed)
            });
            l.send(Msg::Done(what, turn, r));
        });
    }
    fn bring(&mut self, how: How, items: Vec<PathBuf>, into: PathBuf, cut: bool) {
        let Some(l) = self.link.clone().filter(|_| self.busy.is_none() && !items.is_empty()) else { return };
        let what = if how == How::Copy { What::Copy } else { What::Move };
        // Looking through a large folder can take a while too.
        self.busy = Some(Busy { what, at: Progress::default(), stop: Default::default() });
        l.work(move |l| {
            let p = ops::plan(&Windows, how, &items, &into);
            l.send(Msg::Planned(what, cut, p));
        });
    }
    fn delete(&mut self, items: Vec<PathBuf>, for_good: bool) {
        if !items.is_empty() {
            self.work(What::Delete, Turn::New, move |w| ops::delete(&Windows, &items, for_good, w));
        }
    }
    fn done(&mut self, what: What, turn: Turn, r: Report, cx: &mut Cx<Self>) {
        self.busy = None;
        match turn {
            Turn::New => self.history.add(what, &r),
            Turn::Undo => self.history.undone(what, &r),
            Turn::Redo => self.history.redone(what, &r),
        }
        if turn == Turn::New && what != What::Delete {
            self.pick = r.names;
        }
        if !r.problems.is_empty() {
            let no_bin = turn == Turn::New && what == What::Delete && r.problems.iter().all(|p| p.1 == Problem::NoBin);
            self.sheet = Some(if no_bin { Sheet::ForGood { items: r.problems.into_iter().map(|p| p.0).collect(), no_bin } } else { Sheet::Problems(r.problems) });
        }
        self.reload();
        if self.closing {
            cx.close();
        }
    }
    /// The answers are given, or there was nothing to ask.
    fn start(&mut self, plan: Plan, what: What, cut: bool, cx: &Cx<Self>) {
        if cut {
            clipboard::clear(cx.window());
            self.cut.clear();
        }
        self.work(what, Turn::New, move |w| ops::run(&Windows, plan, w));
    }
    fn undo(&mut self, turn: Turn) {
        if self.busy.is_some() {
            return;
        }
        if let Some(s) = if turn == Turn::Undo { self.history.take_undo() } else { self.history.take_redo() } {
            self.work(s.what, turn, move |w| s.run(&Windows, w));
        }
    }
    fn rename(&mut self, cx: &mut Cx<Self>) {
        let new = cx.text(NAME).trim().to_string();
        let Some(old) = self.renaming.take() else { return };
        cx.focus(None);
        let from = self.here().join(old);
        self.work(What::Rename, Turn::New, move |_| ops::rename(&Windows, &from, &new));
    }

    fn menu(&mut self, at: (f32, f32), on_entry: bool, cx: &mut Cx<Self>) {
        let mut v = vec![];
        if on_entry {
            let one = self.list.selected().len() == 1;
            v.push(Item::new('\u{E8E5}', tr("Open"), Act::Open).hint("Enter"));
            if one && self.list.selection().first().is_some_and(|e| !e.folder) {
                v.push(Item::new('\u{E7AC}', tr("Open with"), Act::OpenWith));
            }
            v.push(Item::Line);
            v.push(Item::new('\u{E8C6}', tr("Cut"), Act::Cut).hint("Ctrl+X"));
            v.push(Item::new('\u{E8C8}', tr("Copy"), Act::Copy).hint("Ctrl+C"));
            v.push(Item::new('\u{E71B}', tr("Copy the path"), Act::CopyPath));
            v.push(Item::Line);
            if one {
                v.push(Item::new('\u{E8AC}', tr("Rename"), Act::Rename).hint("F2"));
            }
            v.push(Item::new('\u{E74D}', tr("Delete"), Act::Delete).hint("Del"));
            v.push(Item::Line);
            v.push(Item::new('\u{E712}', tr("More from Windows"), Act::WindowsMenu));
            if one {
                v.push(Item::new('\u{E946}', tr("Properties"), Act::Properties).hint("Alt+Enter"));
            }
        } else {
            v.push(Item::new('\u{E8F4}', tr("New folder"), Act::NewFolder).hint("Ctrl+Shift+N"));
            v.push(if clipboard::has_files() { Item::new('\u{E77F}', tr("Paste"), Act::Paste).hint("Ctrl+V") } else { Item::Off(tr("Paste").into()) });
            v.push(Item::Line);
            if let Some(w) = self.history.next_undo() {
                v.push(Item::new('\u{E7A7}', view::undo_name(w), Act::Undo).hint("Ctrl+Z"));
            }
            if self.history.next_redo().is_some() {
                v.push(Item::new('\u{E7A6}', tr("Redo"), Act::Redo).hint("Ctrl+Y"));
            }
            v.push(Item::new('\u{ED1A}', if self.list.hidden { tr("Do not show hidden files") } else { tr("Show hidden files") }, Act::Hidden(!self.list.hidden)).hint("Ctrl+H"));
            v.push(Item::new('\u{E756}', tr("Open in Terminal"), Act::Terminal));
            v.push(Item::Line);
            v.push(Item::new('\u{E946}', tr("Properties"), Act::Properties));
        }
        cx.menu(at, v);
    }
    /// Files were let go over something of ours.
    fn drop_on(&mut self, items: Vec<PathBuf>, into: PathBuf, ours: bool) {
        // What comes from elsewhere is copied: a program may still need the file it offered.
        let how = match (ours, util::pressed(VK_CONTROL), util::pressed(VK_SHIFT)) {
            (false, ..) | (_, true, _) => How::Copy,
            (_, _, true) => How::Move,
            _ if items.iter().all(|i| disk::same_volume(i, &into)) => How::Move,
            _ => How::Copy,
        };
        self.bring(how, items, into, false);
    }
    fn folder_under(&self, a: &Option<Act>) -> Option<PathBuf> {
        match a {
            Some(Act::Entry(i)) => self.list.get(*i).filter(|e| e.folder).map(|e| self.path(e)),
            Some(Act::Place(p)) => Some(p.clone()),
            _ => None,
        }
    }
    fn step(&mut self, by: isize, shift: bool, cx: &mut Cx<Self>) {
        if let Some(i) = self.list.step(by, shift) {
            self.see(i, cx);
        }
    }
    fn see(&self, i: usize, cx: &mut Cx<Self>) {
        cx.see(FILES, i / view::columns(self.grid, cx.size.0));
    }
}

/// The words for something that went wrong.
pub fn said(p: &Problem) -> String {
    match p {
        Problem::Taken => tr("There is something with this name already"),
        Problem::Gone => tr("It is no longer there"),
        Problem::NotAllowed => tr("Windows did not allow it"),
        Problem::InUse => tr("Another program is using it"),
        Problem::Full => tr("There is not enough room"),
        Problem::NoBin => tr("This place has no Recycle Bin, so nothing was replaced"),
        Problem::IntoItself => tr("A folder cannot go into itself"),
        Problem::Link => tr("Links stay where they are"),
        Problem::Changed => tr("It changed while it was being copied"),
        Problem::NotEmpty => tr("There is something new in it"),
        Problem::BadName(names::Bad::TooLong) => tr("This name is too long"),
        Problem::BadName(names::Bad::Empty) => tr("A name is needed"),
        Problem::BadName(_) => tr("Windows does not allow this name"),
        Problem::Other(s) => return s.clone(),
    }
    .into()
}
/// Show them in our own window for pictures and videos, or with what Windows has for them.
fn view_media(all: Vec<PathBuf>) {
    // Only Skew itself has that window in it.
    let me = std::env::current_exe().ok().filter(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("skew")));
    let wanted = || Config::load(&profile::settings(&util::data_dir())).general.view_media;
    if let Some(me) = me.filter(|_| wanted()) {
        // Windows takes no longer line than this.
        let mut room = 30_000;
        let fit = all.iter().take_while(|p| {
            room -= p.as_os_str().len() as i32 + 3;
            room > 0
        });
        if std::process::Command::new(me).arg("--view").args(fit).spawn().is_ok() {
            return;
        }
    }
    for p in all.iter().take(20) {
        let _ = util::open(&p.to_string_lossy());
    }
}
pub fn new_window(p: &str) {
    if let Ok(me) = std::env::current_exe() {
        // A backslash at the end would protect the quote after it, so the path goes as an argument of its own.
        let _ = std::process::Command::new(me).arg("--files").arg(p).spawn();
    }
}

impl App for Files {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        names::shown(self.here())
    }
    fn draw(&self, ui: &mut Ui<Act>) {
        view::draw(self, ui);
    }
    fn row(&self, list: Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        view::row(self, list, i, r, ui);
    }
    fn act(&mut self, act: Act, how: skew_window::How, cx: &mut Cx<Self>) {
        self.side = None;
        match how.button {
            Button::Back => return self.act(Act::Back, Default::default(), cx),
            Button::Forward => return self.act(Act::Forward, Default::default(), cx),
            Button::Middle => {
                if let Some(p) = self.folder_under(&Some(act)) {
                    new_window(&p.to_string_lossy());
                }
                return;
            }
            Button::Right => {
                match act {
                    Act::Entry(i) => {
                        if !self.list.is_selected(i) {
                            self.list.pick(i);
                        }
                        self.menu(how.at, true, cx);
                    }
                    Act::Empty => {
                        self.list.clear();
                        self.menu(how.at, false, cx);
                    }
                    _ => {}
                }
                return;
            }
            Button::Left => {}
        }
        let window = cx.window();
        match act {
            Act::Entry(i) => match how.mods {
                _ if how.double => {
                    self.list.pick(i);
                    self.open(cx);
                }
                Mods { shift: true, ctrl, .. } => self.list.reach(i, ctrl),
                Mods { ctrl: true, .. } => self.list.flip(i),
                _ => self.list.pick(i),
            },
            Act::Empty => self.list.clear(),
            Act::Place(p) => self.go(p, cx),
            Act::Bin => _ = util::run("explorer.exe", "shell:RecycleBinFolder", false),
            Act::Back => {
                let from = self.here().to_path_buf();
                if self.trail.back() {
                    self.arrive(Some(from), cx);
                }
            }
            Act::Forward => {
                if self.trail.forward() {
                    self.arrive(None, cx);
                }
            }
            Act::Up => {
                if let Some(from) = self.trail.up() {
                    self.arrive(Some(from), cx);
                }
            }
            Act::Path => {
                self.writing = true;
                cx.set_text(PATH, &self.here().to_string_lossy());
                cx.focus(Some(PATH));
            }
            Act::Sort(s) => self.list.order(s),
            Act::Grid(on) => {
                self.grid = on;
                cx.rewind(FILES);
            }
            Act::Hidden(on) => self.list.show_hidden(on),
            Act::Open => self.open(cx),
            Act::OpenWith => {
                if let Some(p) = self.selection().pop() {
                    disk::shell_thread("open", move || disk::open_with(&p));
                }
            }
            Act::Cut | Act::Copy => {
                let all = self.selection();
                let names: Vec<String> = all.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                if !names.is_empty() && clipboard::write_files(window, &names, act == Act::Cut) {
                    self.cut = if act == Act::Cut { all } else { vec![] };
                }
            }
            Act::Paste => {
                if let Some((l, cut)) = clipboard::read_files(window) {
                    self.bring(if cut { How::Move } else { How::Copy }, l.into_iter().map(PathBuf::from).collect(), self.here().into(), cut);
                }
            }
            Act::Rename => {
                if let [e] = &self.list.selection()[..] {
                    let name = e.name.clone();
                    cx.set_text(NAME, &name);
                    cx.focus(Some(NAME));
                    self.renaming = Some(name);
                }
            }
            Act::RenameNow => self.rename(cx),
            Act::NewFolder => {
                let (at, name) = (self.here().to_path_buf(), tr("New folder"));
                self.work(What::NewFolder, Turn::New, move |_| ops::new_folder(&Windows, &at, name));
            }
            Act::Delete => self.delete(self.selection(), false),
            Act::DeleteForGood => {
                let items = self.selection();
                if !items.is_empty() {
                    self.sheet = Some(Sheet::ForGood { items, no_bin: false });
                }
            }
            Act::CopyPath => {
                let all: Vec<String> = self.selection().iter().map(|p| p.to_string_lossy().into_owned()).collect();
                clipboard::write(window, &clipboard::Clip::Text(all.join("\r\n")));
            }
            Act::Terminal => {
                let at = self.here().to_path_buf();
                let start = |p: &str| std::process::Command::new(p).current_dir(&at).spawn();
                let _ = start("wt.exe").or_else(|_| start("powershell.exe"));
            }
            Act::Undo => self.undo(Turn::Undo),
            Act::Redo => self.undo(Turn::Redo),
            Act::WindowsMenu => {
                if let Err(e) = disk::windows_menu(window, &self.selection(), util::cursor()) {
                    self.sheet = Some(Sheet::Problems(vec![(self.here().into(), Problem::Other(e.message()))]));
                }
            }
            Act::Properties => {
                let p = self.selection().pop().unwrap_or_else(|| self.here().into());
                disk::properties(window, &p);
            }
            Act::Answer(i, a) => {
                if let Some(Sheet::Taken { rows, .. }) = &mut self.sheet {
                    if let Some(r) = rows.get_mut(i).filter(|r| r.replace || a != Answer::Replace) {
                        r.answer = a;
                    }
                }
            }
            Act::AnswerAll(a) => {
                if let Some(Sheet::Taken { rows, .. }) = &mut self.sheet {
                    rows.iter_mut().filter(|r| r.replace || a != Answer::Replace).for_each(|r| r.answer = a);
                }
            }
            Act::Go => match self.sheet.take() {
                Some(Sheet::Taken { mut plan, what, cut, rows }) => {
                    for (t, r) in plan.clashes().into_iter().zip(rows) {
                        t.clash.as_mut().unwrap().answer = r.answer;
                    }
                    self.start(plan, what, cut, cx);
                }
                Some(Sheet::ForGood { items, .. }) => self.delete(items, true),
                _ => {}
            },
            Act::Cancel => {
                self.sheet = None;
                self.renaming = None;
                self.writing = false;
                cx.focus(None);
            }
            Act::Stop => {
                if let Some(b) = &self.busy {
                    b.stop.store(true, Relaxed);
                }
            }
        }
    }
    fn drag(&mut self, d: Drag<Act>, cx: &mut Cx<Self>) {
        if self.sheet.is_some() {
            return;
        }
        if d.phase == Phase::Begin {
            if let Some(Act::Entry(i)) = d.act {
                if !self.list.is_selected(i) {
                    self.list.pick(i);
                }
                self.dragged = self.selection();
            }
        }
        if self.dragged.is_empty() {
            return;
        }
        // Onto itself is nowhere.
        self.over = self.folder_under(&d.over).filter(|p| !self.dragged.contains(p) && !names::same(p, self.here()));
        let (w, h) = cx.size;
        let outside = d.at.0 < 0.0 || d.at.1 < 0.0 || d.at.0 > w || d.at.1 > h;
        match d.phase {
            Phase::End(done) => {
                let items = std::mem::take(&mut self.dragged);
                if let Some(into) = self.over.take().filter(|_| done) {
                    self.drop_on(items, into, true);
                }
            }
            _ if outside => {
                let items = std::mem::take(&mut self.dragged);
                self.over = None;
                let _ = disk::drag(cx.window(), &items);
                self.out = Some((items, Instant::now()));
            }
            _ => {}
        }
    }
    fn dropped(&mut self, files: Vec<String>, over: Option<Act>, _: &mut Cx<Self>) {
        let items: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
        let ours = self.out.take().is_some_and(|(l, t)| t.elapsed() < Duration::from_secs(2) && l == items);
        let into = self.folder_under(&over).unwrap_or_else(|| self.here().into());
        // Our own files, let go where they came from.
        if self.sheet.is_none() && !(ours && names::same(&into, self.here())) {
            self.drop_on(items, into, ours);
        }
    }
    fn key(&mut self, k: Key, cx: &mut Cx<Self>) -> bool {
        let (code, m) = (VIRTUAL_KEY(k.code), k.mods);
        if self.sheet.is_some() {
            return match code {
                VK_ESCAPE => self.hit(Act::Cancel, cx),
                // Never for something that cannot be taken back.
                VK_RETURN if !matches!(self.sheet, Some(Sheet::ForGood { .. })) => self.hit(Act::Go, cx),
                _ => false,
            };
        }
        if let Some(f) = cx.focused() {
            return match (code, f) {
                (VK_ESCAPE, FIND) => {
                    cx.set_text(FIND, "");
                    self.list.filter("");
                    cx.focus(None);
                    true
                }
                (VK_ESCAPE, _) => self.hit(Act::Cancel, cx),
                (VK_RETURN, NAME) => self.hit(Act::RenameNow, cx),
                (VK_RETURN, PATH) => {
                    let p = crate::takeover::target(cx.text(PATH).trim().trim_matches('"'));
                    if p.is_dir() && disk::is_place(&p) {
                        self.go(p, cx);
                    } else if p.is_file() {
                        self.trail.go(p.parent().unwrap_or(&p));
                        self.arrive(Some(p), cx);
                    } else {
                        self.sheet = Some(Sheet::Problems(vec![(p, Problem::Gone)]));
                    }
                    true
                }
                (VK_RETURN | VK_DOWN, _) => {
                    cx.focus(None);
                    self.step(0, false, cx);
                    true
                }
                _ => false,
            };
        }
        if let Some(used) = self.side_key(code, m, cx) {
            return used;
        }
        let cols = view::columns(self.grid, cx.size.0) as isize;
        let page = view::page(self.grid, cx.size.1) as isize * cols;
        // Any other key ends the name that is being typed.
        if m.ctrl || m.alt || !matches!(k.code, 0x30..=0x39 | 0x41..=0x5A) {
            self.typed.0.clear();
        }
        match (code, m.ctrl, m.shift, m.alt) {
            (VK_LEFT, _, _, true) | (VK_BROWSER_BACK, ..) => self.hit(Act::Back, cx),
            (VK_RIGHT, _, _, true) | (VK_BROWSER_FORWARD, ..) => self.hit(Act::Forward, cx),
            (VK_UP, _, _, true) | (VK_BACK, false, _, false) => self.hit(Act::Up, cx),
            (VK_RETURN, _, _, true) => self.hit(Act::Properties, cx),
            (VK_D, _, _, true) | (VK_L, true, _, _) => self.hit(Act::Path, cx),
            (_, _, _, true) => false,
            (VK_RETURN, ..) => self.hit(Act::Open, cx),
            (VK_UP, _, s, _) => {
                self.step(-cols, s, cx);
                true
            }
            (VK_DOWN, _, s, _) => {
                self.step(cols, s, cx);
                true
            }
            (VK_LEFT, _, s, _) if self.grid => {
                self.step(-1, s, cx);
                true
            }
            (VK_RIGHT, _, s, _) if self.grid => {
                self.step(1, s, cx);
                true
            }
            (VK_PRIOR, _, s, _) => {
                self.step(-page, s, cx);
                true
            }
            (VK_NEXT, _, s, _) => {
                self.step(page, s, cx);
                true
            }
            (VK_HOME, _, s, _) => {
                self.step(isize::MIN / 2, s, cx);
                true
            }
            (VK_END, _, s, _) => {
                self.step(isize::MAX / 2, s, cx);
                true
            }
            (VK_DELETE, _, true, _) => self.hit(Act::DeleteForGood, cx),
            (VK_DELETE, ..) => self.hit(Act::Delete, cx),
            (VK_F2, ..) => self.hit(Act::Rename, cx),
            (VK_F5, ..) => {
                self.look_for_places();
                self.reload();
                true
            }
            (VK_F3, ..) | (VK_F, true, _, _) => {
                cx.focus(Some(FIND));
                true
            }
            (VK_ESCAPE, ..) => {
                self.list.clear();
                true
            }
            (VK_A, true, _, _) => {
                self.list.all();
                true
            }
            (VK_C, true, _, _) => self.hit(Act::Copy, cx),
            (VK_X, true, _, _) => self.hit(Act::Cut, cx),
            (VK_V, true, _, _) => self.hit(Act::Paste, cx),
            (VK_Z, true, false, _) => self.hit(Act::Undo, cx),
            (VK_Y, true, _, _) | (VK_Z, true, true, _) => self.hit(Act::Redo, cx),
            (VK_N, true, true, _) => self.hit(Act::NewFolder, cx),
            (VK_N, true, false, _) => {
                new_window(&self.here().to_string_lossy());
                true
            }
            (VK_H, true, _, _) => self.hit(Act::Hidden(!self.list.hidden), cx),
            (VK_W, true, _, _) => {
                cx.close();
                true
            }
            // The first letters of a name.
            (_, false, _, _) if matches!(k.code, 0x30..=0x39 | 0x41..=0x5A) => {
                if self.typed.1.elapsed() > Duration::from_millis(900) {
                    self.typed.0.clear();
                }
                self.typed.0.push(k.code as u8 as char);
                self.typed.1 = Instant::now();
                if let Some(i) = self.list.type_to(&self.typed.0.clone()) {
                    self.see(i, cx);
                }
                true
            }
            _ => false,
        }
    }
    fn typed(&mut self, field: Id, text: &str, cx: &mut Cx<Self>) {
        if field == FIND {
            self.list.filter(text);
            cx.rewind(FILES);
        }
    }
    fn message(&mut self, m: Msg, cx: &mut Cx<Self>) {
        match m {
            Msg::Read(turn, _) if turn != self.turn => cx.still(),
            Msg::Read(_, r) => {
                let new = !std::mem::replace(&mut self.ready, true);
                if new {
                    self.list.clear();
                    self.list.filter("");
                    cx.rewind(FILES);
                }
                match r {
                    Ok(l) => {
                        self.wrong = None;
                        self.list.set(l);
                    }
                    Err(e) => {
                        self.wrong = Some(e);
                        self.list.set(vec![]);
                    }
                }
                let pick = std::mem::take(&mut self.pick);
                if !pick.is_empty() {
                    self.list.pick_all(&pick);
                    if let Some(i) = self.list.focus_at() {
                        self.see(i, cx);
                    }
                }
            }
            Msg::Changed(turn) => {
                // A copy into this folder changes it a thousand times; one look for all of them is enough.
                if turn == self.turn && !std::mem::replace(&mut self.again, true) {
                    cx.after(200, Msg::Again(turn));
                }
                cx.still();
            }
            Msg::Again(turn) => {
                self.again = false;
                if turn == self.turn {
                    self.reload();
                }
                cx.still();
            }
            Msg::Places(p) => {
                self.places = p;
                self.side = self.side.map(|i| i.min(self.places.len()));
            }
            Msg::Icons(l) => {
                self.icons.take(l);
                cx.only_rows(FILES);
            }
            Msg::Planned(what, cut, p) => {
                let stopped = self.busy.take().is_some_and(|b| b.stop.load(Relaxed));
                match p {
                    _ if stopped => {}
                    Err(e) => self.sheet = Some(Sheet::Problems(vec![(self.here().into(), e)])),
                    Ok(mut plan) => {
                        // Both stay: the answer nobody can regret.
                        plan.answer_all(Answer::KeepBoth);
                        let rows: Vec<Taken> = plan
                            .clashes()
                            .into_iter()
                            .map(|t| {
                                let c = t.clash.as_ref().unwrap();
                                Taken {
                                    name: names::shown(t.from.as_path()),
                                    mine: (t.facts.size, view::moment(t.facts.modified)),
                                    theirs: (c.theirs.size, view::moment(c.theirs.modified)),
                                    replace: c.replace,
                                    answer: c.answer,
                                }
                            })
                            .collect();
                        if rows.is_empty() {
                            self.start(plan, what, cut, cx);
                        } else {
                            self.sheet = Some(Sheet::Taken { plan, what, cut, rows });
                        }
                    }
                }
                if self.closing && self.busy.is_none() {
                    cx.close();
                }
            }
            Msg::Progress(p) => {
                if let Some(b) = &mut self.busy {
                    b.at = p;
                }
            }
            Msg::Done(what, turn, r) => self.done(what, turn, r, cx),
        }
    }
    fn active(&mut self, on: bool, _: &mut Cx<Self>) {
        if on && self.ready {
            // A stick may have been plugged in, or a file changed on one that is not watched.
            self.look_for_places();
            if self.watch.is_none() {
                self.reload();
            }
            if !clipboard::has_files() {
                self.cut.clear();
            }
        }
    }
    fn closing(&mut self, _: &mut Cx<Self>) -> bool {
        // What has begun is finished first. Closing again stops it, and then the window goes.
        if let Some(b) = &self.busy {
            if std::mem::replace(&mut self.closing, true) {
                b.stop.store(true, Relaxed);
            }
            return false;
        }
        true
    }
}
impl Files {
    /// A key does what a click would do.
    fn hit(&mut self, a: Act, cx: &mut Cx<Self>) -> bool {
        self.act(a, Default::default(), cx);
        true
    }
    pub fn is_closing(&self) -> bool {
        self.closing
    }
}
