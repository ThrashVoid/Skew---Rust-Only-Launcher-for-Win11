//! The thread that keeps the wallpapers moving, and knows how to stop: first it only stands still, and after a few
//! seconds a picture takes the place of everything that costs memory.
use crate::behind::{fade, lay, settled, show, Sheets};
use crate::gpu::{Chain, Gpu, Now};
use crate::media::{photo, Gif, Video};
use crate::sound::{Speaker, Want};
use skew_core::desktop::{Desktop, Fit, Pace, Play, Sound, Source, SLEEP};
use skew_platform::image::{save_png, Pixels};
use skew_platform::util::{self, hwnd};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;

/// How long the next wallpaper takes to come.
const FADE: Duration = Duration::from_millis(420);
/// Scenes are slow; more than this many frames a second would not look any different.
const SCENE: f64 = 1000.0 / 30.0;
/// The long side of the small picture for others.
const SMALL: u32 = 256;

/// What one screen shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub name: String,
    pub size: (u32, u32),
    pub sheets: Sheets,
    pub source: Source,
    pub fit: Fit,
    pub play: Play,
    pub sound: Sound,
    pub main: bool,
}
pub enum Ask {
    Show(Vec<Spec>),
    Pace(String, Pace),
    Quit,
}
/// What somebody outside can know about a screen.
#[derive(Clone, Debug, Default)]
pub struct Told {
    pub name: String,
    pub what: String,
    pub pace: String,
    pub frames: u64,
    /// The longest time between two frames in the last seconds, in milliseconds.
    pub gap: f32,
    /// Everything that costs memory is gone.
    pub asleep: bool,
    pub error: String,
}

/// The longest wait of the last five to ten seconds. How late a frame is would say nothing where the computer is too
/// slow for the film, as then each of them is.
#[derive(Default)]
struct Gaps {
    since: Option<Instant>,
    now: f32,
    before: f32,
}
impl Gaps {
    fn note(&mut self, at: Instant, by: Duration) {
        if self.since.is_none_or(|s| at - s > Duration::from_secs(5)) {
            (self.since, self.before, self.now) = (Some(at), self.now, 0.0);
        }
        self.now = self.now.max(by.as_secs_f32() * 1000.0);
    }
    fn most(&self) -> f32 {
        self.now.max(self.before)
    }
}

struct Shared {
    speaker: Speaker,
    asks: Mutex<VecDeque<Ask>>,
    told: Mutex<Vec<Told>>,
    bell: isize,
}
#[derive(Clone)]
pub struct Wall(Arc<Shared>);
impl Wall {
    /// `changed` is called with the name of a screen when the small picture of it is a new one.
    pub fn start(changed: impl Fn(String, Arc<Pixels>) + Send + 'static) -> Result<Wall> {
        let bell = unsafe { CreateEventW(None, false, false, None)? };
        let s = Arc::new(Shared { speaker: Speaker::default(), asks: Default::default(), told: Default::default(), bell: bell.0 as isize });
        let mine = s.clone();
        util::thread("wallpaper", move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            Painter { shared: mine, screens: vec![], gpu: Weak::new(), changed: Box::new(changed), weak: false }.run();
        });
        Ok(Wall(s))
    }
    pub fn ask(&self, a: Ask) {
        self.0.asks.lock().unwrap_or_else(|e| e.into_inner()).push_back(a);
        unsafe {
            let _ = SetEvent(HANDLE(self.0.bell as _));
        }
    }
    /// How it is with the sound.
    pub fn sound(&self) -> String {
        self.0.speaker.told()
    }
    pub fn told(&self) -> Vec<Told> {
        self.0.told.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

enum Film {
    Scene { name: String, at: f64 },
    Video(Box<Video>),
    Gif(Gif),
}
/// Something that moves, with all that it takes.
struct Live {
    // Goes before the device it was made with.
    chain: Option<Chain>,
    film: Film,
    gpu: Rc<Gpu>,
    /// The clock of the film when it was started or went on, and ours at that moment.
    from: (f64, Instant),
    due: Instant,
    last: Option<Instant>,
}
struct Screen {
    spec: Spec,
    live: Option<Live>,
    pace: Pace,
    /// Since when it stands still.
    still: Option<Instant>,
    /// Where to go on after sleeping.
    position: f64,
    /// The next one is coming: since when, its first picture, and what moves in it.
    coming: Option<(Instant, Option<Pixels>, Option<Live>)>,
    frames: u64,
    gaps: Gaps,
    error: String,
    /// Something of ours lies here.
    covered: bool,
}
struct Painter {
    shared: Arc<Shared>,
    screens: Vec<Screen>,
    gpu: Weak<Gpu>,
    changed: Box<dyn Fn(String, Arc<Pixels>) + Send>,
    /// There is only the processor to draw with, so nothing moves.
    weak: bool,
}

fn now_of(spec: &Spec, own: Option<(f32, f32)>, at: f64, size: (u32, u32)) -> Now {
    let (w, h) = (spec.size.0 as f32, spec.size.1 as f32);
    let r = own.map_or(skew_core::rect(0.0, 0.0, w, h), |o| spec.fit.place(spec.play.turned(o), (w, h)));
    let p = &spec.play;
    Now {
        place: [r.x / w, r.y / h, r.w / w, r.h / h],
        look: [p.brightness, p.contrast, p.saturation, p.hue],
        at: [at as f32, w / h, size.0 as f32, size.1 as f32],
        more: [p.turn as f32, p.sharpness, 0.0, 0.0],
    }
}
/// Scenes are soft. What cannot be told apart is drawn smaller, and Windows stretches it.
pub fn scene_size(name: &str, (w, h): (u32, u32)) -> (u32, u32) {
    let most = if name == "ink" { 640.0 } else { 1920.0 };
    let k = (most / w.max(h) as f32).min(1.0);
    (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1))
}

impl Live {
    fn open(gpu: Rc<Gpu>, spec: &Spec, at: f64) -> Result<Option<Live>> {
        let mut film = match &spec.source {
            Source::Scene(n) => Film::Scene { name: n.clone(), at: if at > 0.0 { at } else { 12.0 } },
            Source::Video(p) => Film::Video(Box::new(Video::open(&gpu, p, spec.fit, spec.size, &spec.play, at)?)),
            Source::Gif(p) => Film::Gif(Gif::open(&gpu, p)?),
            _ => return Ok(None),
        };
        let clock = match &mut film {
            Film::Scene { at, .. } => *at,
            Film::Video(v) => v.next(&gpu)?,
            Film::Gif(g) => g.next(&gpu)?,
        };
        let now = Instant::now();
        Ok(Some(Live { chain: None, film, gpu, from: (clock, now), due: now, last: None }))
    }
    #[allow(clippy::type_complexity)]
    fn parts(&self, spec: &Spec) -> (&str, (u32, u32), Option<(f32, f32)>, f64) {
        match &self.film {
            Film::Scene { name, at } => (name, scene_size(name, spec.size), None, *at),
            Film::Video(v) => ("frame", spec.size, Some(v.own), 0.0),
            Film::Gif(g) => ("frame", spec.size, Some((g.size.0 as f32, g.size.1 as f32)), 0.0),
        }
    }
    fn view(&self) -> Option<&windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView> {
        match &self.film {
            Film::Scene { .. } => None,
            Film::Video(v) => Some(&v.canvas().view),
            Film::Gif(g) => Some(&g.canvas().view),
        }
    }
    fn picture(&self, spec: &Spec) -> Result<Pixels> {
        let (name, _, own, at) = self.parts(spec);
        self.gpu.picture(spec.size, name, &now_of(spec, own, at, spec.size), self.view())
    }
    fn show(&mut self, spec: &Spec) -> Result<()> {
        if self.chain.is_none() {
            let size = self.parts(spec).1;
            self.chain = Some(Chain::new(&self.gpu, hwnd(spec.sheets.live), size)?);
        }
        let (name, size, own, at) = self.parts(spec);
        if let Some(c) = &self.chain {
            c.show(&self.gpu, name, &now_of(spec, own, at, size), self.view())?;
        }
        Ok(())
    }
    fn position(&self) -> f64 {
        match &self.film {
            Film::Scene { at, .. } => *at,
            Film::Video(v) => v.position(),
            Film::Gif(_) => 0.0,
        }
    }
    /// Go on from here, however long it stood.
    fn resume(&mut self) {
        self.from.1 = Instant::now();
        (self.due, self.last) = (self.from.1, None);
    }
    /// Show what is ready and get the next frame.
    fn step(&mut self, spec: &Spec, less: bool) -> Result<bool> {
        let now = Instant::now();
        let gap = spec.play.least(less);
        // A little early is on time; otherwise 30 frames a second out of 60 would become 20.
        let shown = !matches!(self.last, Some(l) if (now - l).as_secs_f64() * 1000.0 < gap * 0.85);
        if shown {
            self.show(spec)?;
            self.last = Some(now);
        }
        let speed = spec.play.speed as f64;
        let clock = match &mut self.film {
            Film::Scene { at, .. } => {
                let step = SCENE.max(gap) / 1000.0;
                *at += step * speed;
                *at
            }
            Film::Video(v) => v.next(&self.gpu)?,
            Film::Gif(g) => g.next(&self.gpu)?,
        };
        self.due = self.from.1 + Duration::from_secs_f64(((clock - self.from.0) / speed).max(0.0));
        let done = Instant::now();
        // Too slow, or the clock of the film has jumped: do not run after it.
        if self.due + Duration::from_millis(120) < done || self.due > done + Duration::from_secs(10) {
            self.from = (clock, done);
            self.due = done + Duration::from_millis(if self.due > done { 40 } else { 0 });
        }
        Ok(shown)
    }
}

/// The first picture of something that moves.
pub fn still(gpu: Rc<Gpu>, source: &Source, size: (u32, u32), fit: Fit, play: &Play) -> Result<Pixels> {
    let spec = Spec { name: String::new(), size, sheets: Sheets::default(), source: source.clone(), fit, play: *play, sound: Sound::default(), main: false };
    Live::open(gpu, &spec, 0.0)?.ok_or(Error::from(E_FAIL))?.picture(&spec)
}

impl Painter {
    fn gpu(&mut self) -> Result<Rc<Gpu>> {
        if let Some(g) = self.gpu.upgrade().filter(|g| !g.lost()) {
            return Ok(g);
        }
        let g = Rc::new(Gpu::new(false)?);
        self.gpu = Rc::downgrade(&g);
        // Tests run where there is no graphics card, and want to see it move.
        self.weak = g.soft && std::env::var_os("SKEW_SOFT").is_none();
        Ok(g)
    }
    fn run(mut self) {
        let bell = HANDLE(self.shared.bell as _);
        // Finer than the usual timer of Windows, without making that one finer for everybody.
        let timer = unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0)) };
        loop {
            loop {
                let a = self.shared.asks.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                match a {
                    Some(Ask::Quit) => return self.shared.speaker.follow(None),
                    Some(Ask::Show(specs)) => self.specs(specs),
                    Some(Ask::Pace(n, p)) => self.pace(&n, p),
                    None => break,
                }
            }
            let next = self.turn();
            self.speak();
            self.tell();
            unsafe {
                match (next, &timer) {
                    (None, _) => {
                        WaitForSingleObject(bell, INFINITE);
                    }
                    (Some(t), Ok(timer)) => {
                        let wait = t.saturating_duration_since(Instant::now());
                        if !wait.is_zero() {
                            let due = -((wait.as_nanos() / 100) as i64).max(1);
                            let _ = SetWaitableTimer(*timer, &due, 0, None, None, false);
                            WaitForMultipleObjects(&[bell, *timer], false, INFINITE);
                        }
                    }
                    (Some(t), Err(_)) => {
                        WaitForSingleObject(bell, t.saturating_duration_since(Instant::now()).as_millis() as u32);
                    }
                }
            }
        }
    }
    /// The video on the main screen is heard while it moves.
    fn speak(&self) {
        let want = self.screens.iter().find(|s| s.spec.main && s.still.is_none() && s.pace != Pace::Still).and_then(|s| match (&s.live, &s.spec.source) {
            (Some(l), Source::Video(path)) if s.spec.sound.volume > 0.0 => {
                self.shared.speaker.at(l.position(), l.due);
                Some(Want { path: path.clone(), volume: s.spec.sound.volume, polite: s.spec.sound.polite, speed: s.spec.play.speed })
            }
            _ => None,
        });
        self.shared.speaker.follow(want);
    }
    fn tell(&self) {
        let v = self.screens.iter().map(|s| Told {
            name: s.spec.name.clone(),
            what: format!("{:?}", s.spec.source),
            pace: format!("{:?}", s.pace),
            frames: s.frames,
            gap: s.gaps.most(),
            asleep: s.live.is_none() && s.coming.is_none(),
            error: s.error.clone(),
        });
        *self.shared.told.lock().unwrap_or_else(|e| e.into_inner()) = v.collect();
    }
    fn specs(&mut self, specs: Vec<Spec>) {
        let mut old = std::mem::take(&mut self.screens);
        for spec in specs {
            let before = old.iter().position(|s| s.spec.name == spec.name).map(|i| old.remove(i));
            let s = match before {
                Some(mut s) if s.spec.sheets == spec.sheets && s.spec.size == spec.size => {
                    let other = s.spec.source != spec.source || s.spec.fit != spec.fit;
                    let look = s.spec.play != spec.play;
                    let was = std::mem::replace(&mut s.spec, spec);
                    if other {
                        s.position = 0.0;
                        self.come(&mut s, &was);
                    } else if was.play.turn != s.spec.play.turn && s.spec.source.moves() {
                        // It may be needed in another size, and fades over.
                        s.position = s.live.as_ref().map_or(s.position, |l| l.position());
                        self.come(&mut s, &was);
                    } else if look {
                        // Colours change in the next frame; what stands still has to be drawn again.
                        if s.live.is_none() {
                            self.come(&mut s, &was);
                        } else if let Some(l) = &mut s.live {
                            l.from.0 = l.clock(was.play.speed);
                            l.resume();
                            let _ = l.show(&s.spec);
                        }
                    }
                    s
                }
                before => {
                    // New windows, on a new screen or of a new Explorer.
                    let same = before.as_ref().filter(|b| b.spec.source == spec.source);
                    let position = same.map_or(0.0, |b| b.live.as_ref().map_or(b.position, |l| l.position()));
                    let was = spec.clone();
                    let pace = before.as_ref().map_or(Pace::Go, |b| b.pace);
                    let mut s = Screen { spec, live: None, pace, still: None, position, coming: None, frames: 0, gaps: Gaps::default(), error: String::new(), covered: false };
                    self.come(&mut s, &was);
                    s
                }
            };
            self.screens.push(s);
        }
    }
    /// Get the next one ready, and let it fade in.
    fn come(&mut self, s: &mut Screen, was: &Spec) {
        s.error.clear();
        self.finish(s);
        let next = match &s.spec.source {
            Source::Windows => None,
            Source::Picture(p) => Some(photo(p, s.spec.fit, s.spec.size, &s.spec.play).map(|p| (p, None))),
            _ => Some(self.gpu().and_then(|g| {
                let l = Live::open(g, &s.spec, s.position)?.ok_or(Error::from(E_FAIL))?;
                Ok((l.picture(&s.spec)?, Some(l)))
            })),
        };
        match next {
            Some(Ok((first, live))) => {
                self.small(&s.spec, &first);
                if let Err(e) = lay(s.spec.sheets.cover, &first, 0) {
                    s.error = format!("{:08x} {}", e.code().0, e.message());
                }
                s.coming = Some((Instant::now(), Some(first), live));
            }
            other => {
                if let Some(Err(e)) = other {
                    s.error = format!("{:08x} {}", e.code().0, e.message());
                }
                // Back to the picture of Windows: what was there fades away.
                if s.covered {
                    if let Some(p) = s.live.as_ref().and_then(|l| l.picture(was).ok()) {
                        let _ = lay(s.spec.sheets.base, &p, 255);
                        settled();
                    }
                    s.live = None;
                    show(s.spec.sheets.live, false);
                    s.coming = Some((Instant::now(), None, None));
                }
                if s.spec.main && std::fs::remove_file(Desktop::still(&util::data_dir())).is_ok() {
                    crate::tell_dock(crate::STILL);
                }
            }
        }
    }
    /// It has faded in, or has to be there at once.
    fn finish(&mut self, s: &mut Screen) {
        let Some((_, first, live)) = s.coming.take() else { return };
        let h = s.spec.sheets;
        match first {
            Some(p) => {
                fade(h.cover, 255);
                let _ = lay(h.base, &p, 255);
                settled();
                show(h.live, false);
                s.live = live;
                if let Some(l) = &mut s.live {
                    l.resume();
                    if l.show(&s.spec).is_ok() {
                        show(h.live, true);
                        settled();
                    }
                }
                show(h.cover, false);
                s.covered = true;
                s.still = (s.pace == Pace::Still || self.weak).then(Instant::now);
            }
            None => {
                show(h.base, false);
                show(h.live, false);
                s.covered = false;
            }
        }
    }
    fn pace(&mut self, name: &str, pace: Pace) {
        let Some(i) = self.screens.iter().position(|s| s.spec.name == name) else { return };
        if self.screens[i].pace == pace {
            return;
        }
        let mut s = self.screens.remove(i);
        s.pace = pace;
        if pace == Pace::Still {
            s.still = Some(Instant::now());
        } else if !self.weak {
            s.still = None;
            if let Some(l) = &mut s.live {
                l.from.0 = l.clock(s.spec.play.speed);
                l.resume();
            } else if s.coming.is_none() && s.spec.source.moves() && s.error.is_empty() {
                self.wake(&mut s);
            }
        }
        self.screens.insert(i, s);
    }
    fn wake(&mut self, s: &mut Screen) {
        let made = self.gpu().and_then(|g| {
            let mut l = Live::open(g, &s.spec, s.position)?.ok_or(Error::from(E_FAIL))?;
            l.show(&s.spec)?;
            Ok(l)
        });
        match made {
            Ok(l) => {
                s.live = Some(l);
                show(s.spec.sheets.live, true);
            }
            // The picture stays, which is better than nothing.
            Err(e) => s.error = format!("{:08x} {}", e.code().0, e.message()),
        }
    }
    fn sleep(&mut self, s: &mut Screen) {
        let Some(l) = s.live.take() else { return };
        s.position = l.position();
        if let Ok(p) = l.picture(&s.spec) {
            let _ = lay(s.spec.sheets.base, &p, 255);
            settled();
        }
        show(s.spec.sheets.live, false);
        drop(l);
        // What the decoder and the driver had is of no use to us now.
        util::give_back();
    }
    /// Everything that is due. When there is something to do again?
    fn turn(&mut self) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut at = |t: Instant| next = Some(next.map_or(t, |n: Instant| n.min(t)));
        for i in 0..self.screens.len() {
            let mut s = self.screens.remove(i);
            let now = Instant::now();
            if let Some((since, first, _)) = &s.coming {
                let t = ((now - *since).as_secs_f32() / FADE.as_secs_f32()).min(1.0);
                if t >= 1.0 || s.pace == Pace::Still && first.is_none() {
                    self.finish(&mut s);
                } else {
                    // Slow at both ends.
                    let k = ((t * t * (3.0 - 2.0 * t)) * 255.0) as u8;
                    if first.is_some() {
                        fade(s.spec.sheets.cover, k);
                    } else {
                        fade(s.spec.sheets.base, 255 - k);
                    }
                    at(now + Duration::from_millis(15));
                }
            }
            if let Some(since) = s.still {
                if s.live.is_some() {
                    if now >= since + SLEEP {
                        self.sleep(&mut s);
                    } else {
                        at(since + SLEEP);
                    }
                }
            } else if let Some(l) = &mut s.live {
                if now >= l.due {
                    s.gaps.note(now, l.last.map_or(Duration::ZERO, |t| now - t));
                    match l.step(&s.spec, s.pace == Pace::Less) {
                        Ok(shown) => s.frames += shown as u64,
                        Err(e) => {
                            let lost = l.gpu.lost();
                            s.position = l.position();
                            s.live = None;
                            if lost {
                                self.wake(&mut s);
                            } else {
                                s.error = format!("{:08x} {}", e.code().0, e.message());
                                show(s.spec.sheets.live, false);
                            }
                        }
                    }
                }
                if let Some(l) = &s.live {
                    at(l.due);
                }
            }
            self.screens.insert(i, s);
        }
        next
    }
    /// For the glass of the dock and the colours of the widgets.
    fn small(&self, of: &Spec, p: &Pixels) {
        let k = SMALL as f32 / p.w.max(p.h) as f32;
        let s = p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32);
        // The dock takes its colour from the main screen.
        if of.main {
            let to = Desktop::still(&util::data_dir());
            let part = to.with_extension("part");
            if save_png(&part, &s).is_ok() && std::fs::rename(&part, &to).is_ok() {
                crate::tell_dock(crate::STILL);
            }
        }
        (self.changed)(of.name.clone(), Arc::new(s));
    }
}
impl Live {
    /// What the clock of the film says at the frame that comes next. `speed` is the one it was started with.
    fn clock(&self, speed: f32) -> f64 {
        match &self.film {
            Film::Scene { at, .. } => *at,
            _ => self.from.0 + self.due.saturating_duration_since(self.from.1).as_secs_f64() * speed as f64,
        }
    }
}
