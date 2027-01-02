//! What the viewer looks like, and what everything in it does.
use crate::frame::{turn, Frame};
use crate::left::Left;
use crate::photo::{Desk, Gif, Job, Shot};
use crate::show::Show;
use crate::{kinds, words};
use skew_compose::{Align, Bitmap, TextStyle};
use skew_core::color::Color;
use skew_core::design::Design;
use skew_core::i18n::tr;
use skew_core::media::{kind, order, Kind as Sort, FILMS, PICTURES};
use skew_core::{rect, Rect};
use skew_platform::clipboard;
use skew_platform::image::{save_png, Pixels};
use skew_platform::slow::note;
use skew_platform::{apps, disk, util};
use skew_play::{pictures, News, Player};
use skew_window::{design, head, run as open_window, size as opens, snapshot, App, Button, Cx, Drag, How, Id, Item, Key, Kind, Link, Mods, Options, Phase, Stage, Ui};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

const SIZE: (f32, f32) = (1080.0, 720.0);
const LEAST: (f32, f32) = (600.0, 420.0);
/// Around a film in its window.
const EDGE: f32 = 10.0;
/// The buttons go when the pointer has rested for so long.
const REST: Duration = Duration::from_millis(2500);
/// Pictures that are kept unpacked, in bytes: the one on screen and its neighbours.
const KEPT: usize = 100 << 20;
/// A picture of a slide show stays so long, in milliseconds.
const SLIDE: u64 = 4000;
const PEEK: (f32, f32) = (176.0, 128.0);
const SPEEDS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
/// How long a word about what happened stays.
const WORD: u64 = 5000;

/// The neighbours in the folder, which the themes show below a picture: how high that part is, how large one of them is
/// and the one that is shown, and how many there are to each side at most.
const STRIP: f32 = 88.0;
const SMALL: (f32, f32, f32) = (54.0, 92.0, 60.0);
const SIDES: usize = 7;

const STAGE: Id = "stage";
const BAR: Id = "bar";
const PEEKED: Id = "peek";
const SAID: Id = "words";
const TOLD: Id = "told";
const ABOUT: Id = "about";
const NAME: Id = "name";

mod g {
    pub const OPEN: char = '\u{E8E5}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const LEFT: char = '\u{E76B}';
    pub const RIGHT: char = '\u{E76C}';
    pub const BACK10: char = '\u{ED3C}';
    pub const ON30: char = '\u{ED3D}';
    pub const MINUS: char = '\u{E71F}';
    pub const PLUS: char = '\u{E8A3}';
    pub const TURN: char = '\u{E7AD}';
    pub const SLIDES: char = '\u{E786}';
    pub const STOP: char = '\u{E71A}';
    pub const BIN: char = '\u{E74D}';
    pub const MORE: char = '\u{E712}';
    pub const FULL: char = '\u{E740}';
    pub const WINDOW: char = '\u{E73F}';
    pub const SOUND: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
    pub const WORDS: char = '\u{E7F0}';
    pub const CHECK: char = '\u{E73E}';
    pub const NONE: char = ' ';
    pub const COPY: char = '\u{E8C8}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const WITH: char = '\u{E7AC}';
    pub const INFO: char = '\u{E946}';
    pub const REPEAT: char = '\u{E8EE}';
    pub const CUT: char = '\u{E8C6}';
    pub const APPS: char = '\u{E71D}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const FILM: char = '\u{E8B2}';
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Open,
    Stage,
    Go(isize),
    /// The one with this number.
    To(usize),
    Zoom(f32),
    Fit,
    Turn,
    Slides,
    Bin,
    Undo,
    More,
    Full,
    Play,
    Jump(f64),
    Seek,
    Volume,
    Mute,
    Speeds,
    Speed(f64),
    Words,
    Word(Option<usize>),
    WordFile,
    Track(usize),
    Repeat,
    Restart,
    Copy,
    Reveal,
    With,
    About,
    Cut,
    Default,
    AddOn,
}
enum Msg {
    /// The files around the one that was opened.
    Folder(PathBuf, usize, Vec<PathBuf>),
    Chosen(Vec<PathBuf>),
    Small(PathBuf, Option<Pixels>),
    Shot(Job, Result<Shot>),
    Frame(u64, Pixels),
    Player(u64, News),
    Subs(u64, Vec<(PathBuf, String)>),
    Cues(u64, usize, Vec<words::Cue>),
    WordFile(PathBuf),
    Peek(u64, Pixels),
    Facts(PathBuf, Vec<String>),
    Binned(PathBuf, usize, std::io::Result<Option<PathBuf>>),
    Back(PathBuf, usize, bool),
    Copied(bool),
    Rest,
    Tick(u64),
    Slide(u64),
    Hush(u64),
    Sweep,
}

/// The picture on screen.
struct Pic {
    path: PathBuf,
    turns: u8,
    size: (u32, u32),
    frame: Frame,
    about: Vec<String>,
    moves: Option<Arc<Gate>>,
}
/// Lets the thread of a moving picture run, wait or end.
#[derive(Default)]
struct Gate {
    state: Mutex<Run>,
    bell: Condvar,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Run {
    #[default]
    On,
    Wait,
    End,
}
impl Gate {
    fn set(&self, r: Run) {
        *self.state.lock().unwrap() = r;
        self.bell.notify_all();
    }
    /// Stay for `ms`, longer while nobody watches. `false`: it is over.
    fn stay(&self, ms: u64) -> bool {
        let s = self.state.lock().unwrap();
        let (s, _) = self.bell.wait_timeout_while(s, Duration::from_millis(ms), |s| *s == Run::On).unwrap();
        *self.bell.wait_while(s, |s| *s == Run::Wait).unwrap() != Run::End
    }
}
impl Drop for Pic {
    fn drop(&mut self) {
        if let Some(g) = &self.moves {
            g.set(Run::End);
        }
    }
}

struct Film {
    id: u64,
    player: Option<Player>,
    ready: bool,
    /// Windows has nothing for its pictures, or cannot play it at all.
    blind: bool,
    playing: bool,
    ended: bool,
    at: f64,
    length: f64,
    /// The line is held here.
    held: Option<f64>,
    speed: f64,
    repeat: bool,
    subs: Vec<(PathBuf, String)>,
    sub: Option<usize>,
    cues: Vec<words::Cue>,
    said: String,
    tracks: (Vec<String>, usize),
}
struct Peek {
    /// The moment under the pointer.
    at: f64,
    /// The moment the small picture was asked for.
    asked: f64,
    small: Option<Rc<Bitmap>>,
}
/// The one small picture that is wanted: of which film, and when.
#[derive(Default)]
struct Wish {
    one: Mutex<Option<(u64, PathBuf, f64, u32)>>,
    bell: Condvar,
}
impl Wish {
    fn serve(&self, link: Link<Msg>) {
        let mut begun = false;
        loop {
            let w = self.bell.wait_while(self.one.lock().unwrap(), |w| w.is_none()).unwrap().take();
            let Some((id, path, at, high)) = w else { continue };
            if !std::mem::replace(&mut begun, true) {
                link.wait_for_rest();
            }
            let mut there = true;
            let _ = pictures(&path, &[at], high, |_, p| {
                there = link.send(Msg::Peek(id, p));
                false
            });
            if !there {
                return;
            }
        }
    }
}
struct Told {
    id: u64,
    text: String,
    button: Option<(&'static str, Act)>,
}

struct Viewer {
    link: Option<Link<Msg>>,
    desk: Arc<Desk>,
    wish: Arc<Wish>,
    files: Vec<PathBuf>,
    now: usize,
    /// Somebody has named all of them, so the folder does not matter.
    given: bool,
    /// From which side the next picture comes.
    dir: f32,
    room: (f32, f32),
    show: Option<Show>,
    pic: Option<Pic>,
    turns: u8,
    kept: Vec<(Job, Rc<Shot>)>,
    detailed: Option<Job>,
    /// The picture cannot be shown.
    bad: bool,
    film: Option<Film>,
    peek: Option<Peek>,
    volume: f64,
    mute: bool,
    count: u64,
    /// The buttons can be seen.
    awake: bool,
    resting: bool,
    moved: Instant,
    ticking: bool,
    /// The moving picture whose frames count.
    moving: u64,
    slides: Option<u64>,
    told: Option<Told>,
    about: bool,
    facts: Vec<String>,
    full: bool,
    /// Where the pan began.
    pan: Option<(f32, f32)>,
    minimized: bool,
    /// What was deleted last: where it was, its place in the list, and where it is in the bin.
    binned: Option<(PathBuf, usize, PathBuf)>,
    /// How many are still on their way there, and whether the last one is wanted back as soon as it has arrived.
    binning: usize,
    back: bool,
    /// Small pictures of the neighbours. `None` for one that was asked for and has not come.
    small: HashMap<PathBuf, Option<Rc<Bitmap>>>,
    /// For a picture of the window without a window.
    still: Option<Rc<Bitmap>>,
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
/// `1:02:03`, or `2:03`.
fn clock(t: f64) -> String {
    let s = t.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
fn speed(v: f64) -> String {
    let t = format!("{v}×");
    if skew_core::i18n::decimal_comma() {
        t.replace('.', ",")
    } else {
        t
    }
}
fn bytes(n: u64) -> String {
    let (v, unit) = match n as f64 {
        n if n >= 1e9 => (n / 1073741824.0, tr("GB")),
        n if n >= 1e6 => (n / 1048576.0, tr("MB")),
        n => ((n / 1024.0).ceil(), tr("KB")),
    };
    let t = if unit == tr("KB") { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {unit}", if skew_core::i18n::decimal_comma() { t.replace('.', ",") } else { t })
}
/// Skew itself, which has all the other parts in it. There is none when only the viewer runs, in tests.
fn skew() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("skew")))
}
fn can_cut(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["mp4", "m4v", "mov", "mkv", "webm"].iter().any(|x| e.eq_ignore_ascii_case(x))) && skew().is_some()
}
/// What to look for in the store of Windows.
fn add_on(p: &Path) -> Option<&'static str> {
    Some(match p.extension()?.to_str()?.to_lowercase().as_str() {
        "heic" | "heif" | "hif" => "HEIF Image Extension",
        "avif" | "webm" => "AV1 Video Extension",
        "jxl" => "JPEG XL Image Extension",
        "webp" => "Webp Image Extension",
        "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "raf" | "pef" | "srw" => "Raw Image Extension",
        "mp4" | "m4v" | "mov" | "mkv" => "HEVC Video Extensions",
        "mpg" | "mpeg" | "m2v" => "MPEG-2 Video Extension",
        _ => return None,
    })
}
/// Keep the screen on, or let Windows do as it likes.
fn stay_on(on: bool) {
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

impl Viewer {
    fn new(link: Option<Link<Msg>>) -> Viewer {
        Viewer {
            link,
            desk: Default::default(),
            wish: Default::default(),
            files: vec![],
            now: 0,
            given: false,
            dir: 0.0,
            room: (0.0, 0.0),
            show: None,
            pic: None,
            turns: 0,
            kept: vec![],
            detailed: None,
            bad: false,
            film: None,
            peek: None,
            volume: 1.0,
            mute: false,
            count: 0,
            awake: true,
            resting: false,
            moved: Instant::now(),
            ticking: false,
            moving: 0,
            slides: None,
            told: None,
            about: false,
            facts: vec![],
            full: false,
            pan: None,
            minimized: false,
            binned: None,
            binning: 0,
            back: false,
            small: HashMap::new(),
            still: None,
        }
    }
    fn next_id(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
    fn file(&self) -> Option<&PathBuf> {
        self.files.get(self.now)
    }
    fn sort(&self) -> Option<Sort> {
        kind(&name(self.file()?))
    }
    fn watching(&self) -> bool {
        self.sort() == Some(Sort::Film)
    }

    // Which file.

    fn open(&mut self, files: Vec<PathBuf>) {
        let mut v: Vec<PathBuf> = files.into_iter().map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
        if v.len() > 1 {
            v.retain(|p| kind(&name(p)).is_some());
        }
        let Some(first) = v.first().cloned() else { return };
        self.leave();
        (self.given, self.dir, self.slides) = (v.len() > 1, 0.0, None);
        (self.files, self.now) = (v, 0);
        // Whoever names a file of an unknown kind wants to see it all the same, and most likely it is a picture.
        self.enter();
        if self.given {
            return;
        }
        if let Some(l) = &self.link {
            l.work(move |l| {
                let Some(dir) = first.parent() else { return };
                let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| kind(&name(p)).is_some()).collect();
                v.sort_by(|a, b| order(&name(a), &name(b)));
                let own = name(&disk::whole_name(&first));
                if let Some(i) = v.iter().position(|p| name(p).eq_ignore_ascii_case(&own)) {
                    l.send(Msg::Folder(first, i, v));
                }
            });
        }
    }
    fn go(&mut self, by: isize) {
        let n = self.files.len();
        if n < 2 {
            return;
        }
        self.leave();
        self.now = (self.now as isize + by).rem_euclid(n as isize) as usize;
        self.dir = by.signum() as f32;
        self.enter();
    }
    /// What has to be put away before something else is shown.
    fn leave(&mut self) {
        self.remember();
        if self.film.take().is_some() {
            stay_on(self.slides.is_some());
        }
        (self.peek, self.turns, self.bad, self.detailed, self.pan) = (None, 0, false, None, None);
        self.facts.clear();
    }
    fn enter(&mut self) {
        let Some(path) = self.file().cloned() else {
            self.pic = None;
            if let Some(s) = &mut self.show {
                s.clear();
            }
            return;
        };
        if self.watching() {
            self.pic = None;
            if let Some(s) = &mut self.show {
                s.clear();
            }
            self.desk.set(vec![]);
            self.start_film(&path);
        } else {
            self.wonder();
        }
        self.nearby();
        self.learn();
    }
    /// The neighbours are shown below the picture.
    fn strip(&self) -> bool {
        !design().classic() && !self.full && !self.watching() && self.files.len() > 1
    }
    /// The numbers of those that are shown, as far as they have room.
    fn near(&self, wide: f32) -> std::ops::Range<usize> {
        let n = ((wide - SMALL.1 - 24.0) / 2.0 / (SMALL.0 + 6.0)).clamp(0.0, SIDES as f32) as usize;
        self.now.saturating_sub(n)..(self.now + n + 1).min(self.files.len())
    }
    /// Get small pictures of the neighbours that have none yet, the nearest first.
    fn nearby(&mut self) {
        let Some(l) = self.link.clone().filter(|_| self.strip()) else { return };
        let mut all: Vec<usize> = self.near(f32::MAX).collect();
        all.sort_by_key(|i| i.abs_diff(self.now));
        let close: Vec<PathBuf> = all.iter().map(|i| self.files[*i].clone()).collect();
        // Whoever walks through a large folder leaves most of it behind.
        if self.small.len() > 80 {
            self.small.retain(|p, _| close.contains(p));
        }
        let new: Vec<PathBuf> = close.into_iter().filter(|p| !self.small.contains_key(p)).collect();
        if new.is_empty() {
            return;
        }
        self.small.extend(new.iter().map(|p| (p.clone(), None)));
        util::thread("neighbours", move || {
            for p in new {
                let b = apps::preview(&p.to_string_lossy(), 160);
                if !l.send(Msg::Small(p, b)) {
                    return;
                }
            }
        });
    }
    /// Size and date, but only for whoever wants to know.
    fn learn(&mut self) {
        let (true, Some(path), Some(l)) = (self.about && self.facts.is_empty(), self.file().cloned(), &self.link) else { return };
        l.work(move |l| {
            let Ok(m) = std::fs::metadata(&path) else { return };
            let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| disk::when(d.as_secs() as i64));
            l.send(Msg::Facts(path, [Some(bytes(m.len())), when].into_iter().flatten().collect()));
        });
    }

    // Pictures.

    fn whole(&self, path: &Path, turns: u8) -> Job {
        Job { path: path.into(), turns, room: (self.room.0.max(1.0) as u32, self.room.1.max(1.0) as u32), part: None }
    }
    fn have(&self, j: &Job) -> Option<Rc<Shot>> {
        // One with all of its points is right for every window.
        self.kept.iter().find(|k| k.0 == *j || k.0.path == j.path && k.0.turns == j.turns && k.1.px.w == k.1.size.0 && k.1.size.0 <= j.room.0 && k.1.size.1 <= j.room.1).map(|k| k.1.clone())
    }
    /// Show what is there, and ask for what is missing.
    fn wonder(&mut self) {
        if self.room.0 < 1.0 || self.watching() {
            return;
        }
        let Some(path) = self.file().cloned() else { return };
        let mut jobs = vec![];
        let job = self.whole(&path, self.turns);
        let mine = self.pic.as_ref().is_some_and(|p| p.path == path && p.turns == self.turns);
        if !self.bad {
            match self.have(&job) {
                Some(s) if !mine => self.present(&path, &s),
                Some(s) => self.renew(&s),
                // A moving one has all of its points already.
                None if mine && self.pic.as_ref().is_some_and(|p| p.moves.is_some()) => {}
                None => jobs.push(job),
            }
        }
        if let Some(j) = self.detail() {
            if self.detailed.as_ref() != Some(&j) {
                jobs.push(j);
            }
        } else if let Some(s) = &mut self.show {
            s.no_detail();
            self.detailed = None;
        }
        let n = self.files.len() as isize;
        if n > 1 {
            let ahead = if self.dir < 0.0 { -1 } else { 1 };
            for by in [ahead, -ahead] {
                let p = &self.files[(self.now as isize + by).rem_euclid(n) as usize];
                let j = self.whole(p, 0);
                if *p != path && kind(&name(p)) == Some(Sort::Picture) && self.have(&j).is_none() {
                    jobs.push(j);
                }
            }
        }
        self.desk.set(jobs);
    }
    /// The visible part with all its points, if the whole on screen has too few.
    fn detail(&self) -> Option<Job> {
        let (p, s) = (self.pic.as_ref()?, self.show.as_ref()?);
        let f = &p.frame;
        if p.moves.is_some() || f.whole || s.fine() > 0.999 || f.k <= s.fine() * 1.02 {
            return None;
        }
        let part = f.seen();
        let k = f.k.min(1.0);
        Some(Job { path: p.path.clone(), turns: p.turns, room: (((part[2] as f32 * k).round() as u32).max(1), ((part[3] as f32 * k).round() as u32).max(1)), part: Some(part) })
    }
    fn present(&mut self, path: &Path, s: &Rc<Shot>) {
        let turned = self.pic.as_ref().is_some_and(|p| p.path == path);
        let frame = Frame::new(s.size, self.room);
        self.pic = Some(Pic { path: path.into(), turns: self.turns, size: s.size, frame, about: s.about.clone(), moves: None });
        self.detailed = None;
        if let Some(show) = &mut self.show {
            let _ = show.put(s, frame.place(), frame.k, if turned { 0.0 } else { self.dir });
        }
        if let (true, Some(l)) = (s.moves, self.link.clone()) {
            let gate: Arc<Gate> = Default::default();
            if self.minimized {
                gate.set(Run::Wait);
            }
            if let Some(p) = &mut self.pic {
                p.moves = Some(gate.clone());
            }
            let id = self.next_id();
            let (path, turns) = (path.to_path_buf(), self.turns);
            self.moving = id;
            util::thread("moving picture", move || {
                let how = (0..turns).fold(1, |h, _| turn(h));
                let Ok(mut gif) = Gif::open(&path) else { return };
                while let Ok((p, ms)) = gif.next() {
                    if !gate.stay(0) || !l.send(Msg::Frame(id, p.turned(how))) || !gate.stay(ms) {
                        return;
                    }
                }
            });
        }
    }
    /// The same picture for a window of another size.
    fn renew(&mut self, s: &Shot) {
        let (Some(p), Some(show)) = (&self.pic, &mut self.show) else { return };
        if (show.fine() * s.size.0 as f32 - s.px.w as f32).abs() > 0.5 && p.moves.is_none() {
            let _ = show.again(s, p.frame.place(), p.frame.k);
            self.detailed = None;
        }
    }
    fn keep(&mut self, j: Job, s: Rc<Shot>) {
        self.kept.retain(|k| k.0.path != j.path || k.0.turns != j.turns);
        self.kept.push((j, s));
        let near: Vec<PathBuf> = [-1, 0, 1].iter().filter_map(|by| self.files.get((self.now as isize + by).rem_euclid(self.files.len().max(1) as isize) as usize).cloned()).collect();
        let size = |v: &[(Job, Rc<Shot>)]| v.iter().map(|k| k.1.px.bgra.len()).sum::<usize>();
        let now = self.file().cloned();
        // First what is far away, then the neighbours, and never the one on screen.
        for far in [true, false] {
            while size(&self.kept) > KEPT || far && self.kept.len() > 3 {
                let Some(i) = self.kept.iter().position(|k| Some(&k.0.path) != now.as_ref() && (!far || !near.contains(&k.0.path))) else { break };
                self.kept.remove(i);
            }
        }
    }
    fn place(&mut self, soft: bool) {
        if let (Some(p), Some(s)) = (&self.pic, &self.show) {
            let _ = s.place(p.frame.place(), p.frame.k, s.motion.retreat().filter(|_| soft));
        }
    }
    /// To this scale, around a point of the window or its middle.
    fn zoom(&mut self, k: f32, at: Option<(f32, f32)>, cx: &mut Cx<Self>) {
        let (a, scale) = (self.area(cx.size), self.scale());
        if let Some(p) = &mut self.pic {
            let at = at.map_or((p.frame.room.0 / 2.0, p.frame.room.1 / 2.0), |at| ((at.0 - a.x) * scale, (at.1 - a.y) * scale));
            p.frame.zoom(k, at);
            self.place(true);
            self.wonder();
        }
        cx.only_rows(BAR);
    }
    fn scale(&self) -> f32 {
        self.show.as_ref().map_or(1.0, |s| s.scale)
    }

    // Films.

    fn start_film(&mut self, path: &Path) {
        let id = self.next_id();
        let player = self.link.clone().map(|l| {
            let window = l.clone();
            Player::film(
                move || window.wait_for_rest(),
                move |n| {
                    l.send(Msg::Player(id, n));
                },
            )
        });
        let blind = player.is_none();
        let mut f = Film {
            id,
            player,
            ready: false,
            blind,
            playing: false,
            ended: false,
            at: 0.0,
            length: 0.0,
            held: None,
            speed: 1.0,
            repeat: false,
            subs: vec![],
            sub: None,
            cues: vec![],
            said: String::new(),
            tracks: Default::default(),
        };
        if let Some(p) = &mut f.player {
            p.volume(if self.mute { 0.0 } else { self.volume });
            p.open(path);
        }
        self.film = Some(f);
        if let Some(l) = &self.link {
            let path = path.to_path_buf();
            l.work(move |l| {
                let names: Vec<String> = path.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                l.send(Msg::Subs(id, words::beside(&path, &names)));
            });
        }
    }
    fn play(&mut self, on: bool) {
        let Some(f) = &mut self.film else { return };
        if let Some(p) = &mut f.player {
            if on {
                if std::mem::take(&mut f.ended) {
                    p.seek(0.0);
                    f.at = 0.0;
                }
                p.play();
            } else {
                p.pause();
            }
        }
    }
    fn seek(&mut self, t: f64) {
        let Some(f) = &mut self.film else { return };
        // Not quite to the end, where there is no picture any more.
        let t = t.clamp(0.0, (f.length - 0.05).max(0.0));
        (f.at, f.ended) = (t, false);
        if let Some(p) = &mut f.player {
            p.seek(t);
        }
        self.say_now();
    }
    fn set_volume(&mut self, v: f64) {
        (self.volume, self.mute) = (v.clamp(0.0, 1.0), false);
        self.tell_volume();
    }
    fn tell_volume(&self) {
        if let Some(p) = self.film.as_ref().and_then(|f| f.player.as_ref()) {
            p.volume(if self.mute { 0.0 } else { self.volume });
        }
    }
    /// What is said at this moment. `true` when that is something else than before.
    fn say_now(&mut self) -> bool {
        let Some(f) = &mut self.film else { return false };
        let said = if f.sub.is_some() && f.ready { words::at(&f.cues, f.at) } else { String::new() };
        let new = said != f.said;
        f.said = said;
        new
    }
    /// Look at the clock as long as there is somebody to see it.
    fn tick(&mut self, cx: &mut Cx<Self>) {
        let Some(f) = self.film.as_ref().filter(|f| f.playing && !self.minimized && !self.ticking && (self.awake || f.sub.is_some())) else { return };
        self.ticking = true;
        // Short films have a line that is seen to move.
        cx.after(if f.sub.is_some() || f.length < 120.0 { 100 } else { 250 }, Msg::Tick(f.id));
    }
    fn subtitles(&mut self, i: Option<usize>) {
        let Some(f) = &mut self.film else { return };
        f.sub = i.filter(|i| *i < f.subs.len());
        f.cues.clear();
        if let (Some(i), Some(l)) = (f.sub, &self.link) {
            let (id, path) = (f.id, f.subs[i].0.clone());
            l.work(move |l| {
                // Nobody writes ten million letters of subtitles.
                let small = std::fs::metadata(&path).is_ok_and(|m| m.len() < 10 << 20);
                let text = if small { std::fs::read(&path).map(|b| words::decode(&b)).unwrap_or_default() } else { String::new() };
                l.send(Msg::Cues(id, i, words::read(&text)));
            });
        }
        self.say_now();
    }
    fn remember(&self) {
        let (Some(f), Some(path)) = (&self.film, self.file()) else { return };
        if f.ready && f.length > 0.0 && self.link.is_some() {
            let dir = util::data_dir();
            let key = path.to_string_lossy();
            let mut l = Left::load(&dir);
            let was = l.of(&key);
            l.set(&key, if f.ended { f.length } else { f.player.as_ref().filter(|p| !p.busy()).map_or(f.at, |p| p.position()) }, f.length);
            if l.of(&key) != was {
                l.save(&dir);
            }
        }
    }
    fn screen(&mut self) {
        let radius = if self.full { 0.0 } else { 12.0 };
        if let (Some(f), Some(s)) = (&mut self.film, &self.show) {
            if let (true, Some(p)) = (f.ready, &mut f.player) {
                let _ = p.show(s.compositor(), s.visual(), s.room, radius * s.scale);
            }
        }
    }

    // Around it.

    /// Show the buttons, for as long as the pointer moves and a little longer.
    fn wake(&mut self, cx: &mut Cx<Self>) {
        self.moved = Instant::now();
        if !std::mem::replace(&mut self.resting, true) {
            cx.after(REST.as_millis() as u64, Msg::Rest);
        }
        if !std::mem::replace(&mut self.awake, true) {
            cx.redraw();
            self.tick(cx);
        }
    }
    fn tell(&mut self, text: String, button: Option<(&'static str, Act)>, cx: &mut Cx<Self>) {
        cx.say(&text);
        let id = self.next_id();
        self.told = Some(Told { id, text, button });
        cx.after(WORD, Msg::Hush(id));
    }
    fn set_slides(&mut self, on: bool, cx: &mut Cx<Self>) {
        self.slides = None;
        if on {
            let id = self.next_id();
            self.slides = Some(id);
            cx.after(SLIDE, Msg::Slide(id));
        }
        stay_on(on);
    }
    fn bin(&mut self, cx: &mut Cx<Self>) {
        let (Some(path), Some(l)) = (self.file().cloned(), self.link.clone()) else { return };
        let at = self.now;
        // The player lets go of the file first.
        self.leave();
        self.files.remove(at);
        self.now = if at < self.files.len() { at } else { 0 };
        self.dir = 1.0;
        self.kept.retain(|k| k.0.path != path);
        self.enter();
        self.set_slides(false, cx);
        (self.binning, self.back) = (self.binning + 1, false);
        l.work(move |l| {
            let mut r = Err(ErrorKind::Other.into());
            for _ in 0..40 {
                r = note(|| "the Recycle Bin".into(), || disk::recycle(std::slice::from_ref(&path))).pop().unwrap_or_else(|| Err(ErrorKind::Other.into()));
                // ERROR_SHARING_VIOLATION: a film is let go of a moment later, on a slow computer much later.
                if !r.as_ref().is_err_and(|e: &std::io::Error| e.raw_os_error() == Some(32)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            l.send(Msg::Binned(path, at, r));
        });
    }
    /// Bring the last one back from the Recycle Bin.
    fn fetch(&mut self, cx: &mut Cx<Self>) {
        if let Some((path, at, bin)) = self.binned.take() {
            cx.link().work(move |l| {
                let ok = disk::restore(&bin, &path).is_ok();
                l.send(Msg::Back(path, at, ok));
            });
        }
    }
    /// Put a file back into the list, and show it.
    fn insert(&mut self, path: PathBuf, at: usize) {
        self.leave();
        self.now = at.min(self.files.len());
        self.files.insert(self.now, path);
        self.dir = -1.0;
        self.enter();
    }

    // Where things are, in units of the design.

    fn area(&self, size: (f32, f32)) -> Rect {
        if self.full {
            rect(0.0, 0.0, size.0, size.1)
        } else if self.watching() {
            rect(EDGE, head(), size.0 - 2.0 * EDGE, size.1 - head() - EDGE)
        } else {
            let low = if self.strip() { STRIP } else { 0.0 };
            // In the themes a picture has room around it.
            let gap = if design().classic() || self.files.is_empty() { 0.0 } else { 16.0 };
            rect(gap, head() + gap, size.0 - 2.0 * gap, size.1 - head() - low - gap - gap.min(10.0))
        }
    }
    fn bar(&self, size: (f32, f32)) -> Rect {
        let (w, h) = if self.watching() { ((size.0 - 44.0).min(740.0), 92.0) } else { (456.0, 50.0) };
        rect(((size.0 - w) / 2.0).round(), size.1 - h - if self.full { 26.0 } else { 22.0 }, w, h)
    }
    /// The line of time, from the corner of the bar.
    fn line(bar: Rect) -> Rect {
        rect(74.0, 12.0, bar.w - 148.0, 24.0)
    }
    fn loud(_: Rect) -> Rect {
        rect(56.0, 42.0, 84.0, 38.0)
    }
    /// How far along a line of the bar this point of the window is.
    fn along(&self, size: (f32, f32), of: fn(Rect) -> Rect, x: f32) -> f64 {
        let b = self.bar(size);
        let l = of(b);
        (((x - b.x - l.x) / l.w) as f64).clamp(0.0, 1.0)
    }

    // Drawing.

    fn draw_bar(&self, r: Rect, ui: &mut Ui<Act>) {
        let mut a = r.inset(12.0, 0.0);
        let put = |ui: &mut Ui<Act>, r: Rect, glyph: char, label: &'static str, act: Act| ui.icon_button(r.center(36.0, 36.0), glyph, tr(label), act);
        if let Some(f) = &self.film {
            let c = ui.c;
            let line = Viewer::line(r);
            let at = f.held.unwrap_or(f.at);
            ui.right(&clock(at), rect(r.x + 8.0, line.y, 56.0, line.h), 12.5, 600, c.text);
            ui.text(&clock(f.length), rect(line.right() + 10.0, line.y, 58.0, line.h), 12.5, 400, c.dim);
            slider(ui, line, if f.length > 0.0 { at / f.length } else { 0.0 }, 5.0);
            ui.spot(line.inset(-6.0, 0.0), tr("Timeline"), None, Act::Seek);

            let mut a = rect(a.x, 42.0, a.w, 38.0);
            let row = a;
            let silent = self.mute || self.volume == 0.0;
            put(ui, a.cut_left(38.0), if silent { g::MUTE } else { g::SOUND }, if silent { "Sound on" } else { "Sound off" }, Act::Mute);
            let loud = Viewer::loud(r);
            slider(ui, loud, if self.mute { 0.0 } else { self.volume }, 4.0);
            ui.spot(loud.inset(-5.0, 6.0), tr("Volume"), None, Act::Volume);

            put(ui, a.cut_right(38.0), if self.full { g::WINDOW } else { g::FULL }, if self.full { "Leave full screen" } else { "Full screen" }, Act::Full);
            put(ui, a.cut_right(38.0), g::MORE, "More", Act::More);
            let words = a.cut_right(38.0);
            if f.sub.is_some() {
                ui.p.fill(words.center(34.0, 34.0), 10.0, c.track);
            }
            put(ui, words, g::WORDS, "Subtitles and sound", Act::Words);
            let s = a.cut_right(52.0);
            ui.center(&speed(f.speed), s, 13.0, 600, if f.speed == 1.0 { c.text } else { c.accent });
            ui.spot(s.center(48.0, 34.0), tr("Speed"), Some(9.0), Act::Speeds);

            let n = self.files.len() > 1;
            let mut mid = row.center(if n { 208.0 } else { 132.0 }, 38.0);
            if n {
                put(ui, mid.cut_left(38.0), g::LEFT, "Previous", Act::Go(-1));
            }
            put(ui, mid.cut_left(38.0), g::BACK10, "10 seconds back", Act::Jump(-10.0));
            let play = mid.cut_left(56.0).center(48.0, 38.0);
            ui.p.fill(play, play.h / 2.0, c.accent);
            ui.p.icon(if f.playing { g::PAUSE } else { g::PLAY }, play, 16.0, c.on_accent);
            ui.spot(play, tr(if f.playing { "Pause" } else { "Play" }), Some(play.h / 2.0), Act::Play);
            put(ui, mid.cut_left(38.0), g::ON30, "30 seconds on", Act::Jump(30.0));
            if n {
                put(ui, mid.cut_left(38.0), g::RIGHT, "Next", Act::Go(1));
            }
            return;
        }
        let c = ui.c;
        let gap = |a: &mut Rect, ui: &Ui<Act>| ui.p.fill(a.cut_left(13.0).center(1.0, 20.0), 0.0, c.line);
        put(ui, a.cut_left(38.0), g::LEFT, "Previous", Act::Go(-1));
        put(ui, a.cut_left(38.0), g::RIGHT, "Next", Act::Go(1));
        gap(&mut a, ui);
        put(ui, a.cut_left(38.0), g::MINUS, "Zoom out", Act::Zoom(1.0 / 1.4));
        let pct = self.pic.as_ref().map_or(String::new(), |p| format!("{:.0} %", p.frame.k * 100.0));
        let r = a.cut_left(64.0);
        ui.center(&pct, r, 13.0, 600, c.text);
        ui.spot(r.center(60.0, 34.0), tr("Real size, or all of it"), Some(9.0), Act::Fit);
        put(ui, a.cut_left(38.0), g::PLUS, "Zoom in", Act::Zoom(1.4));
        gap(&mut a, ui);
        put(ui, a.cut_left(38.0), g::TURN, "Turn", Act::Turn);
        put(ui, a.cut_left(38.0), if self.slides.is_some() { g::STOP } else { g::SLIDES }, "Slide show", Act::Slides);
        put(ui, a.cut_left(38.0), g::BIN, "Delete", Act::Bin);
        put(ui, a.cut_left(38.0), g::MORE, "More", Act::More);
        put(ui, a.cut_left(38.0), if self.full { g::WINDOW } else { g::FULL }, if self.full { "Leave full screen" } else { "Full screen" }, Act::Full);
    }
    /// What can be done with a picture, in the title of the window. Returns what is left of it.
    fn tools(&self, ui: &mut Ui<Act>, mut r: Rect) -> Rect {
        r.cut_right(6.0);
        let put = |ui: &mut Ui<Act>, r: &mut Rect, glyph: char, label: &'static str, act: Act| ui.icon_button(r.cut_right(36.0).center(34.0, 34.0), glyph, tr(label), act);
        // The name has to keep some room; what goes is on keys and in the menu.
        let room = r.w > 560.0;
        put(ui, &mut r, g::FULL, "Full screen", Act::Full);
        put(ui, &mut r, g::MORE, "More", Act::More);
        put(ui, &mut r, g::BIN, "Delete", Act::Bin);
        if room {
            put(ui, &mut r, if self.slides.is_some() { g::STOP } else { g::SLIDES }, "Slide show", Act::Slides);
        }
        put(ui, &mut r, g::TURN, "Turn", Act::Turn);
        put(ui, &mut r, g::PLUS, "Zoom in", Act::Zoom(1.4));
        let pct = self.pic.as_ref().map_or(String::new(), |p| format!("{:.0} %", p.frame.k * 100.0));
        let b = r.cut_right(54.0);
        ui.center(&pct, b, 12.5, 600, ui.c.dim);
        ui.spot(b.center(52.0, 30.0), tr("Real size, or all of it"), Some(15.0), Act::Fit);
        put(ui, &mut r, g::MINUS, "Zoom out", Act::Zoom(1.0 / 1.4));
        if room && self.files.len() > 1 {
            put(ui, &mut r, g::RIGHT, "Next", Act::Go(1));
            put(ui, &mut r, g::LEFT, "Previous", Act::Go(-1));
        }
        r.cut_right(8.0);
        r
    }
    fn neighbours(&self, ui: &mut Ui<Act>, a: Rect) {
        let c = ui.c;
        let all = self.near(a.w);
        let wide = (all.len() - 1) as f32 * (SMALL.0 + 6.0) + SMALL.1;
        let mut x = (a.cx() - wide / 2.0).round();
        let round = ui.kit().row.min(18.0);
        for i in all {
            let on = i == self.now;
            let r = rect(x, a.y + 10.0, if on { SMALL.1 } else { SMALL.0 }, SMALL.2);
            x = r.right() + 6.0;
            if on {
                ui.p.fill(r.inset(-3.0, -3.0), round + 3.0, c.accent);
            }
            ui.p.fill(r, round, if on { c.solid } else { ui.soft() });
            match self.small.get(&self.files[i]) {
                Some(Some(b)) => ui.p.image(b, r, round, 1.0),
                _ => ui.p.icon(if kind(&name(&self.files[i])) == Some(Sort::Film) { g::FILM } else { g::PICTURE }, r, 16.0, c.faint),
            }
            ui.spot(r, &name(&self.files[i]), Some(round), Act::To(i));
        }
    }
    fn empty(&self, ui: &mut Ui<Act>, a: Rect) {
        let c = ui.c;
        let mut b = a.center(460.0, 250.0);
        let face = b.cut_top(92.0).center(104.0, 76.0);
        ui.p.fill(face, 24.0, c.track);
        ui.p.icon(g::PICTURE, face, 30.0, c.accent);
        b.cut_top(10.0);
        ui.center(tr("Drop a picture or a video here"), b.cut_top(34.0), 20.0, 600, c.text);
        ui.center(tr("The arrow keys go through its folder"), b.cut_top(26.0), 13.0, 400, c.dim);
        b.cut_top(18.0);
        let w = ui.p.measure(tr("Open"), 13.0, 600) + 64.0;
        ui.button(b.cut_top(38.0).center(w, 38.0), Some(g::OPEN), tr("Open"), Kind::Main, Act::Open);
    }
    fn sorry(&self, ui: &mut Ui<Act>, a: Rect, film: bool) {
        let c = ui.c;
        let mut b = a.center(a.w.min(460.0), 150.0);
        ui.p.icon(if film { g::FILM } else { g::PICTURE }, b.cut_top(50.0), 32.0, c.faint);
        ui.center(tr(if film { "Windows cannot show this video" } else { "Windows cannot show this picture" }), b.cut_top(34.0), 16.0, 600, c.text);
        if self.file().and_then(|f| add_on(f)).is_some() {
            b.cut_top(12.0);
            let w = ui.p.measure(tr("Get the add-on"), 13.0, 600) + 36.0;
            ui.button(b.cut_top(36.0).center(w, 36.0), None, tr("Get the add-on"), Kind::Normal, Act::AddOn);
        }
    }
    fn facts(&self) -> Vec<String> {
        let mut v = vec![self.file().map_or(String::new(), |p| name(p))];
        let size = self.pic.as_ref().map(|p| p.size);
        v.extend(size.map(|s| format!("{} × {}", s.0, s.1)));
        v.extend(self.facts.iter().cloned());
        v.extend(self.pic.iter().flat_map(|p| p.about.iter().cloned()));
        v
    }
}

/// A line with a round end, filled up to `v`.
fn slider(ui: &Ui<Act>, r: Rect, v: f64, high: f32) {
    let (c, v) = (ui.c, v.clamp(0.0, 1.0) as f32);
    let l = r.center(r.w, high);
    ui.p.fill(l, high / 2.0, c.track);
    ui.p.fill(rect(l.x, l.y, (l.w * v).max(high), l.h), high / 2.0, c.accent);
    ui.p.circle(l.x + l.w * v, l.cy(), high + 1.0, c.text);
}

impl App for Viewer {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        let own = tr("Pictures and videos");
        self.file().map_or(own.into(), |f| format!("{} - {own}", name(f)))
    }
    fn draw(&self, ui: &mut Ui<Act>) {
        let c = ui.c;
        let whole = ui.area();
        let size = (whole.w, whole.h);
        let film = self.watching();
        if self.full {
            ui.p.fill(whole, 0.0, Color::BLACK);
        } else {
            if !ui.classic() && !self.files.is_empty() {
                // Pictures lie deeper than the window.
                let deep = match c.design {
                    Design::Graphite => skew_core::color::rgb(0x070707),
                    Design::Clear => Color::BLACK.alpha(0.2),
                    _ => c.well,
                };
                ui.p.fill(rect(0.0, head(), whole.w, whole.h - head()), 0.0, deep);
            }
            let themed = !ui.classic();
            let mut top = ui.top(rect(0.0, 0.0, whole.w, head()));
            if themed && !film && !self.files.is_empty() {
                top = self.tools(ui, top);
            }
            let mut top = top.inset(if themed { ui.pad() } else { 16.0 }, 0.0);
            let big = if themed { ui.kit().title_size.min(20.0) } else { 14.0 };
            match self.file() {
                None => ui.text(tr("Pictures and videos"), top, big, 600, c.text),
                Some(f) => {
                    let name = name(f);
                    let more = if self.files.len() > 1 { format!("{} / {}", self.now + 1, self.files.len()) } else { String::new() };
                    let w = ui.p.measure(&name, big, 600).min(top.w - 90.0);
                    ui.text(&name, top.cut_left(w + 2.0), big, 600, c.text);
                    top.cut_left(12.0);
                    ui.text(&more, top, 12.5, 400, c.dim);
                }
            }
        }
        let a = self.area(size);
        if self.files.is_empty() {
            return self.empty(ui, a);
        }
        if self.strip() {
            self.neighbours(ui, rect(0.0, a.bottom(), a.w, STRIP));
        }
        ui.spot(a, &self.title(), None, Act::Stage);
        let blind = self.film.as_ref().is_some_and(|f| f.blind);
        if self.bad || blind {
            self.sorry(ui, a, film);
        }
        if let Some(b) = &self.still {
            let k = if film { (a.w / b.w as f32).min(a.h / b.h as f32) } else { (a.w / b.w as f32).max(a.h / b.h as f32) };
            let k = if ui.classic() { k } else { (a.w / b.w as f32).min(a.h / b.h as f32) };
            ui.p.clip(a);
            ui.p.image(b, a.center(b.w as f32 * k, b.h as f32 * k), if film { 12.0 } else { 0.0 }, 1.0);
            ui.p.unclip();
        }
        // The message has a button, which a stage would cover.
        if !self.bad && !blind {
            ui.stage(STAGE, a);
        }
        let bar = self.bar(size);
        // A picture has all of this in the title, except when there is none.
        if self.awake && (film || self.full || ui.classic()) {
            ui.float(BAR, bar, Some(if film { 26.0 } else { bar.h / 2.0 }));
            if let (true, Some(f)) = (self.full, self.file()) {
                let w = (ui.p.measure(&name(f), 13.0, 600) + 36.0).min(a.w * 0.6);
                ui.float(NAME, rect(20.0, 20.0, w, 36.0), Some(18.0));
            }
            if let (Some(p), Some(f)) = (&self.peek, &self.film) {
                let l = Viewer::line(bar);
                let x = bar.x + l.x + l.w * (p.at / f.length.max(0.001)) as f32;
                let x = (x - PEEK.0 / 2.0).clamp(8.0, size.0 - PEEK.0 - 8.0);
                ui.float(PEEKED, rect(x.round(), bar.y - PEEK.1 - 8.0, PEEK.0, PEEK.1), Some(16.0));
            }
        }
        if let Some(f) = self.film.as_ref().filter(|f| !f.said.is_empty() && self.peek.is_none()) {
            let s = said_size(a);
            let wide = f.said.lines().map(|l| ui.p.measure(l, s, 600)).fold(0.0, f32::max).min(a.w * 0.86) + 2.0;
            let high = ui.p.height(&f.said, s, 600, wide);
            let bottom = if self.awake { bar.y - 14.0 } else { a.bottom() - a.h * 0.05 };
            ui.float(SAID, rect((a.cx() - wide / 2.0 - 16.0).round(), (bottom - high - 12.0).round(), wide + 32.0, high + 12.0), None);
        }
        if let Some(t) = &self.told {
            let w = ui.p.measure(&t.text, 13.0, 600) + 40.0 + t.button.as_ref().map_or(0.0, |b| ui.p.measure(tr(b.0), 13.0, 600) + 40.0);
            let w = w.min(a.w - 24.0);
            ui.float(TOLD, rect((a.cx() - w / 2.0).round(), a.y + 18.0, w, 44.0), Some(22.0));
        }
        if self.about {
            let v = self.facts();
            let w = v.iter().map(|l| ui.p.measure(l, 13.0, 600)).fold(120.0, f32::max).min(a.w * 0.5) + 36.0;
            ui.float(ABOUT, rect(a.right() - w - 18.0, a.y + 18.0, w, v.len() as f32 * 22.0 + 24.0), Some(18.0));
        }
    }
    fn row(&self, id: Id, _: usize, r: Rect, ui: &mut Ui<Act>) {
        let c = ui.c;
        match id {
            BAR => self.draw_bar(r, ui),
            NAME => ui.center(&self.file().map_or(String::new(), |f| name(f)), r.inset(14.0, 0.0), 13.0, 600, c.text),
            PEEKED => {
                let Some(p) = &self.peek else { return };
                let mut a = r.inset(7.0, 7.0);
                let t = a.cut_bottom(22.0);
                match &p.small {
                    Some(b) => ui.p.image(b, a, 10.0, 1.0),
                    None => ui.p.fill(a, 10.0, c.track),
                }
                ui.center(&clock(p.at), rect(t.x, t.y + 3.0, t.w, t.h), 12.5, 600, c.text);
            }
            SAID => {
                let Some(f) = &self.film else { return };
                // The same over every film, whatever the colours of the window are.
                ui.p.fill(r, 12.0, Color::BLACK.alpha(0.62));
                let size = said_size(rect(0.0, 0.0, 0.0, self.room.1 / self.scale()));
                ui.p.text(&f.said, r.inset(15.0, 6.0), TextStyle { size, weight: 600, align: Align::Center, color: Color::WHITE, wrap: true });
            }
            TOLD => {
                let Some(t) = &self.told else { return };
                let mut a = r.inset(20.0, 0.0);
                if let Some((label, act)) = &t.button {
                    let w = ui.p.measure(tr(label), 13.0, 600) + 28.0;
                    let b = a.cut_right(w).offset(12.0, 0.0).center(w, 32.0);
                    ui.p.fill(b, 16.0, c.track);
                    ui.center(tr(label), b, 13.0, 600, c.accent);
                    ui.spot(b, tr(label), Some(16.0), act.clone());
                }
                ui.text(&t.text, a, 13.0, 600, c.text);
            }
            ABOUT => {
                let mut a = r.inset(18.0, 12.0);
                for (i, l) in self.facts().iter().enumerate() {
                    ui.text(l, a.cut_top(22.0), 13.0, if i == 0 { 600 } else { 400 }, if i == 0 { c.text } else { c.dim });
                }
            }
            _ => {}
        }
    }
    fn staged(&mut self, _: Id, on: Option<&Stage>) {
        let Some(s) = on else {
            self.show = None;
            self.detailed = None;
            if let Some(p) = self.film.as_mut().and_then(|f| f.player.as_mut()) {
                let _ = p.hide();
            }
            return;
        };
        self.room = s.size;
        let made = s.gfx.generation();
        let fresh = self.show.as_ref().is_none_or(|w| w.made != made || w.scale != s.scale);
        if fresh {
            if let Some(w) = &mut self.show {
                w.clear();
            }
            self.show = Some(Show::new(s));
        }
        if let Some(w) = &mut self.show {
            w.room = s.size;
        }
        if self.watching() {
            return self.screen();
        }
        if fresh {
            // Nothing is on it yet, so whatever was shown comes again.
            (self.pic, self.dir) = (None, 0.0);
        } else if let Some(p) = &mut self.pic {
            p.frame.resize(s.size);
            self.place(false);
        }
        self.wonder();
    }

    fn act(&mut self, a: Act, how: How, cx: &mut Cx<Self>) {
        match a {
            Act::Open => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    l.send(Msg::Chosen(ask(owner, false)));
                });
            }
            Act::Stage if how.button == Button::Right => self.menu(how.at, cx),
            Act::Stage if how.button == Button::Back => self.go(-1),
            Act::Stage if how.button == Button::Forward => self.go(1),
            Act::Stage if how.button == Button::Middle => {}
            Act::Stage if self.film.is_some() => {
                // The first click of two has stopped it already.
                let on = self.film.as_ref().is_some_and(|f| f.playing);
                self.play(!on);
                if how.double {
                    self.set_full(!self.full, cx);
                }
            }
            Act::Stage if how.double => self.fit(Some(how.at), cx),
            Act::Stage => {}
            Act::Go(by) => {
                self.set_slides(false, cx);
                self.go(by);
            }
            Act::To(i) => {
                if i < self.files.len() && i != self.now {
                    self.set_slides(false, cx);
                    self.leave();
                    self.dir = if i > self.now { 1.0 } else { -1.0 };
                    self.now = i;
                    self.enter();
                }
            }
            Act::Zoom(by) => {
                if let Some(k) = self.pic.as_ref().map(|p| p.frame.k) {
                    self.zoom(k * by, None, cx)
                }
            }
            Act::Fit => self.fit(None, cx),
            Act::Turn => {
                if self.pic.is_some() {
                    self.turns = (self.turns + 1) % 4;
                    self.dir = 0.0;
                    self.wonder();
                }
            }
            Act::Slides => {
                let on = self.slides.is_none() && self.files.len() > 1;
                self.set_slides(on, cx);
                if on {
                    self.set_full(true, cx);
                }
            }
            Act::Bin => self.bin(cx),
            Act::Undo => {
                self.told = None;
                if self.binning > 0 {
                    // Windows can take its time for the first one.
                    self.back = true;
                } else {
                    self.fetch(cx);
                }
            }
            Act::More if !design().classic() && !self.full && !self.watching() => self.menu(how.at, cx),
            Act::More => {
                let b = self.bar(cx.size);
                self.menu((b.right() - 60.0, b.y - 8.0), cx)
            }
            Act::Full => self.set_full(!self.full, cx),
            Act::Play => {
                let on = self.film.as_ref().is_some_and(|f| f.playing);
                self.play(!on);
                self.wake(cx);
            }
            Act::Jump(by) => {
                if let Some(at) = self.film.as_ref().map(|f| f.at) {
                    self.seek(at + by);
                }
                self.wake(cx);
            }
            Act::Seek => {
                if let Some(all) = self.film.as_ref().map(|f| f.length) {
                    self.seek(self.along(cx.size, Viewer::line, how.at.0) * all);
                }
            }
            Act::Volume => self.set_volume(self.along(cx.size, Viewer::loud, how.at.0)),
            Act::Mute => {
                if self.volume == 0.0 {
                    self.set_volume(0.5);
                } else {
                    self.mute = !self.mute;
                    self.tell_volume();
                }
                self.wake(cx);
            }
            Act::Speeds => {
                let now = self.film.as_ref().map_or(1.0, |f| f.speed);
                let v = SPEEDS.iter().map(|s| Item::new(if *s == now { g::CHECK } else { g::NONE }, &speed(*s), Act::Speed(*s))).collect();
                let b = self.bar(cx.size);
                cx.menu((b.right() - 178.0, b.y - 8.0), v);
                cx.still()
            }
            Act::Speed(v) => {
                if let Some(f) = &mut self.film {
                    f.speed = v;
                    if let Some(p) = &f.player {
                        p.speed(v);
                    }
                }
            }
            Act::Words => {
                let Some(f) = &self.film else { return };
                let line = |on: bool, label: &str, act| Item::new(if on { g::CHECK } else { g::NONE }, label, act);
                let mut v = vec![Item::Off(tr("Subtitles").into()), line(f.sub.is_none(), tr("Off"), Act::Word(None))];
                for (i, (path, more)) in f.subs.iter().enumerate() {
                    let label = if more.is_empty() { name(path) } else { more.clone() };
                    v.push(line(f.sub == Some(i), &label, Act::Word(Some(i))));
                }
                v.push(Item::new(g::OPEN, tr("Open subtitles"), Act::WordFile));
                if f.tracks.0.len() > 1 {
                    v.extend([Item::Line, Item::Off(tr("Sound").into())]);
                    for (i, t) in f.tracks.0.iter().enumerate() {
                        let label = if t.is_empty() { (i + 1).to_string() } else { format!("{}  {t}", i + 1) };
                        v.push(line(f.tracks.1 == i, &label, Act::Track(i)));
                    }
                }
                let b = self.bar(cx.size);
                cx.menu((b.right() - 126.0, b.y - 8.0), v);
                cx.still()
            }
            Act::Word(i) => {
                self.subtitles(i);
                self.tick(cx);
            }
            Act::WordFile => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    if let Some(f) = ask(owner, true).pop() {
                        l.send(Msg::WordFile(f));
                    }
                });
            }
            Act::Track(i) => {
                if let Some(f) = &mut self.film {
                    f.tracks.1 = i;
                    if let Some(p) = &f.player {
                        p.track(i);
                    }
                }
            }
            Act::Repeat => {
                if let Some(f) = &mut self.film {
                    f.repeat = !f.repeat;
                    if let Some(p) = &f.player {
                        p.repeat(f.repeat);
                    }
                }
            }
            Act::Restart => {
                self.told = None;
                self.seek(0.0);
            }
            Act::Copy => self.copy(cx),
            Act::Reveal => {
                if let Some(p) = self.file().map(|p| p.to_string_lossy().into_owned()) {
                    cx.link().work(move |_| util::reveal(&p));
                }
            }
            Act::With => {
                if let Some(p) = self.file().cloned() {
                    self.play(false);
                    disk::shell_thread("open", move || disk::open_with(&p));
                }
            }
            Act::About => {
                self.about = !self.about;
                self.learn();
            }
            Act::Cut => {
                if let (Some(p), Some(me)) = (self.file(), skew()) {
                    let _ = std::process::Command::new(me).arg("--video").arg(p).spawn();
                    self.play(false);
                }
            }
            Act::Default => {
                cx.link().work(|_| {
                    if let Some(me) = skew() {
                        kinds::offer(&me);
                        kinds::choose();
                    }
                });
            }
            Act::AddOn => {
                if let Some(q) = self.file().and_then(|f| add_on(f)) {
                    util::open(&format!("ms-windows-store://search/?query={}", q.replace(' ', "%20")));
                }
            }
        }
    }
    fn drag(&mut self, d: Drag<Act>, cx: &mut Cx<Self>) {
        match (&d.act, d.phase) {
            (Some(Act::Seek), phase) => {
                self.wake(cx);
                let t = self.along(cx.size, Viewer::line, d.at.0) * self.film.as_ref().map_or(0.0, |f| f.length);
                self.seek(t);
                self.peek = None;
                if let Some(f) = &mut self.film {
                    f.held = (!matches!(phase, Phase::End(_))).then_some(t);
                }
                if phase != Phase::Begin {
                    cx.only_rows(BAR);
                }
            }
            (Some(Act::Volume), _) => {
                self.wake(cx);
                self.set_volume(self.along(cx.size, Viewer::loud, d.at.0));
                cx.only_rows(BAR);
            }
            (Some(Act::Stage), phase) if self.pic.is_some() => {
                let from = self.pan.unwrap_or(d.from);
                self.pan = (!matches!(phase, Phase::End(_))).then_some(d.at);
                let k = self.scale();
                if let Some(p) = self.pic.as_mut().filter(|p| p.frame.loose()) {
                    p.frame.pan((d.at.0 - from.0) * k, (d.at.1 - from.1) * k);
                    self.place(false);
                }
                if matches!(phase, Phase::End(_)) {
                    self.wonder();
                }
                cx.still();
            }
            _ => cx.still(),
        }
    }
    fn wheel(&mut self, by: f32, at: (f32, f32), mods: Mods, cx: &mut Cx<Self>) -> bool {
        if self.film.is_some() {
            self.set_volume(self.volume + by as f64 * 0.05);
            self.wake(cx);
            return true;
        }
        let Some(k) = self.pic.as_ref().map(|p| p.frame.k) else { return false };
        let step: f32 = if mods.shift { 1.08 } else { 1.25 };
        self.zoom(k * step.powf(by), Some(at), cx);
        true
    }
    fn moved(&mut self, at: Option<(f32, f32)>, cx: &mut Cx<Self>) {
        if self.files.is_empty() {
            return;
        }
        if at.is_some() {
            self.wake(cx);
        }
        let Some(f) = self.film.as_ref().filter(|f| f.length > 0.0 && f.held.is_none()) else { return };
        let b = self.bar(cx.size);
        let l = Viewer::line(b).offset(b.x, b.y);
        let on = at.filter(|p| l.inset(0.0, -4.0).contains(p.0, p.1));
        let Some(p) = on else {
            if self.peek.take().is_some() {
                cx.redraw();
            }
            return;
        };
        let (id, all) = (f.id, f.length);
        let t = self.along(cx.size, Viewer::line, p.0) * all;
        let was = self.peek.take();
        let asked = was.as_ref().map_or(f64::MIN, |p| p.asked);
        let near = (t - asked).abs() < all / 160.0;
        if !near {
            if let Some(path) = self.file() {
                *self.wish.one.lock().unwrap() = Some((id, path.clone(), t, (92.0 * self.scale()) as u32));
                self.wish.bell.notify_all();
            }
        }
        self.peek = Some(Peek { at: t, asked: if near { asked } else { t }, small: was.and_then(|p| p.small) });
        cx.redraw();
    }
    fn key(&mut self, k: Key, cx: &mut Cx<Self>) -> bool {
        let film = self.film.is_some();
        let act = match (k.code, k.mods.ctrl) {
            _ if k.mods.alt && k.code != 0x0D => return false,
            (0x4F, true) => Act::Open,
            _ if self.files.is_empty() => return false,
            // Escape
            (0x1B, _) if self.full => {
                self.set_slides(false, cx);
                self.set_full(false, cx);
                return true;
            }
            (0x1B, _) if !film => {
                cx.close();
                return true;
            }
            (0x7A, _) | (0x46, false) | (0x0D, _) => Act::Full,
            (0x21, _) => Act::Go(-1),
            (0x22, _) => Act::Go(1),
            (0x25, ctrl) if !film || ctrl => Act::Go(-1),
            (0x27, ctrl) if !film || ctrl => Act::Go(1),
            (0x25, _) => Act::Jump(-5.0),
            (0x27, _) => Act::Jump(5.0),
            (0x26, _) | (0x28, _) if film => {
                self.set_volume(self.volume + if k.code == 0x26 { 0.05 } else { -0.05 });
                self.wake(cx);
                return true;
            }
            (0x20, _) => {
                if film {
                    Act::Play
                } else {
                    Act::Go(1)
                }
            }
            (0x24, _) if film => Act::Jump(f64::MIN),
            (0x23, _) if film => Act::Jump(f64::MAX),
            (0x24, _) => Act::Go(-(self.now as isize)),
            (0x23, _) => Act::Go((self.files.len() - 1 - self.now) as isize),
            (0x26 | 0x6B | 0xBB, _) => Act::Zoom(1.4),
            (0x28 | 0x6D | 0xBD, _) => Act::Zoom(1.0 / 1.4),
            (0x30 | 0x60 | 0x31 | 0x61, _) if self.pic.is_some() => {
                let whole = matches!(k.code, 0x30 | 0x60);
                self.zoom(if whole { 0.0 } else { 1.0 }, None, cx);
                return true;
            }
            (0x52, false) if !film => Act::Turn,
            (0x74, _) => Act::Slides,
            (0x2E, _) => Act::Bin,
            (0x5A, true) if self.binned.is_some() || self.binning > 0 => Act::Undo,
            (0x43, true) => Act::Copy,
            (0x49, false) => Act::About,
            (0x4D, false) if film => Act::Mute,
            (0x53, false) if film => {
                let to = self.film.as_ref().and_then(|f| if f.sub.is_none() && !f.subs.is_empty() { Some(0) } else { None });
                Act::Word(to)
            }
            // The keys with < and >
            (0xBC | 0xBE, false) if film => {
                let now = self.film.as_ref().map_or(1.0, |f| f.speed);
                let i = SPEEDS.iter().position(|s| *s == now).unwrap_or(2);
                self.wake(cx);
                Act::Speed(SPEEDS[if k.code == 0xBE { (i + 1).min(SPEEDS.len() - 1) } else { i.saturating_sub(1) }])
            }
            _ => return false,
        };
        self.act(act, How::default(), cx);
        true
    }
    fn message(&mut self, m: Msg, cx: &mut Cx<Self>) {
        match m {
            Msg::Folder(first, i, files) => {
                // Somebody may have gone on, or opened something else, in the meantime.
                if self.files.len() != 1 || self.files[0] != first {
                    return cx.still();
                }
                (self.files, self.now) = (files, i);
                self.files[i] = first;
                self.wonder();
                self.nearby();
            }
            Msg::Small(p, b) => {
                if let Some(s) = self.small.get_mut(&p) {
                    *s = b.map(|b| Bitmap::new(b.w, b.h, b.bgra));
                }
                if !self.strip() {
                    cx.still();
                }
            }
            Msg::Chosen(f) => self.open(f),
            Msg::Shot(j, r) => {
                let mine = Some(&j.path) == self.file() && j.turns == self.turns;
                match r {
                    Ok(s) if j.part.is_some() => {
                        cx.still();
                        if mine && self.detail().as_ref() == Some(&j) {
                            if let (Some(show), Some(p), Some(part)) = (&mut self.show, &self.pic, j.part) {
                                let _ = show.detail(&s.px, part, p.frame.k);
                            }
                            self.detailed = Some(j);
                        }
                    }
                    Ok(s) => {
                        // For a window of another size, which has gone.
                        if j.room != self.whole(&j.path, 0).room && s.px.w != s.size.0 {
                            return cx.still();
                        }
                        self.keep(j, Rc::new(s));
                        if !mine {
                            return cx.still();
                        }
                        self.wonder();
                        cx.after(400, Msg::Sweep);
                    }
                    Err(_) if mine && j.part.is_none() => {
                        self.bad = true;
                        self.pic = None;
                        if let Some(s) = &mut self.show {
                            s.clear();
                        }
                    }
                    Err(_) => cx.still(),
                }
            }
            Msg::Frame(id, p) => {
                cx.still();
                if let (true, Some(q), Some(s)) = (id == self.moving, &self.pic, &mut self.show) {
                    let _ = s.frame(&p, q.frame.place(), q.frame.k);
                }
            }
            Msg::Player(id, n) => self.news(id, n, cx),
            Msg::Subs(id, v) => {
                cx.still();
                if let Some(f) = self.film.as_mut().filter(|f| f.id == id && f.subs.is_empty()) {
                    f.subs = v;
                    if !f.subs.is_empty() {
                        self.subtitles(Some(0));
                    }
                }
            }
            Msg::Cues(id, i, cues) => {
                if let Some(f) = self.film.as_mut().filter(|f| f.id == id && f.sub == Some(i)) {
                    if cues.is_empty() {
                        f.sub = None;
                        return self.tell(tr("There are no subtitles in this file").into(), None, cx);
                    }
                    f.cues = cues;
                    self.say_now();
                    self.tick(cx);
                }
            }
            Msg::WordFile(p) => {
                if let Some(f) = &mut self.film {
                    f.subs.push((p, String::new()));
                    let i = f.subs.len() - 1;
                    self.subtitles(Some(i));
                }
            }
            Msg::Peek(id, p) => {
                let ok = self.film.as_ref().is_some_and(|f| f.id == id);
                match self.peek.as_mut().filter(|_| ok) {
                    Some(q) => {
                        q.small = Some(Bitmap::new(p.w, p.h, p.bgra));
                        cx.only_rows(PEEKED);
                    }
                    None => cx.still(),
                }
            }
            Msg::Facts(p, v) => {
                if Some(&p) == self.file() {
                    self.facts = v;
                }
            }
            Msg::Binned(path, at, r) => {
                self.binning -= 1;
                let back = self.binning == 0 && std::mem::take(&mut self.back);
                match r {
                    Ok(bin) if back && bin.is_some() => {
                        self.binned = bin.map(|b| (path, at, b));
                        self.fetch(cx);
                    }
                    Ok(bin) => {
                        let back = bin.is_some().then_some(("Undo", Act::Undo));
                        self.binned = bin.map(|b| (path, at, b));
                        self.tell(tr("Moved to the Recycle Bin").into(), back, cx);
                    }
                    Err(e) => {
                        self.insert(path, at);
                        let why = match e.kind() {
                            ErrorKind::Unsupported => tr("This place has no Recycle Bin, so nothing was deleted"),
                            ErrorKind::NotFound => tr("It is no longer there"),
                            ErrorKind::PermissionDenied => tr("Windows did not allow it"),
                            _ if e.raw_os_error() == Some(32) => tr("Another program is using it"),
                            _ => tr("That did not work"),
                        };
                        self.tell(why.into(), None, cx);
                    }
                }
            }
            Msg::Back(path, at, ok) => {
                if ok {
                    self.insert(path, at);
                } else {
                    self.tell(tr("That did not work").into(), None, cx);
                }
            }
            Msg::Copied(ok) => self.tell(tr(if ok { "Copied" } else { "That did not work" }).into(), None, cx),
            Msg::Rest => {
                cx.still();
                let left = REST.saturating_sub(self.moved.elapsed());
                if !left.is_zero() {
                    return cx.after(left.as_millis() as u64 + 1, Msg::Rest);
                }
                self.resting = false;
                // Nothing goes from under the pointer, and a film that stands still is waiting for somebody.
                let stopped = self.film.as_ref().is_some_and(|f| !f.playing);
                let empty = self.files.is_empty() || self.bad;
                if self.awake && !stopped && !empty && cx.over() != Some(BAR) {
                    (self.awake, self.peek) = (false, None);
                    if self.full {
                        cx.hide_pointer();
                    }
                    cx.redraw();
                }
            }
            Msg::Tick(id) => {
                cx.still();
                self.ticking = false;
                if let Some(f) = self.film.as_mut().filter(|f| f.id == id && f.held.is_none()) {
                    if let Some(p) = f.player.as_ref().filter(|p| !p.busy()) {
                        f.at = p.position();
                    }
                    if self.awake {
                        cx.only_rows(BAR);
                    }
                }
                if self.say_now() {
                    cx.redraw();
                }
                self.tick(cx);
            }
            Msg::Slide(id) => {
                if self.slides != Some(id) {
                    return cx.still();
                }
                // Films have a time of their own, so they are left out.
                let n = self.files.len() as isize;
                let next = (1..n).find(|by| kind(&name(&self.files[(self.now as isize + by).rem_euclid(n) as usize])) == Some(Sort::Picture));
                match next {
                    Some(by) => {
                        self.go(by);
                        cx.after(SLIDE, Msg::Slide(id));
                    }
                    None => self.set_slides(false, cx),
                }
            }
            Msg::Hush(id) => {
                if self.told.as_ref().is_some_and(|t| t.id == id) {
                    self.told = None;
                } else {
                    cx.still();
                }
            }
            Msg::Sweep => {
                cx.still();
                if let Some(s) = &mut self.show {
                    s.sweep();
                }
            }
        }
    }
    fn shown(&mut self, on: bool, cx: &mut Cx<Self>) {
        self.minimized = !on;
        if let Some(g) = self.pic.as_ref().and_then(|p| p.moves.as_ref()) {
            g.set(if on { Run::On } else { Run::Wait });
        }
        if on {
            self.tick(cx);
        } else {
            self.set_slides(false, cx);
        }
    }
    fn dropped(&mut self, files: Vec<String>, _: Option<Act>, _: &mut Cx<Self>) {
        let v: Vec<PathBuf> = files.into_iter().map(PathBuf::from).collect();
        // A file with subtitles belongs to the film that is shown.
        if let ([one], Some(f)) = (&v[..], &mut self.film) {
            if one.extension().is_some_and(|e| words::ENDINGS.iter().any(|x| e.eq_ignore_ascii_case(x))) {
                f.subs.push((one.clone(), String::new()));
                let i = f.subs.len() - 1;
                return self.subtitles(Some(i));
            }
        }
        self.open(v);
    }
    fn closing(&mut self, _: &mut Cx<Self>) -> bool {
        self.remember();
        true
    }
}

/// Subtitles grow with the picture, within reason.
fn said_size(a: Rect) -> f32 {
    (a.h * 0.042).clamp(17.0, 46.0).round()
}

impl Viewer {
    fn set_full(&mut self, on: bool, cx: &mut Cx<Self>) {
        self.full = on;
        cx.set_full(on);
    }
    /// All of it, or point for point.
    fn fit(&mut self, at: Option<(f32, f32)>, cx: &mut Cx<Self>) {
        let Some(p) = &self.pic else { return cx.still() };
        // One that is small enough to be whole at its real size gets larger instead.
        let to = if !p.frame.whole {
            0.0
        } else if p.frame.k < 1.0 {
            1.0
        } else {
            (p.frame.room.0 / p.frame.size.0).min(p.frame.room.1 / p.frame.size.1)
        };
        self.zoom(to, at, cx);
    }
    fn menu(&self, at: (f32, f32), cx: &mut Cx<Self>) {
        let mut v = vec![Item::new(g::OPEN, tr("Open"), Act::Open).hint("Ctrl+O"), Item::Line];
        if let Some(f) = &self.film {
            v.push(Item::new(if f.repeat { g::CHECK } else { g::REPEAT }, tr("Repeat"), Act::Repeat));
            if self.file().is_some_and(|p| can_cut(p)) {
                v.push(Item::new(g::CUT, tr("Cut in the video editor"), Act::Cut));
            }
        }
        v.extend([
            Item::new(g::COPY, tr("Copy"), Act::Copy).hint("Ctrl+C"),
            Item::new(g::FOLDER, tr("Show in folder"), Act::Reveal),
            Item::new(g::WITH, tr("Open with"), Act::With),
            Item::new(if self.about { g::CHECK } else { g::INFO }, tr("Details"), Act::About).hint("I"),
            Item::new(g::BIN, tr("Delete"), Act::Bin).hint("Del"),
        ]);
        if skew().is_some() {
            v.extend([Item::Line, Item::new(g::APPS, tr("Always open these files with Skew"), Act::Default)]);
        }
        cx.menu(at, v);
        cx.still();
    }
    /// The picture for programs that take pictures, and always the file for those that take files.
    fn copy(&mut self, cx: &mut Cx<Self>) {
        let Some(path) = self.file().cloned() else { return };
        let (owner, picture) = (cx.window(), self.pic.is_some());
        cx.link().work(move |l| {
            let path = path.to_string_lossy().into_owned();
            let ok = clipboard::write_files(owner, std::slice::from_ref(&path), false);
            if ok && picture {
                clipboard::add_picture(owner, &path);
            }
            l.send(Msg::Copied(ok));
        });
    }
    fn news(&mut self, id: u64, n: News, cx: &mut Cx<Self>) {
        let Some(f) = self.film.as_mut().filter(|f| f.id == id) else { return cx.still() };
        match n {
            News::Opened(w, h) => {
                let Some(p) = &mut f.player else { return };
                (f.ready, f.blind, f.length, f.tracks) = (true, w == 0, p.length(), p.tracks());
                p.sized((w, h));
                let from = self.file().and_then(|p| Left::load(&util::data_dir()).of(&p.to_string_lossy()));
                self.screen();
                self.say_now();
                if let Some(t) = from {
                    self.seek(t);
                    self.tell(tr("Goes on at {}").replace("{}", &clock(t)), Some(("From the beginning", Act::Restart)), cx);
                }
                self.play(true);
            }
            News::Failed => {
                (f.blind, f.playing, f.ready) = (true, false, false);
                if let Some(p) = &mut f.player {
                    let _ = p.hide();
                }
                stay_on(false);
            }
            News::Playing(on) => {
                if f.playing == on {
                    return cx.still();
                }
                f.playing = on;
                if on {
                    f.ended = false;
                    // Windows forgets it with every file.
                    if let Some(p) = f.player.as_ref().filter(|_| f.speed != 1.0) {
                        p.speed(f.speed);
                    }
                }
                stay_on(on);
                self.wake(cx);
                self.tick(cx);
            }
            News::Arrived => {
                if let Some(p) = &mut f.player {
                    if p.arrived() && f.held.is_none() {
                        f.at = p.position();
                    }
                }
                if self.say_now() {
                    return;
                }
                cx.only_rows(BAR);
            }
            News::Ended => {
                (f.playing, f.ended, f.at) = (false, true, f.length);
                self.say_now();
                stay_on(false);
                self.wake(cx);
            }
        }
    }
}

/// Files to look at, or one with subtitles. Blocks, so it needs a thread of its own.
fn ask(owner: isize, subtitles: bool) -> Vec<PathBuf> {
    let r = || -> Result<Vec<PathBuf>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            let all = |l: &[&str]| l.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
            let (label, list) = if subtitles { ("Subtitles", all(&words::ENDINGS)) } else { ("Pictures and videos", format!("{};{}", all(&PICTURES), all(&FILMS))) };
            let (label, list) = (HSTRING::from(tr(label)), HSTRING::from(list));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(list.as_ptr()) }])?;
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | if subtitles { Default::default() } else { FOS_ALLOWMULTISELECT })?;
            d.Show(Some(util::hwnd(owner)))?;
            let v = d.GetResults()?;
            (0..v.GetCount()?).map(|i| Ok(PathBuf::from(util::take(v.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?)))).collect()
        }
    };
    r().unwrap_or_default()
}

/// `skew --view`, with the options after that: files to look at. One brings its whole folder along.
/// `--picture out.png video.mp4 [film|empty|bad] [light] [language] [small]` draws the window with something of that video in it.
pub fn run(args: &[String]) {
    let r = if args.first().is_some_and(|a| a == "--picture") {
        picture(&args[1..])
    } else {
        let files: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
        open_window(Options { name: "Skew.View", size: SIZE, least: LEAST }, move |l| {
            let mut v = Viewer::new(Some(l.clone()));
            let (desk, wish, other) = (v.desk.clone(), v.wish.clone(), l.clone());
            util::thread("pictures", move || desk.serve(|j, r| l.send(Msg::Shot(j, r))));
            util::thread("small pictures", move || wish.serve(other));
            v.open(files);
            v
        })
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn picture(args: &[String]) -> Result<()> {
    let has = |s: &str| args.iter().any(|a| a == s);
    skew_core::i18n::set_language(args.iter().skip(2).find(|a| skew_core::i18n::find(a).is_some()).map_or("en", |a| a.as_str()));
    let mut v = Viewer::new(None);
    let source = Path::new(args.get(1).map_or("", |s| s.as_str()));
    let shot = |at: f64, high: u32| -> Result<Rc<Bitmap>> {
        let mut b = None;
        pictures(source, &[at], high, |_, p| {
            b = Some(Bitmap::new(p.w, p.h, p.bgra));
            false
        })?;
        b.ok_or(windows::Win32::Foundation::E_FAIL.into())
    };
    let size = if has("small") { LEAST } else { opens(SIZE) };
    v.room = (size.0, size.1 - head());
    if has("film") {
        v.files = ["Fjord crossing.mp4", "Midnight sun.mkv"].map(PathBuf::from).into();
        v.start_film(Path::new("x"));
        if let Some(f) = &mut v.film {
            (f.blind, f.playing, f.at, f.length, f.sub) = (false, true, 1512.0, 5405.0, Some(0));
            f.said = "The ferry is late again.\nWe have all evening.".into();
        }
        v.peek = Some(Peek { at: 3120.0, asked: 0.0, small: Some(shot(30.0, 200)?) });
        v.still = Some(shot(12.0, 1080)?);
    } else if !has("empty") {
        v.files = (1..=27).map(|i| PathBuf::from(format!("Bergen {i}.jpg"))).collect();
        v.now = 3;
        if v.strip() {
            let a = v.area(size);
            v.room = (a.w, a.h);
            for i in 0..8 {
                v.small.insert(v.files[i].clone(), shot(2.0 + 5.0 * i as f64, 160).ok());
            }
        }
        v.bad = has("bad");
        if v.bad {
            v.files = vec!["Bergen 2.heic".into()];
            v.now = 0;
        } else {
            v.pic = Some(Pic { path: "x".into(), turns: 0, size: (4032, 3024), frame: Frame::new((4032, 3024), v.room), about: vec!["Pixel 9".into(), "1/250 s  f/1.7  ISO 64".into()], moves: None });
            v.about = true;
            v.facts = vec![bytes(4_812_000), disk::when(1_790_000_000)];
            v.still = Some(shot(20.0, 1080)?);
        }
    }
    save_png(Path::new(&args[0]), &snapshot(&v, size, 2.0, !has("light"), 0.0)?)
}
