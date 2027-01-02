//! What the editor looks like, and the threads that open, save and take small pictures.
use crate::model::{clock, ruler, Clip, Edge, Mark, Model};
use skew_compose::glass::ui_color;
use skew_compose::Bitmap;
use skew_core::i18n::tr;
use skew_core::{rect, Rect};
use skew_cut::{export, free_name, Cut, Exact, Fault, Source};
use skew_platform::image::{save_png, Pixels};
use skew_platform::slow;
use skew_platform::util;
use skew_play::{pictures, recode, News, Player};
use skew_window::{head, run as open_window, snapshot, App, Button, Cx, Drag, How, Id, Item, Key, Kind, Link, Mods, Options, Phase, Stage, Ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::{h, Result, HSTRING, PCWSTR};
use windows::Foundation::TimeSpan;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST, THREAD_PRIORITY_NORMAL};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::UI::Composition::{Compositor, ContainerVisual, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

const SIZE: (f32, f32) = (1080.0, 720.0);
const LEAST: (f32, f32) = (860.0, 560.0);
const PAD: f32 = 18.0;
/// The strip of small pictures, with its numbers above and its marks for key pictures below.
const STRIP: f32 = 54.0;
const RULER: f32 = 20.0;
/// The top of the line over the strip, below the numbers.
const KNOB: f32 = 5.0;
const TICKS: f32 = 10.0;
const SIDE: f32 = 264.0;
const ROW: f32 = 62.0;
/// How often the clock is painted while it plays.
const TICK: u64 = 100;
/// Small pictures that are kept. One takes some 20 KB, on a large screen 80.
const KEPT: usize = 240;

/// Nobody waits longer than this for the new pictures of one piece. It begins at a key picture then.
const PATIENCE: Duration = Duration::from_secs(4);
/// A mark has to stay where it is this long before its pictures are packed.
const SETTLED: Duration = Duration::from_millis(250);

const FILM: Id = "film";
const HEAD: Id = "head";
const PIECES: Id = "pieces";
const CLOCK: Id = "clock";

mod g {
    pub const OPEN: char = '\u{E8E5}';
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const KEY_BACK: char = '\u{E892}';
    pub const KEY_ON: char = '\u{E893}';
    pub const BACK: char = '\u{E76B}';
    pub const ON: char = '\u{E76C}';
    pub const CUT: char = '\u{E8C6}';
    pub const UNDO: char = '\u{E7A7}';
    pub const REDO: char = '\u{E7A6}';
    pub const REMOVE: char = '\u{E74D}';
    pub const SAVE: char = '\u{E74E}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const SOUND: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
    pub const UP: char = '\u{E70E}';
    pub const DOWN: char = '\u{E70D}';
    pub const FILM: char = '\u{E8B2}';
    pub const NOTE: char = '\u{E8D6}';
    pub const WARN: char = '\u{E7BA}';
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Open,
    AddOn,
    Play,
    Frame(isize),
    Key(bool),
    Mute,
    Mark(Edge),
    Split,
    Undo,
    Redo,
    Strip,
    Take(usize, Edge),
    Row(usize),
    Shift(isize),
    Remove,
    Join(bool),
    Exact(bool),
    Save,
    SaveIn,
    Stop,
    Reveal,
    Close,
    Stay,
}
enum Msg {
    Opened(String, std::result::Result<Arc<Source>, Fault>),
    Player(News),
    Small(usize, usize, Pixels),
    Fresh(Mark, Option<Arc<Exact>>),
    Tick(u64),
    Folder(PathBuf),
    Saving(f64),
    Saved(std::result::Result<Vec<PathBuf>, Fault>),
}

/// Small pictures that are wanted now: of this source, these key pictures, this high.
#[derive(Clone)]
struct Wish {
    source: usize,
    path: PathBuf,
    keys: Vec<(usize, f64)>,
    height: u32,
}
/// Only the newest wishes count, so whoever scrolls quickly does not wait for what is long gone.
#[derive(Default)]
struct Wishes {
    list: Mutex<(u64, Vec<Wish>)>,
    bell: Condvar,
}
impl Wishes {
    fn set(&self, w: Vec<Wish>) {
        let mut l = self.list.lock().unwrap();
        *l = (l.0 + 1, w);
        self.bell.notify_all();
    }
    fn serve(&self, link: Link<Msg>) {
        let (mut done, mut begun) = (0, false);
        loop {
            let (n, wishes) = self.bell.wait_while(self.list.lock().unwrap(), |l| l.0 == done).unwrap().clone();
            done = n;
            if !wishes.is_empty() && !std::mem::replace(&mut begun, true) {
                link.wait_for_rest();
            }
            for w in wishes {
                let times: Vec<f64> = w.keys.iter().map(|k| k.1).collect();
                let fresh = || self.list.lock().unwrap().0 == n;
                let mut there = true;
                let _ = slow::note(
                    || "small pictures".into(),
                    || {
                        pictures(&w.path, &times, w.height, |i, p| {
                            there = link.send(Msg::Small(w.source, w.keys[i].0, p));
                            there && fresh()
                        })
                    },
                );
                if !there {
                    return;
                }
                if !fresh() {
                    break;
                }
            }
        }
    }
}

/// Packs what pieces begin and end with while somebody still thinks about the next one, so that saving is only copying.
#[derive(Default)]
struct Packer {
    work: Mutex<Work>,
    bell: Condvar,
}
#[derive(Default)]
struct Work {
    list: Vec<(Clip, Arc<Source>)>,
    /// What is being packed now, and whether it is still wanted.
    busy: Option<Mark>,
    stop: bool,
    /// Somebody waits for it.
    hurry: bool,
    /// What was packed last.
    last: Option<(Mark, Option<Arc<Exact>>)>,
    since: Option<Instant>,
}
impl Packer {
    fn set(&self, mut list: Vec<(Clip, Arc<Source>)>) {
        let mut w = self.work.lock().unwrap();
        let busy = w.busy;
        w.stop = !list.iter().any(|c| Some(c.0.mark()) == busy);
        if !w.stop {
            list.retain(|c| Some(c.0.mark()) != busy);
        }
        (w.list, w.since) = (list, Some(Instant::now()));
        self.bell.notify_all();
    }
    /// Begin nothing more. What is nearly there can be waited for.
    fn rest(&self) {
        self.work.lock().unwrap().list.clear();
    }
    /// This piece, if it was at work on it.
    fn wait(&self, m: Mark, stop: &dyn Fn() -> bool) -> Option<Option<Arc<Exact>>> {
        let mut w = self.work.lock().unwrap();
        while w.busy == Some(m) {
            w.hurry = true;
            w.stop |= stop();
            w = self.bell.wait_timeout(w, Duration::from_millis(50)).unwrap().0;
        }
        w.last.as_ref().filter(|l| l.0 == m).map(|l| l.1.clone())
    }
    fn serve(&self, link: Link<Msg>) {
        let rank = |p| unsafe { drop(SetThreadPriority(GetCurrentThread(), p)) };
        loop {
            let (c, s) = {
                let mut w = self.work.lock().unwrap();
                loop {
                    let early = w.since.map_or(Duration::ZERO, |s| SETTLED.saturating_sub(s.elapsed()));
                    w = if w.list.is_empty() {
                        self.bell.wait(w).unwrap()
                    } else if !early.is_zero() {
                        self.bell.wait_timeout(w, early).unwrap().0
                    } else {
                        break;
                    };
                }
                let next = w.list.remove(0);
                (w.busy, w.stop, w.hurry) = (Some(next.0.mark()), false, false);
                next
            };
            // Whatever else is going on comes first, until somebody waits for this.
            rank(THREAD_PRIORITY_LOWEST);
            let stop = || {
                let w = self.work.lock().unwrap();
                if w.hurry {
                    rank(THREAD_PRIORITY_NORMAL);
                }
                w.stop
            };
            let e = pack(&s, &c, &stop);
            let mut w = self.work.lock().unwrap();
            w.busy = None;
            let gone = w.stop;
            w.last = (!gone).then(|| (c.mark(), e.clone()));
            drop(w);
            self.bell.notify_all();
            if !gone && !link.send(Msg::Fresh(c.mark(), e)) {
                return;
            }
        }
    }
}
/// The new pictures of a piece, unless it needs none, cannot have them or would take too long.
fn pack(s: &Source, c: &Clip, stop: &dyn Fn() -> bool) -> Option<Arc<Exact>> {
    let t = Instant::now();
    s.exact(c.piece, &|j| recode(j, &|| t.elapsed() > PATIENCE || stop())).ok().flatten().map(Arc::new)
}

/// The line over the strip. The compositor moves it while it plays.
struct Head {
    compositor: Compositor,
    line: SpriteVisual,
    knob: SpriteVisual,
    wide: f32,
    scale: f32,
}
impl Head {
    fn new(s: &Stage) -> Result<Head> {
        let ink = s.compositor.CreateColorBrushWithColor(ui_color(s.c.text))?;
        let make = |w: f32, h: f32, y: f32| -> Result<SpriteVisual> {
            let v = s.compositor.CreateSpriteVisual()?;
            v.SetBrush(&ink)?;
            v.SetSize(Vector2 { X: (w * s.scale).round(), Y: h * s.scale })?;
            v.SetOffset(Vector3 { X: 0.0, Y: y * s.scale, Z: 0.0 })?;
            Ok(v)
        };
        let (line, knob) = (make(2.0, STRIP + 2.0 + KNOB, RULER - KNOB)?, make(10.0, if s.c.design.classic() { KNOB } else { 10.0 }, RULER - KNOB)?);
        if !s.c.design.classic() {
            let (d, r) = (10.0 * s.scale, 5.0 * s.scale);
            let r = Vector2 { X: r, Y: r };
            knob.SetClip(&s.compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, d, d, r, r, r, r)?)?;
        }
        let all = s.visual.Children()?;
        all.RemoveAll()?;
        all.InsertAtTop(&line)?;
        all.InsertAtTop(&knob)?;
        Ok(Head { compositor: s.compositor.clone(), line, knob, wide: s.size.0 - 2.0 * EDGE * s.scale, scale: s.scale })
    }
    /// At this share of the strip now, and at its end after so many seconds.
    fn go(&self, at: f32, seconds: Option<f64>) -> Result<()> {
        let left = EDGE * self.scale;
        for (v, w) in [(&self.line, 2.0), (&self.knob, 10.0)] {
            let x = |share: f32| left + share * self.wide - (w * self.scale).round() / 2.0;
            let a = self.compositor.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, x(at).round())?;
            let even = self.compositor.CreateLinearEasingFunction()?;
            a.InsertKeyFrameWithEasingFunction(1.0, if seconds.is_some() { x(1.0) } else { x(at).round() }, &even)?;
            // Standing still is a very short movement too: see "Movement" in DESIGN.md.
            a.SetDuration(TimeSpan { Duration: seconds.map_or(10_000, |s| (s * 1e7) as i64).max(10_000) })?;
            v.StartAnimation(h!("Offset.X"), &a)?;
        }
        Ok(())
    }
}
/// The stage of the line is this much wider than the strip on both sides, so that its knob is whole at the ends.
const EDGE: f32 = 6.0;

struct Film {
    visual: ContainerVisual,
    compositor: Compositor,
    size: (f32, f32),
    scale: f32,
}

#[derive(Clone, PartialEq)]
enum Note {
    None,
    Bad(String),
    Saved(Vec<PathBuf>),
}

struct Editor {
    m: Model,
    link: Option<Link<Msg>>,
    /// Without one the pictures cannot be shown, but everything else goes on.
    player: Option<Player>,
    /// The source in the player, and whether it is ready.
    loaded: Option<usize>,
    ready: bool,
    blind: bool,
    /// The moment the player was sent to last.
    sent: f64,
    playing: bool,
    /// Begin as soon as it is ready.
    wanted: bool,
    until: Option<(f64, Option<usize>)>,
    round: u64,
    mute: bool,
    film: Option<Film>,
    head: Option<Head>,
    small: HashMap<(usize, usize), Rc<Bitmap>>,
    wishes: Arc<Wishes>,
    asked: Vec<(usize, usize)>,
    packer: Arc<Packer>,
    /// What the packer was asked for.
    packing: Vec<Mark>,
    opening: usize,
    saving: Option<(f64, Arc<AtomicBool>)>,
    asking: bool,
    /// Close as soon as the saving has stopped.
    leaving: bool,
    note: Note,
    /// For a picture of the window without a window.
    still: Option<Rc<Bitmap>>,
}

impl Editor {
    fn new(link: Option<Link<Msg>>) -> Editor {
        let player = link.clone().map(|l| {
            let window = l.clone();
            Player::new(
                move || window.wait_for_rest(),
                move |n| {
                    l.send(Msg::Player(n));
                },
            )
        });
        Editor {
            m: Model::new(),
            link,
            player,
            loaded: None,
            ready: false,
            blind: false,
            sent: 0.0,
            playing: false,
            wanted: false,
            until: None,
            round: 0,
            mute: false,
            film: None,
            head: None,
            small: HashMap::new(),
            wishes: Default::default(),
            asked: vec![],
            packer: Default::default(),
            packing: vec![],
            opening: 0,
            saving: None,
            asking: false,
            leaving: false,
            note: Note::None,
            still: None,
        }
    }
    fn open(&mut self, files: Vec<PathBuf>) {
        let Some(l) = &self.link else { return };
        self.opening += files.len();
        self.note = Note::None;
        l.work(move |l| {
            for f in files {
                let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                l.send(Msg::Opened(name, Source::open(&f).map(Arc::new)));
            }
        });
    }

    // Showing.

    /// The model may have moved: let the player, the line and the small pictures follow.
    fn follow(&mut self) {
        if self.m.current().is_none() {
            if let Some(p) = &mut self.player {
                p.close();
            }
            (self.loaded, self.ready, self.playing) = (None, false, false);
            return;
        }
        if self.loaded != Some(self.m.source) {
            (self.loaded, self.ready, self.blind) = (Some(self.m.source), false, false);
            self.wanted |= self.playing;
            self.playing = false;
            let file = self.m.sources[self.m.source].path.clone();
            match &mut self.player {
                Some(p) => {
                    let _ = p.hide();
                    p.open(&file);
                }
                None => self.blind = true,
            }
        } else if self.m.at != self.sent {
            self.seek();
        }
        self.until = self.m.next();
        self.line();
        self.wonder();
        self.refine();
    }
    /// Have what is missing for exact pieces packed.
    fn refine(&mut self) {
        // While it is being saved, that does it.
        if self.saving.is_some() {
            return;
        }
        let want = self.m.missing();
        let marks: Vec<Mark> = want.iter().map(|c| c.mark()).collect();
        if marks != self.packing {
            self.packing = marks;
            self.packer.set(want.into_iter().map(|c| (c, self.m.sources[c.source].clone())).collect());
        }
    }
    fn seek(&mut self) {
        self.sent = self.m.at;
        if !self.ready {
            return;
        }
        if let (Some(p), Some(s)) = (&mut self.player, self.m.current()) {
            // Into the picture rather than to its first moment, where rounding could show the one before.
            let inside = 0.4 / s.pace().max(1.0);
            p.seek(if self.m.at >= s.length { s.length - inside } else { self.m.at + inside });
        }
    }
    fn line(&self) {
        let Some(h) = &self.head else { return };
        let wide = (self.m.to - self.m.from).max(1e-6);
        let _ = h.go(((self.m.at - self.m.from) / wide) as f32, self.playing.then_some(self.m.to - self.m.at));
    }
    fn screen(&mut self) {
        if let (Some(p), Some(f), true) = (&mut self.player, &self.film, self.ready) {
            let _ = p.show(&f.compositor, &f.visual, f.size, 12.0 * f.scale);
        }
    }
    fn play(&mut self, on: bool, cx: &mut Cx<Self>) {
        self.round += 1;
        self.wanted = false;
        if on && !self.ready {
            self.wanted = !self.blind;
            return;
        }
        let Some(p) = &self.player else { return };
        if !on {
            p.pause();
            self.playing = false;
            // To a whole picture, so that a mark set here is what can be seen.
            let at = p.position();
            self.m.go(at);
            self.follow();
            return;
        }
        if self.m.at >= self.m.length() - 0.01 {
            self.m.go(0.0);
            self.follow();
        }
        if let Some(p) = &self.player {
            p.play();
        }
        self.playing = true;
        self.until = self.m.next();
        self.line();
        cx.after(TICK, Msg::Tick(self.round));
    }
    /// A moment later. The clock goes on, and at the end of a piece the next one begins.
    fn tick(&mut self, cx: &mut Cx<Self>) {
        let Some(p) = self.player.as_ref().filter(|p| !p.busy()) else {
            cx.after(TICK, Msg::Tick(self.round));
            return cx.still();
        };
        let at = p.position();
        match self.until {
            Some((end, next)) if at >= end - 0.008 => {
                match next {
                    Some(n) if self.m.joined => {
                        self.m.choose(n);
                        self.follow();
                    }
                    _ => {
                        self.play(false, cx);
                        self.m.go(end);
                        return self.follow();
                    }
                }
                if self.playing {
                    cx.after(TICK, Msg::Tick(self.round));
                }
            }
            _ => {
                (self.m.at, self.sent) = (at, at);
                let left = self.until.map_or(TICK, |u| ((u.0 - at) * 1000.0) as u64).clamp(5, TICK);
                cx.after(left, Msg::Tick(self.round));
                if self.m.follow() {
                    self.line();
                    self.wonder();
                } else {
                    cx.only_rows(CLOCK);
                }
            }
        }
    }

    // Small pictures.

    /// The key pictures of the strip from left to right, one for each place.
    fn places(&self, wide: f32) -> Vec<usize> {
        let Some(s) = self.m.current().filter(|s| s.video().is_some()) else { return vec![] };
        let n = (wide / tile(s)).ceil().max(1.0) as usize;
        let step = (self.m.to - self.m.from) * (tile(s) / wide) as f64;
        (0..n).map(|i| key_at(s, self.m.from + (i as f64 + 0.5) * step)).collect()
    }
    /// The key picture a piece begins with.
    fn face(&self, i: usize) -> Option<(usize, usize)> {
        let c = self.m.clips().get(i)?;
        let s = &self.m.sources[c.source];
        s.video()?;
        Some((c.source, key_at(s, c.piece.from)))
    }
    fn wonder(&mut self) {
        let Some(h) = &self.head else { return };
        let mut want: Vec<(usize, usize)> = self.places(h.wide / h.scale).into_iter().map(|k| (self.m.source, k)).collect();
        want.extend((0..self.m.clips().len()).filter_map(|i| self.face(i)));
        want.sort_unstable();
        want.dedup();
        if self.small.len() > KEPT {
            self.small.retain(|k, _| want.binary_search(k).is_ok());
        }
        want.retain(|k| !self.small.contains_key(k));
        if want == self.asked {
            return;
        }
        let height = (STRIP * h.scale).round() as u32;
        let mut wishes: Vec<Wish> = vec![];
        for (s, k) in &want {
            let source = &self.m.sources[*s];
            let one = (*k, source.keys()[*k]);
            match wishes.last_mut() {
                Some(w) if w.source == *s => w.keys.push(one),
                _ => wishes.push(Wish { source: *s, path: source.path.clone(), keys: vec![one], height }),
            }
        }
        // What is on screen first.
        wishes.sort_by_key(|w| w.source != self.m.source);
        self.asked = want;
        self.wishes.set(wishes);
    }
    /// This picture, or the nearest there is until it comes.
    fn near(&self, source: usize, key: usize) -> Option<&Rc<Bitmap>> {
        self.small.get(&(source, key)).or_else(|| self.small.iter().filter(|s| s.0 .0 == source).min_by_key(|s| s.0 .1.abs_diff(key)).map(|s| s.1))
    }

    // Saving.

    fn save(&mut self, folder: Option<PathBuf>) {
        let Some(l) = self.link.clone().filter(|_| self.saving.is_none() && !self.m.clips().is_empty()) else { return };
        let (sources, runs, joined) = (self.m.sources.clone(), self.m.runs(), self.m.joined);
        note("asked to save");
        let missing = self.m.missing();
        self.m.tidy();
        let fresh = if self.m.exact { self.m.fresh.clone() } else { HashMap::new() };
        self.packing.clear();
        self.packer.rest();
        let packer = self.packer.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.saving = Some((0.0, stop.clone()));
        self.note = Note::None;
        let begun = Instant::now();
        l.work(move |l| {
            note(&format!("at work after {:.0?}", begun.elapsed()));
            let all: Vec<&Source> = sources.iter().map(|s| &**s).collect();
            let runs: Vec<Cut> = (runs.iter())
                .map(|c| {
                    let exact = fresh.get(&c.mark()).cloned().unwrap_or_else(|| {
                        let wanted = missing.contains(c) && !stop.load(Relaxed);
                        let e = wanted.then(|| packer.wait(c.mark(), &|| stop.load(Relaxed)).unwrap_or_else(|| pack(&sources[c.source], c, &|| stop.load(Relaxed)))).flatten();
                        if wanted && !stop.load(Relaxed) {
                            l.send(Msg::Fresh(c.mark(), e.clone()));
                        }
                        e
                    });
                    Cut { source: c.source, piece: c.piece, exact }
                })
                .collect();
            let packed = begun.elapsed();
            let files: Vec<_> = if joined { vec![&runs[..]] } else { runs.chunks(1).collect() };
            let mut done = vec![];
            let mut told = Instant::now();
            for (i, f) in files.iter().enumerate() {
                let from = &sources[f[0].source].path;
                let to = free_name(from, folder.as_deref().or(from.parent()).unwrap_or(Path::new(".")), tr("cut"));
                let mut tell = |share| {
                    if told.elapsed() > Duration::from_millis(50) {
                        told = Instant::now();
                        l.send(Msg::Saving((i as f64 + share) / files.len() as f64));
                    }
                    !stop.load(Relaxed)
                };
                let mut r = export(&all, f, &to, &mut tell);
                if r == Err(Fault::Different) && f.iter().any(|c| c.exact.is_some()) {
                    // New pictures of two sources that do not go together. The old ones do.
                    let plain: Vec<Cut> = f.iter().map(|c| (c.source, c.piece).into()).collect();
                    r = export(&all, &plain, &to, &mut tell);
                }
                match r {
                    Ok(r) => {
                        note(&format!("packed after {packed:.0?} {}, saved: {:.0?}", if missing.is_empty() { "(nothing to do)" } else { "" }, r.steps));
                        done.push(r.path)
                    }
                    Err(e) => {
                        l.send(Msg::Saved(Err(e)));
                        return;
                    }
                }
            }
            l.send(Msg::Saved(Ok(done)));
        });
    }

    // Drawing.

    fn strip(&self, ui: &mut Ui<Act>, mut a: Rect) {
        let (m, c) = (&self.m, ui.c);
        let Some(source) = m.current() else { return };
        let wide = (m.to - m.from).max(1e-6);
        let whole = a;
        let x = |t: f64| whole.x + ((t - m.from) / wide) as f32 * whole.w;

        let numbers = a.cut_top(RULER);
        let step = ruler(wide, (a.w / 76.0) as usize);
        let mut t = (m.from / step).ceil() * step;
        while t <= m.to + 1e-9 {
            let label = clock(t);
            let label = if step >= 1.0 { label.split('.').next().unwrap_or("") } else { &label };
            let w = ui.p.measure(label, 11.0, 400);
            // Whole inside, also the first and the last.
            ui.text(label, rect((x(t) - w / 2.0).clamp(a.x, a.right() - w), numbers.y, w + 2.0, numbers.h - 3.0), 11.0, 400, c.faint);
            t += step;
        }

        let strip = a.cut_top(STRIP);
        ui.p.clip(strip);
        ui.p.fill(strip, if ui.classic() { 10.0 } else { 14.0 }, ui.chosen_or_track());
        if source.video().is_some() {
            let w = tile(source);
            for (i, k) in self.places(strip.w).into_iter().enumerate() {
                if let Some(b) = self.near(m.source, k) {
                    ui.p.image(b, rect(strip.x + i as f32 * w, strip.y, w, strip.h), 0.0, 1.0);
                }
            }
        } else {
            ui.p.icon(g::NOTE, strip, 20.0, c.faint);
        }
        // What is left out lies in the dark.
        let mut kept: Vec<(f64, f64)> = m.clips().iter().filter(|p| p.source == m.source).map(|p| (p.piece.from, p.piece.to)).collect();
        kept.sort_by(|a, b| a.0.total_cmp(&b.0));
        kept.push((source.length, source.length));
        let mut from = 0.0;
        for (a, b) in kept {
            if a > from {
                ui.p.fill(rect(x(from), strip.y, x(a) - x(from), strip.h), 0.0, c.solid.alpha(0.74));
            }
            from = b.max(from);
        }
        ui.p.unclip();

        ui.spot(whole, tr("Timeline"), None, Act::Strip);
        let chosen = m.chosen();
        for (i, p) in m.clips().iter().enumerate().filter(|p| p.1.source == m.source && Some(p.0) != chosen).chain(chosen.and_then(|i| Some((i, m.clips().get(i).filter(|p| p.source == m.source)?)))) {
            let on = Some(i) == chosen;
            let (l, r) = (x(p.piece.from), x(p.piece.to));
            let ink = if on { c.accent } else { c.dim };
            ui.p.clip(rect(strip.x - 1.0, strip.y - 2.0, strip.w + 2.0, strip.h + 4.0));
            if let Some(real) = m.real(i).filter(|q| on && p.piece.from - q.from > 0.01) {
                // Comes along, because a piece can only begin at a key picture.
                let b = rect(x(real.from), strip.y, l - x(real.from), strip.h);
                ui.p.fill(b, 0.0, c.accent.alpha(0.34));
                ui.p.fill(rect(b.x, b.y, 2.0, b.h), 0.0, c.accent);
            }
            ui.p.stroke(rect(l, strip.y - 1.0, r - l, strip.h + 2.0), if ui.classic() { 8.0 } else { 14.0 }, if on { 2.5 } else { 1.0 }, ink);
            if on {
                for at in [l, r - 9.0] {
                    if ui.classic() {
                        ui.p.fill(rect(at, strip.y - 1.0, 9.0, strip.h + 2.0), 4.0, ink);
                    } else {
                        ui.p.fill(rect(at, strip.cy() - 13.0, 9.0, 26.0), 4.5, ink);
                    }
                    ui.p.fill(rect(at + 3.5, strip.cy() - 7.0, 2.0, 14.0), 1.0, c.on_accent);
                }
            }
            ui.p.unclip();
            for (at, e) in [(l - 5.0, Edge::From), (r - 11.0, Edge::To)] {
                if at + 16.0 > strip.x && at < strip.right() {
                    ui.spot(rect(at, strip.y, 16.0, strip.h), tr(if e == Edge::From { "Start of the piece" } else { "End of the piece" }), None, Act::Take(i, e));
                }
            }
        }

        // Where a piece can begin, as long as there is room for it.
        let (a0, a1) = (source.keys().partition_point(|k| *k < m.from), source.keys().partition_point(|k| *k <= m.to));
        if source.video().is_some() && (a1 - a0) as f32 * 5.0 < strip.w {
            for k in &source.keys()[a0..a1] {
                ui.p.fill(rect(x(*k).min(strip.right() - 1.5), strip.bottom() + 5.0, 1.5, 4.0), 0.0, c.faint);
            }
        }
        if self.still.is_some() {
            let at = x(m.at);
            ui.p.fill(rect(at - 1.0, strip.y - KNOB, 2.0, STRIP + 2.0 + KNOB), 0.0, c.text);
            if ui.classic() {
                ui.p.fill(rect(at - 5.0, strip.y - KNOB, 10.0, KNOB), 0.0, c.text);
            } else {
                ui.p.circle(at, strip.y - KNOB + 5.0, 5.0, c.text);
            }
        }
    }
    fn controls(&self, ui: &mut Ui<Act>, a: Rect) {
        let c = ui.c;
        let mut left = a;
        ui.list(CLOCK, left.cut_left(148.0), a.h, 1);
        for (glyph, label, act, on) in [(g::UNDO, "Undo", Act::Undo, self.m.can_undo()), (g::REDO, "Redo", Act::Redo, self.m.can_redo())] {
            let r = left.cut_left(34.0).center(34.0, 34.0);
            if on {
                ui.icon_button(r, glyph, tr(label), act);
            } else {
                ui.p.icon(glyph, r, 15.0, c.faint.alpha(0.5));
            }
        }
        let sound = if self.mute { (g::MUTE, "Sound on") } else { (g::SOUND, "Sound off") };
        ui.icon_button(left.cut_left(34.0).center(34.0, 34.0), sound.0, tr(sound.1), Act::Mute);

        let mut right = a;
        for (label, glyph, act) in [("Split", Some(g::CUT), Act::Split), ("End here", None, Act::Mark(Edge::To)), ("Start here", None, Act::Mark(Edge::From))] {
            let w = ui.p.measure(tr(label), 13.0, 600) + if glyph.is_some() { 58.0 } else { 36.0 };
            ui.button(right.cut_right(w).center(w, ui.kit().button), glyph, tr(label), Kind::Normal, act);
            right.cut_right(8.0);
        }

        // In the middle of the window, unless the words at the right need the room.
        let mut mid = rect((a.cx() - 98.0).min(right.right() - 204.0).max(left.x + 4.0), a.y, 196.0, a.h);
        let small = |r: Rect| r.center(34.0, 34.0);
        ui.icon_button(small(mid.cut_left(36.0)), g::KEY_BACK, tr("Previous keyframe"), Act::Key(false));
        ui.icon_button(small(mid.cut_left(36.0)), g::BACK, tr("One picture back"), Act::Frame(-1));
        let play = mid.cut_left(52.0).center(48.0, 36.0);
        ui.p.fill(play, play.h / 2.0, c.accent);
        let on = self.playing || self.wanted;
        ui.p.icon(if on { g::PAUSE } else { g::PLAY }, play, 16.0, c.on_accent);
        ui.spot(play, tr(if on { "Pause" } else { "Play" }), Some(play.h / 2.0), Act::Play);
        ui.icon_button(small(mid.cut_left(36.0)), g::ON, tr("One picture on"), Act::Frame(1));
        ui.icon_button(small(mid.cut_left(36.0)), g::KEY_ON, tr("Next keyframe"), Act::Key(true));
    }
    fn foot(&self, ui: &mut Ui<Act>, mut a: Rect) {
        let c = ui.c;
        let wide = |ui: &Ui<Act>, s: &str| ui.p.measure(s, 13.0, 600) + 58.0;
        if let Some((share, _)) = &self.saving {
            let w = wide(ui, tr("Stop"));
            ui.button(a.cut_right(w), None, tr("Stop"), Kind::Normal, Act::Stop);
            a.cut_right(16.0);
            ui.text(tr("Saving…"), a.cut_left(90.0), 13.0, 600, c.text);
            let bar = a.center(a.w, 8.0);
            ui.p.fill(bar, bar.h / 2.0, c.track);
            ui.p.fill(rect(bar.x, bar.y, (bar.w * *share as f32).max(12.0), bar.h), bar.h / 2.0, c.accent);
            return;
        }
        let w = wide(ui, tr("Save"));
        ui.button(a.cut_right(w), Some(g::SAVE), tr("Save"), Kind::Main, Act::Save);
        a.cut_right(6.0);
        let r = a.cut_right(36.0);
        ui.icon_button(r, g::FOLDER, tr("Save in another folder"), Act::SaveIn);
        a.cut_right(14.0);
        if self.m.clips().len() > 1 {
            let can = self.m.joins();
            let kinds = [("One file", true), ("Separate files", false)];
            let themed = !ui.classic();
            if themed && can {
                let all = kinds.map(|(label, on)| (tr(label), self.m.joined == on, Act::Join(on)));
                let w = ui.choice_width(&all);
                ui.choice(a.cut_left(w), &all);
            }
            for (label, on) in kinds.into_iter().filter(|_| !(themed && can)) {
                let w = ui.p.measure(tr(label), 13.0, 600) + 32.0;
                let r = a.cut_left(w);
                let lit = self.m.joined == on;
                if lit {
                    ui.p.fill(r, r.h / 2.0, c.track);
                }
                ui.center(
                    tr(label),
                    r,
                    13.0,
                    if lit { 600 } else { 400 },
                    if on && !can {
                        c.faint
                    } else if lit {
                        c.text
                    } else {
                        c.dim
                    },
                );
                if can || !on {
                    ui.spot(r, tr(label), Some(r.h / 2.0), Act::Join(on));
                }
                a.cut_left(4.0);
            }
            a.cut_left(12.0);
        }
        match &self.note {
            Note::None if self.m.clips().len() > 1 && !self.m.joins() => ui.text(tr(Fault::Different.text()), a, 12.5, 400, c.dim),
            Note::None => ui.text(tr("Saved next to the original, which stays as it is"), a, 12.5, 400, c.faint),
            Note::Bad(t) => {
                ui.p.icon(g::WARN, a.cut_left(18.0), 14.0, c.bad);
                a.cut_left(8.0);
                ui.text(t, a, 12.5, 400, c.text);
            }
            Note::Saved(v) => {
                let w = ui.p.measure(tr("Show in folder"), 13.0, 600) + 36.0;
                let b = a.cut_right(w);
                ui.button(b, None, tr("Show in folder"), Kind::Normal, Act::Reveal);
                a.cut_right(12.0);
                let name = v.first().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy();
                let t = if v.len() == 1 { tr("Saved: {}").replace("{}", &name) } else { tr("Saved: {} files").replace("{}", &v.len().to_string()) };
                ui.text(&t, a, 12.5, 600, c.text);
            }
        }
    }
    fn empty(&self, ui: &mut Ui<Act>, a: Rect) {
        let c = ui.c;
        let r = a.center(460.0, 250.0);
        let mut b = r;
        let face = b.cut_top(92.0).center(104.0, 76.0);
        ui.p.fill(face, 24.0, c.track);
        ui.p.icon(g::CUT, face, 30.0, c.accent);
        b.cut_top(10.0);
        let busy = self.opening > 0;
        ui.center(tr(if busy { "Opening…" } else { "Drop a video here" }), b.cut_top(34.0), 20.0, 600, c.text);
        let (t, ink) = match &self.note {
            Note::Bad(t) => (t.as_str(), c.bad),
            _ => (tr("MP4, MOV, MKV and WebM. The original stays as it is."), c.dim),
        };
        ui.center(t, b.cut_top(26.0), 13.0, 400, ink);
        b.cut_top(18.0);
        if !busy {
            let w = ui.p.measure(tr("Open a video"), 13.0, 600) + 64.0;
            ui.button(b.cut_top(38.0).center(w, 38.0), Some(g::OPEN), tr("Open a video"), Kind::Main, Act::Open);
        }
    }
}

/// For the tests: a line in the file that `SKEW_SAVES` names, with the time of day in milliseconds.
fn note(t: &str) {
    if let Some(mut f) = std::env::var_os("SKEW_SAVES").and_then(|p| std::fs::File::options().create(true).append(true).open(p).ok()) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 86_400_000);
        let _ = std::io::Write::write_all(&mut f, format!("{now} {t}\n").as_bytes());
    }
}

/// How wide one small picture is in the strip.
fn tile(s: &Source) -> f32 {
    let (w, h) = s.video().map_or((16, 9), |v| v.size);
    (STRIP * w.max(1) as f32 / h.max(1) as f32).clamp(24.0, 160.0)
}
fn tenths(v: f64) -> String {
    let t = format!("{:.1}", v.max(0.1));
    if skew_core::i18n::decimal_comma() {
        t.replace('.', ",")
    } else {
        t
    }
}
fn key_at(s: &Source, t: f64) -> usize {
    s.keys().partition_point(|k| *k <= t + 0.0005).saturating_sub(1)
}
fn at(cx: &Cx<Editor>, m: &Model, x: f32) -> f64 {
    m.from + ((x - PAD) / (cx.size.0 - 2.0 * PAD)).clamp(0.0, 1.0) as f64 * (m.to - m.from)
}

impl App for Editor {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        let name = self.m.current().and_then(|s| Some(s.path.file_name()?.to_string_lossy().into_owned()));
        name.map_or(tr("Video editor").into(), |n| format!("{n} - {}", tr("Video editor")))
    }
    fn draw(&self, ui: &mut Ui<Act>) {
        let c = ui.c;
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head())).inset(PAD, 0.0);
        let themed = !ui.classic();
        let name = tr("Video editor");
        if themed {
            ui.name(&mut top, name);
        } else {
            let w = ui.p.measure(name, 15.0, 600);
            ui.text(name, top.cut_left(w + 2.0), 15.0, 600, c.text);
        }
        let Some(source) = self.m.current().filter(|_| !self.m.clips().is_empty()) else { return self.empty(ui, a) };
        top.cut_left(if themed { 0.0 } else { 14.0 });
        let w = ui.p.measure(tr("Add a video"), 13.0, 600) + 56.0;
        // In the themes at the other end, next to the buttons of the window.
        let add = if themed { top.cut_right(w) } else { top.cut_left(w) };
        ui.button(add.center(w, if themed { ui.kit().button } else { 32.0 }), Some(g::OPEN), tr("Add a video"), Kind::Normal, Act::Open);
        top.cut_left(if themed { 0.0 } else { 14.0 });
        ui.text(&if self.opening > 0 { tr("Opening…").into() } else { source.path.file_name().unwrap_or_default().to_string_lossy() }, top, 13.0, 400, c.dim);

        let mut a = a.inset(PAD, 0.0);
        let foot = a.cut_bottom(56.0);
        self.foot(ui, rect(foot.x, foot.y + 6.0, foot.w, 36.0));
        a.cut_bottom(4.0);
        let strip = a.cut_bottom(RULER + STRIP + TICKS);
        self.strip(ui, strip);
        ui.stage(HEAD, rect(strip.x - EDGE, strip.y, strip.w + 2.0 * EDGE, RULER + STRIP + 2.0));
        self.controls(ui, a.cut_bottom(54.0));

        let mut side = a.cut_right(SIDE);
        a.cut_right(16.0);
        let mut head = side.cut_top(28.0);
        ui.text(tr("Pieces"), head.cut_left(150.0), 13.0, 600, c.text);
        ui.right(&clock(self.m.total()), head, 13.0, 400, c.dim);
        if self.m.exactly() {
            let mut foot = side.cut_bottom(40.0);
            foot.cut_top(8.0);
            let kinds = [("Exact cuts", true), ("No re-encoding", false)];
            if themed {
                let all = kinds.map(|(label, on)| (tr(label), self.m.exact == on, Act::Exact(on)));
                let w = ui.choice_width(&all).min(foot.w);
                ui.choice(foot.cut_left(w), &all);
            }
            for (label, on) in kinds.into_iter().filter(|_| !themed) {
                let r = foot.cut_left(ui.p.measure(tr(label), 12.5, 600) + 28.0);
                let lit = self.m.exact == on;
                if lit {
                    ui.p.fill(r, r.h / 2.0, c.track);
                }
                ui.center(tr(label), r, 12.5, if lit { 600 } else { 400 }, if lit { c.text } else { c.dim });
                ui.spot(r, tr(label), Some(r.h / 2.0), Act::Exact(on));
                foot.cut_left(4.0);
            }
        }
        ui.list(PIECES, side, ROW, self.m.clips().len());

        if let Some(b) = &self.still {
            let k = (a.w / b.w as f32).min(a.h / b.h as f32);
            ui.p.image(b, a.center(b.w as f32 * k, b.h as f32 * k), 12.0, 1.0);
        } else if self.blind {
            let mut b = a.center(a.w.min(440.0), 170.0);
            ui.p.icon(g::FILM, b.cut_top(50.0), 32.0, c.faint);
            ui.center(tr("Windows cannot show this video"), b.cut_top(30.0), 16.0, 600, c.text);
            ui.center(tr("Cutting and saving work all the same."), b.cut_top(26.0), 13.0, 400, c.dim);
            if add_on(source).is_some() {
                b.cut_top(14.0);
                let w = ui.p.measure(tr("Get the add-on"), 13.0, 600) + 36.0;
                ui.button(b.cut_top(36.0).center(w, 36.0), None, tr("Get the add-on"), Kind::Normal, Act::AddOn);
            }
        } else if source.video().is_none() {
            ui.p.icon(g::NOTE, a, 46.0, c.faint);
        }
        if !self.blind {
            ui.spot(a, tr(if self.playing { "Pause" } else { "Play" }), None, Act::Play);
        }
        ui.stage(FILM, a);
    }
    fn row(&self, list: Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        let c = ui.c;
        if list == CLOCK {
            let mut r = r;
            ui.text(&clock(self.m.at), r.cut_left(82.0), 16.0, 600, c.text);
            return ui.text(&clock(self.m.length()), r, 12.5, 400, c.faint);
        }
        let Some(p) = self.m.clips().get(i) else { return };
        let on = self.m.chosen() == Some(i);
        let q = r.inset(0.0, 3.0);
        let themed = !ui.classic();
        let round = if themed { ui.kit().row } else { 12.0 };
        if on {
            ui.p.fill(q, round, ui.chosen_or_track());
            if !themed {
                ui.p.fill(rect(q.x + 8.0, q.cy() - 9.0, 3.0, 18.0), 1.5, c.accent);
            }
        }
        ui.spot(q, &format!("{} {}", tr("Piece"), i + 1), Some(round), Act::Row(i));
        let mut a = q.inset(if themed { 8.0 } else { 20.0 }, 0.0);
        let small = if themed { 12.0 } else { 7.0 };
        let face = a.cut_left(70.0).center(70.0, 40.0);
        ui.p.fill(face, small, c.track);
        match self.face(i).and_then(|(s, k)| self.near(s, k)) {
            Some(b) => ui.p.image(b, face, small, 1.0),
            None => ui.p.icon(if self.m.sources[p.source].video().is_some() { g::FILM } else { g::NOTE }, face, 16.0, c.faint),
        }
        a.cut_left(12.0);
        a.w = q.right() - a.x - 8.0;
        if on {
            ui.icon_button(a.cut_right(32.0).center(32.0, 32.0), g::REMOVE, tr("Remove the piece"), Act::Remove);
        }
        let real = self.m.real(i);
        let early = real.map_or(0.0, |q| p.piece.from - q.from);
        let lines = [rect(a.x, q.y + 9.0, a.w, 19.0), rect(a.x, q.y + 28.0, a.w, 18.0)];
        ui.text(&clock(real.map_or(0.0, |q| q.length())), lines[0], 14.0, 600, c.text);
        if early > 0.01 {
            let t = tr("starts {} s early").replace("{}", &tenths(early));
            ui.text(&t, lines[1], 12.0, 400, c.accent);
        } else {
            let t = clock(p.piece.from);
            ui.text(&tr("from {}").replace("{}", &t), lines[1], 12.0, 400, c.dim);
        }
    }
    fn staged(&mut self, id: Id, on: Option<&Stage>) {
        if id == HEAD {
            self.head = on.and_then(|s| Head::new(s).ok());
            self.line();
            return self.wonder();
        }
        self.film = on.map(|s| Film { visual: s.visual.clone(), compositor: s.compositor.clone(), size: s.size, scale: s.scale });
        match on {
            Some(_) => self.screen(),
            None => {
                if let Some(p) = &mut self.player {
                    let _ = p.hide();
                }
            }
        }
    }
    fn sheet(&self) -> Option<(f32, f32)> {
        self.asking.then_some((420.0, 158.0))
    }
    fn draw_sheet(&self, r: Rect, ui: &mut Ui<Act>) {
        let mut a = r.inset(22.0, 18.0);
        ui.text(tr("Stop saving?"), a.cut_top(28.0), 17.0, 600, ui.c.text);
        ui.text(tr("The new video is not finished yet."), a.cut_top(30.0), 13.0, 400, ui.c.dim);
        let mut foot = a.cut_bottom(34.0);
        for (label, kind, act) in [("Stop and close", Kind::Danger, Act::Close), ("Keep saving", Kind::Normal, Act::Stay)] {
            let w = ui.p.measure(tr(label), 13.0, 600) + 40.0;
            ui.button(foot.cut_right(w), None, tr(label), kind, act);
            foot.cut_right(10.0);
        }
    }
    fn leave_sheet(&mut self, _: &mut Cx<Self>) {
        self.asking = false;
    }

    fn act(&mut self, a: Act, how: How, cx: &mut Cx<Self>) {
        match a {
            Act::Open => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    for f in ask(owner, false) {
                        let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        l.send(Msg::Opened(name, Source::open(&f).map(Arc::new)));
                    }
                });
                return cx.still();
            }
            Act::AddOn => {
                if let Some(q) = self.m.current().and_then(|s| add_on(s)) {
                    util::open(&format!("ms-windows-store://search/?query={q}"));
                }
            }
            Act::Play => return self.play(!(self.playing || self.wanted), cx),
            Act::Frame(by) => {
                self.halt(cx);
                self.m.frame(by);
            }
            Act::Key(on) => {
                self.halt(cx);
                self.m.key(on);
            }
            Act::Mute => {
                self.mute = !self.mute;
                if let Some(p) = &self.player {
                    p.volume(if self.mute { 0.0 } else { 1.0 });
                }
            }
            Act::Mark(e) => {
                self.halt(cx);
                self.m.mark(e);
            }
            Act::Split => {
                self.halt(cx);
                self.m.split();
                self.see(cx);
            }
            Act::Undo => drop(self.m.undo()),
            Act::Redo => drop(self.m.redo()),
            Act::Strip => {
                let t = at(cx, &self.m, how.at.0);
                self.m.go(t);
                self.m.touch();
            }
            Act::Take(i, e) => {
                self.halt(cx);
                self.m.choose(i);
                if e == Edge::To {
                    let to = self.m.clips()[i].piece.to;
                    self.m.go(to);
                }
            }
            Act::Row(i) => {
                if self.m.chosen() != Some(i) || how.button == Button::Left {
                    self.m.choose(i);
                }
                if how.button == Button::Right {
                    let mut v = vec![];
                    if i > 0 {
                        v.push(Item::new(g::UP, tr("Move up"), Act::Shift(-1)).hint("Alt+↑"));
                    }
                    if i + 1 < self.m.clips().len() {
                        v.push(Item::new(g::DOWN, tr("Move down"), Act::Shift(1)).hint("Alt+↓"));
                    }
                    v.push(Item::new(g::REMOVE, tr("Remove the piece"), Act::Remove).hint("Del"));
                    cx.menu(how.at, v);
                }
            }
            Act::Shift(by) => {
                self.m.shift(by);
                self.see(cx);
            }
            Act::Remove => {
                self.halt(cx);
                self.m.remove();
            }
            Act::Join(on) => self.m.joined = on,
            Act::Exact(on) => self.m.exact = on,
            Act::Save => self.save(None),
            Act::SaveIn => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    if let Some(f) = ask(owner, true).pop() {
                        l.send(Msg::Folder(f));
                    }
                });
            }
            Act::Stop => self.stop(),
            Act::Reveal => {
                if let Note::Saved(v) = &self.note {
                    if let Some(p) = v.first().map(|p| p.to_string_lossy().into_owned()) {
                        cx.link().work(move |_| util::reveal(&p));
                    }
                }
            }
            Act::Close => {
                self.stop();
                self.asking = false;
                // It closes once nothing half done is left behind.
                self.leaving = true;
            }
            Act::Stay => self.asking = false,
        }
        self.follow();
    }
    fn drag(&mut self, d: Drag<Act>, cx: &mut Cx<Self>) {
        match (&d.act, d.phase) {
            (Some(Act::Take(..)), Phase::End(_)) => self.m.let_go(),
            (Some(Act::Take(i, e)), _) => {
                self.halt(cx);
                let t = at(cx, &self.m, d.at.0);
                self.m.drag(*i, *e, t);
            }
            (Some(Act::Strip), _) => {
                self.halt(cx);
                let t = at(cx, &self.m, d.at.0);
                self.m.go(t);
                if d.phase == Phase::End(true) {
                    self.m.touch();
                } else {
                    // Only the line and the clock have moved.
                    cx.only_rows(CLOCK);
                }
            }
            (Some(Act::Row(i)), Phase::End(true)) => {
                if let Some(Act::Row(to)) = d.over {
                    self.m.place(*i, if to > *i { to + 1 } else { to });
                }
            }
            _ => return cx.still(),
        }
        self.follow();
    }
    fn wheel(&mut self, by: f32, p: (f32, f32), mods: Mods, cx: &mut Cx<Self>) -> bool {
        if self.m.clips().is_empty() {
            return false;
        }
        let around = at(cx, &self.m, p.0);
        if mods.shift {
            self.m.pan(-by as f64 * 0.15);
        } else {
            self.m.zoom(1.25f64.powf(by as f64), around);
        }
        self.line();
        self.wonder();
        true
    }
    fn key(&mut self, k: Key, cx: &mut Cx<Self>) -> bool {
        let act = match (k.code, k.mods.ctrl) {
            (0x4F, true) => Act::Open,
            _ if self.m.clips().is_empty() && !self.m.can_undo() && !self.m.can_redo() => return false,
            (0x53, true) => Act::Save,
            (0x5A, true) if k.mods.shift => Act::Redo,
            (0x5A, true) => Act::Undo,
            (0x59, true) => Act::Redo,
            (0x20, false) => Act::Play,
            (0x49, false) => Act::Mark(Edge::From),
            (0x4F, false) => Act::Mark(Edge::To),
            (0x53, false) => Act::Split,
            (0x4D, false) => Act::Mute,
            (0x2E, _) => Act::Remove,
            (0x25, true) => Act::Key(false),
            (0x27, true) => Act::Key(true),
            (0x25, _) => Act::Frame(-1),
            (0x27, _) => Act::Frame(1),
            (0x26, _) if k.mods.alt => Act::Shift(-1),
            (0x28, _) if k.mods.alt => Act::Shift(1),
            (0x26, _) | (0x28, _) => {
                self.m.step(if k.code == 0x26 { -1 } else { 1 });
                self.see(cx);
                self.follow();
                return true;
            }
            (0x24, _) | (0x23, _) => {
                self.halt(cx);
                self.m.go(if k.code == 0x24 { 0.0 } else { f64::MAX });
                self.follow();
                return true;
            }
            _ => return false,
        };
        self.act(act, How::default(), cx);
        true
    }
    fn message(&mut self, msg: Msg, cx: &mut Cx<Self>) {
        match msg {
            Msg::Opened(name, r) => {
                self.opening = self.opening.saturating_sub(1);
                match r {
                    Ok(s) => {
                        self.m.add(s);
                        if !self.m.joins() {
                            self.m.joined = false;
                        }
                        self.note = Note::None;
                        self.see(cx);
                        self.follow();
                    }
                    Err(e) => self.note = Note::Bad(format!("{name}: {}", tr(e.text()))),
                }
            }
            Msg::Player(n) => self.news(n, cx),
            Msg::Small(s, k, p) => {
                self.small.insert((s, k), Bitmap::new(p.w, p.h, p.bgra));
                self.asked.retain(|a| *a != (s, k));
            }
            Msg::Fresh(mark, e) => {
                self.packing.retain(|m| *m != mark);
                self.m.fresh.insert(mark, e);
                self.m.tidy();
            }
            Msg::Tick(n) if n == self.round && self.playing => self.tick(cx),
            Msg::Tick(_) => cx.still(),
            Msg::Folder(f) => self.save(Some(f)),
            Msg::Saving(share) => {
                if let Some(s) = &mut self.saving {
                    s.0 = share;
                }
            }
            Msg::Saved(r) => {
                self.saving = None;
                self.asking = false;
                if self.leaving {
                    return cx.close();
                }
                self.refine();
                self.note = match r {
                    Ok(v) => Note::Saved(v),
                    Err(Fault::Stopped) => Note::None,
                    Err(e) => Note::Bad(tr(e.text()).into()),
                };
                if let Note::Bad(t) = &self.note {
                    cx.say(t);
                }
            }
        }
    }
    fn shown(&mut self, on: bool, cx: &mut Cx<Self>) {
        // Nobody watches.
        if !on && self.playing {
            self.play(false, cx);
        }
    }
    fn dropped(&mut self, files: Vec<String>, _: Option<Act>, _: &mut Cx<Self>) {
        self.open(files.into_iter().map(PathBuf::from).collect());
    }
    fn closing(&mut self, _: &mut Cx<Self>) -> bool {
        self.asking = self.saving.is_some();
        !self.asking
    }
}
impl Editor {
    fn halt(&mut self, cx: &mut Cx<Self>) {
        if self.playing || self.wanted {
            self.play(false, cx);
        }
    }
    fn see(&self, cx: &mut Cx<Self>) {
        if let Some(i) = self.m.chosen() {
            cx.see(PIECES, i);
        }
    }
    fn stop(&self) {
        if let Some((_, stop)) = &self.saving {
            stop.store(true, Relaxed);
        }
    }
    fn news(&mut self, n: News, cx: &mut Cx<Self>) {
        match n {
            News::Opened(w, h) => {
                let pictures = self.m.current().is_some_and(|s| s.video().is_some());
                self.ready = true;
                // It plays the sound, but has nothing for the pictures.
                self.blind = pictures && w == 0;
                if let Some(p) = &mut self.player {
                    p.sized((w, h));
                }
                self.screen();
                self.seek();
                if self.wanted {
                    self.play(true, cx);
                }
            }
            News::Failed => {
                (self.ready, self.blind, self.playing, self.wanted) = (false, true, false, false);
                if let Some(p) = &mut self.player {
                    let _ = p.hide();
                }
            }
            News::Arrived => {
                if let Some(p) = &mut self.player {
                    if p.arrived() && self.playing {
                        self.line();
                    }
                }
                cx.still();
            }
            News::Ended if self.playing => {
                self.round += 1;
                self.playing = false;
                let next = self.until.and_then(|u| u.1).filter(|_| self.m.joined);
                match next {
                    Some(n) => {
                        self.m.choose(n);
                        self.follow();
                        self.play(true, cx);
                    }
                    None => {
                        self.m.go(f64::MAX);
                        self.follow();
                    }
                }
            }
            // The line sets out when the pictures do.
            News::Playing(true) if self.playing => {
                if let Some(p) = &self.player {
                    (self.m.at, self.sent) = (p.position(), p.position());
                }
                self.line();
                cx.still();
            }
            _ => cx.still(),
        }
    }
}

/// What to look for in the store of Windows, for videos it cannot play on its own.
fn add_on(s: &Source) -> Option<&'static str> {
    match s.video()?.codec.as_str() {
        "hvc1" | "hev1" | "dvh1" | "dvhe" => Some("HEVC Video Extensions"),
        "av01" => Some("AV1 Video Extension"),
        "vp09" => Some("VP9 Video Extensions"),
        _ => None,
    }
}

/// Videos to open, or a folder to save in. Blocks, so it needs a thread of its own.
fn ask(owner: isize, folder: bool) -> Vec<PathBuf> {
    let r = || -> Result<Vec<PathBuf>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            let name = HSTRING::from(tr("Videos"));
            if folder {
                d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            } else {
                d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: windows::core::w!("*.mp4;*.mov;*.m4v;*.mkv;*.webm;*.m4a") }])?;
                d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
            }
            d.Show(Some(util::hwnd(owner)))?;
            let v = d.GetResults()?;
            (0..v.GetCount()?).map(|i| Ok(PathBuf::from(util::take(v.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?)))).collect()
        }
    };
    r().unwrap_or_default()
}

/// `skew --video`, with the options after that: videos to open.
/// `--picture out.png video.mp4 [light] [language] [empty|busy|saved] [small]` draws the window with that video in it.
pub fn run(args: &[String]) {
    let r = if args.first().is_some_and(|a| a == "--picture") {
        picture(&args[1..])
    } else {
        let files: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
        open_window(Options { name: "Skew.Video", size: SIZE, least: LEAST }, move |l| {
            let mut e = Editor::new(Some(l.clone()));
            let w = e.wishes.clone();
            let (p, k) = (e.packer.clone(), l.clone());
            util::thread("small pictures", move || w.serve(l));
            util::thread("exact pieces", move || p.serve(k));
            e.open(files);
            e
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
    let mut e = Editor::new(None);
    let file = Path::new(args.get(1).map_or("", |s| s.as_str()));
    if !has("empty") {
        let s = Source::open(file).map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
        let all = s.length;
        e.m.add(Arc::new(s));
        // A part in the middle and the end are taken out, and one piece begins between two key pictures.
        for t in [0.34, 0.47, 0.86] {
            e.m.go(all * t);
            e.m.split();
        }
        e.m.remove();
        e.m.choose(1);
        e.m.remove();
        e.m.choose(1);
        e.m.go(all * 0.62);
        let mut keys = e.places(SIZE.0 - 2.0 * PAD);
        keys.extend((0..e.m.clips().len()).filter_map(|i| e.face(i)).map(|f| f.1));
        let times: Vec<f64> = keys.iter().map(|k| e.m.sources[0].keys()[*k]).collect();
        pictures(file, &times, (STRIP * 2.0) as u32, |i, p| {
            e.small.insert((0, keys[i]), Bitmap::new(p.w, p.h, p.bgra));
            true
        })?;
        let now = e.m.at;
        pictures(file, &[now], 1080, |_, p| {
            e.still = Some(Bitmap::new(p.w, p.h, p.bgra));
            true
        })?;
    }
    if has("busy") {
        e.saving = Some((0.42, Default::default()));
    }
    if has("saved") {
        e.note = Note::Saved(vec![free_name(file, Path::new(""), tr("cut"))]);
    }
    save_png(Path::new(&args[0]), &snapshot(&e, if has("small") { LEAST } else { SIZE }, 2.0, !has("light"), 0.0)?)
}
