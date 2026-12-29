//! `--measure`: Skew uses itself for half a minute and writes down how long everything took and what it cost.
//! The same run guards the limits in every build and tells the truth about a computer nobody here has seen.

use crate::app::{App, Tick};
use crate::overlay::Side;
use crate::state::{Page, Quick, What};
use skew_core::config::{Edge, Hide};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::Result;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime};

/// How often every panel opens.
const ROUNDS: usize = 8;
/// How long nothing happens for the measurement at rest.
const REST: u64 = 30_000;
/// Milliseconds that are worth a note.
/// How often the hidden dock is called: as usual, after a long rest, while the computer is busy.
const CALLS: [&str; 3] = ["hover", "hover.rested", "hover.busy"];
const EACH: usize = 6;
const SLOW: f64 = 16.0;
const SLOW_SHOWN: f64 = 60.0;

const PANELS: [(&str, What); 5] = [("start", What::Start), ("home", What::Home), ("store", What::Market), ("quick", What::Quick(Quick::Main)), ("settings", What::Settings(Page::General))];

const ABOUT: &str = "Times in milliseconds, memory in MB, idle in percent of one processor core.
start: from starting the program to the first picture of the dock.
drawn: from the request to everything being painted. shown: until Windows had it on its way to the screen.
frame: from one picture of the desktop to the next while panels move. late: percent of them that came too late.
hover: the hidden dock is called with the pointer, from the edge to when it is on its way. .rested: after a long time
of nothing. .busy: while other programs use all of the processor. Their frames count until the dock is in its place.
blocked: the longest time during which a click would have had to wait.
";

#[derive(Debug)]
enum Step {
    /// Everything that starts with the bar has settled.
    Begin,
    Open(usize),
    Close(usize),
    Move(usize),
    Tuck(usize),
    Call(usize),
    Rest,
    End,
}

pub struct Measure {
    file: Option<PathBuf>,
    step: Step,
    /// What was just asked for, and when.
    asked: Option<(&'static str, Instant)>,
    /// Name, milliseconds until all of it was drawn and sent, milliseconds until Windows had taken it over.
    drawn: Vec<(&'static str, f64)>,
    shown: Arc<Mutex<Vec<(&'static str, f64)>>>,
    /// The first panels also fetch what is kept from then on.
    first: f64,
    start: f64,
    before: usize,
    rest: Option<(Instant, f64, u64)>,
    /// Windows said during the rest that its apps changed, and how often the rest began anew for that.
    apps: bool,
    anew: u8,
    /// The time from one picture of the desktop to the next, while something moves.
    pace: Arc<Mutex<Vec<f64>>>,
    moving: Arc<AtomicBool>,
    /// The same while the dock comes back, by the kind of call, and where the last call begins in `pace`.
    called: [Vec<f64>; 3],
    since: Option<usize>,
    /// Keeps the processor busy while it is true.
    load: Arc<AtomicBool>,
    longest: f64,
    /// What took long while panels moved, and all that happened at rest.
    notes: Vec<String>,
}

fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
/// When this process began, in milliseconds before now, and the processor time it has used.
fn times() -> (f64, f64) {
    let (mut born, mut end, mut kernel, mut user) = Default::default();
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut born, &mut end, &mut kernel, &mut user);
        ((ticks(GetSystemTimePreciseAsFileTime()).saturating_sub(ticks(born))) as f64 / 1e4, (ticks(kernel) + ticks(user)) as f64 / 1e4)
    }
}
/// The same in cycles of the processor. The times above only count whole clock ticks of 15.6 ms, which whoever happens to run at
/// one is charged with: far too coarse for a program that hardly does anything.
fn cycles() -> u64 {
    let mut n = 0;
    let _ = unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
    n
}
/// How many of those there are in a millisecond of work.
fn per_ms() -> f64 {
    let own = || {
        let mut n = 0;
        let _ = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
        n
    };
    // Whatever interrupts this only makes a try slower, so the fastest one tells the truth.
    (0..8).fold(0.0, |best: f64, _| {
        let (at, from) = (Instant::now(), own());
        while at.elapsed().as_millis() < 5 {
            std::hint::spin_loop();
        }
        best.max((own() - from) as f64 / at.elapsed().as_secs_f64() / 1000.0)
    })
}
/// How far the start had come, and when. If it takes long, this says where.
static STEPS: Mutex<Vec<(&str, f64)>> = Mutex::new(vec![]);
pub fn step(name: &'static str) {
    STEPS.lock().unwrap_or_else(|e| e.into_inner()).push((name, times().0));
}
/// The processor time the calling thread has used.
pub fn own_time() -> std::time::Duration {
    let (mut born, mut end, mut kernel, mut user) = Default::default();
    unsafe {
        let _ = GetThreadTimes(GetCurrentThread(), &mut born, &mut end, &mut kernel, &mut user);
    }
    std::time::Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}
/// Memory that belongs to this process alone, in bytes.
fn private() -> usize {
    let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut _, c.cb);
    }
    c.PrivateUsage
}
/// The value that this share of all values does not exceed.
fn share(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len() as f64 * p).ceil() as usize).saturating_sub(1)).copied().unwrap_or(0.0)
}

impl Measure {
    pub fn new(file: Option<PathBuf>) -> Measure {
        Measure {
            file,
            step: Step::Begin,
            asked: None,
            drawn: vec![],
            shown: Default::default(),
            first: 0.0,
            start: 0.0,
            before: 0,
            rest: None,
            apps: false,
            anew: 0,
            pace: Default::default(),
            moving: Default::default(),
            called: Default::default(),
            since: None,
            load: Default::default(),
            longest: 0.0,
            notes: vec![],
        }
    }
    /// Watch the pictures of the desktop until nothing moves any more. The thread ends then, or it would count as work at rest.
    fn watch(&self) {
        self.moving.store(true, Relaxed);
        let (pace, moving) = (self.pace.clone(), self.moving.clone());
        std::thread::spawn(move || {
            let mut last = None::<Instant>;
            while moving.load(Relaxed) && unsafe { DwmFlush() }.is_ok() {
                let now = Instant::now();
                if let Some(t) = last.replace(now) {
                    pace.lock().unwrap().push((now - t).as_secs_f64() * 1e3);
                }
            }
        });
    }
    fn report(&mut self) -> String {
        let mut s = String::new();
        let mb = |b: usize| b as f64 / (1 << 20) as f64;
        let _ = writeln!(s, "start {:.1}\nfirst {:.1}", self.start, self.first);
        let mut shown = self.shown.lock().unwrap().clone();
        for (what, v) in [("drawn", &mut self.drawn), ("shown", &mut shown)] {
            for name in PANELS.iter().map(|p| p.0).chain(["edge"]).chain(CALLS) {
                let mut of: Vec<f64> = v.iter().filter(|x| x.0 == name).map(|x| x.1).collect();
                let _ = writeln!(s, "{what}.{name} {:.1}", share(&mut of, 0.5));
            }
            let mut all: Vec<f64> = v.iter().filter(|x| x.0 != "edge" && !CALLS.contains(&x.0)).map(|x| x.1).collect();
            let _ = writeln!(s, "{what}.most {:.1}\n{what}.worst {:.1}", share(&mut all, 0.95), share(&mut all, 1.0));
        }
        let mut pace = self.pace.lock().unwrap().clone();
        let usual = share(&mut pace, 0.5);
        let late = pace.iter().filter(|t| **t > usual * 1.5).count() as f64 / pace.len().max(1) as f64 * 100.0;
        let _ = writeln!(s, "frame {usual:.2}\nframe.most {:.2}\nframe.late {late:.1}\nblocked {:.1}", share(&mut pace, 0.99), self.longest);
        for (name, of) in CALLS.iter().zip(&mut self.called) {
            let late = of.iter().filter(|t| **t > usual * 1.5).count() as f64 / of.len().max(1) as f64 * 100.0;
            let _ = writeln!(s, "frame.{name} {:.2}\nframe.late.{name} {late:.1}", share(of, 0.95));
        }
        let (at, used, from) = self.rest.unwrap_or((Instant::now(), 0.0, 0));
        // Both first: finding the pace is work too.
        let (ran, spent, all) = (cycles() - from, times().1 - used, at.elapsed().as_secs_f64().max(0.001) * 10.0);
        let _ = writeln!(s, "idle {:.3}\n# idle {:.3} in clock ticks", ran as f64 / per_ms().max(1.0) / all, spent / all);
        let _ = writeln!(s, "memory.start {:.1}\nmemory {:.1}", mb(self.before), mb(private()));
        for (name, at) in STEPS.lock().unwrap_or_else(|e| e.into_inner()).iter() {
            let _ = writeln!(s, "# start {at:.0} {name}");
        }
        for (i, (name, ms)) in shown.iter().enumerate().filter(|(_, x)| x.1 > SLOW_SHOWN) {
            let _ = writeln!(s, "# slow {ms:.1} to show {name}, number {i}");
        }
        for n in &self.notes {
            let _ = writeln!(s, "{n}");
        }
        s
    }
}

impl App {
    /// Windows says that its apps changed.
    pub fn apps_moved(&mut self) {
        if let Some(m) = &mut self.measure {
            m.apps = true;
        }
    }
    /// This was done, in the time since then.
    pub fn took(&mut self, since: Instant, what: Option<String>) {
        let (Some(m), Some(what)) = (&mut self.measure, what) else { return };
        let ms = since.elapsed().as_secs_f64() * 1e3;
        if m.notes.len() < 60 && (m.rest.is_some() && !what.starts_with(' ') || ms > SLOW && m.moving.load(Relaxed)) {
            let what: String = what.chars().take(90).collect();
            m.notes.push(format!("# {} {ms:.1} {what}, {:?}", if m.rest.is_some() { "at rest" } else { "slow" }, m.step));
        }
    }
    /// Something was painted, or nothing had to be. `since`: when the loop woke up.
    pub fn measured(&mut self, since: Instant) {
        let Some(m) = &mut self.measure else { return };
        if m.start == 0.0 {
            m.start = times().0;
            self.after(Tick::Measure, 5000);
            return;
        }
        if m.moving.load(Relaxed) {
            m.longest = m.longest.max(since.elapsed().as_secs_f64() * 1e3);
        }
        // The light at the edge answers first; what counts is the dock.
        if m.asked.is_some_and(|a| CALLS.contains(&a.0)) && self.screens.first().is_some_and(|s| s.side != Side::Here) {
            return;
        }
        let Some((name, at)) = m.asked.take() else { return };
        let ms = at.elapsed().as_secs_f64() * 1e3;
        if m.first == 0.0 {
            m.first = ms;
            return;
        }
        if ms > SLOW {
            m.notes.push(format!("# slow {ms:.1} to draw {name} (awake for {:.1})", since.elapsed().as_secs_f64() * 1e3));
        }
        m.drawn.push((name, ms));
        let shown = m.shown.clone();
        let _ = (|| -> Result<()> {
            self.gfx.compositor.RequestCommitAsync()?.when(move |_| {
                shown.lock().unwrap().push((name, at.elapsed().as_secs_f64() * 1e3));
            })
        })();
    }
    pub fn measure(&mut self) {
        let Some(m) = &mut self.measure else { return };
        let ask = |m: &mut Measure, name| m.asked = Some((name, Instant::now()));
        let (next, wait) = match m.step {
            Step::Begin => {
                m.before = private();
                m.watch();
                (Step::Open(0), 100)
            }
            Step::Open(n) => {
                let (name, what) = PANELS[n % PANELS.len()].clone();
                ask(m, name);
                self.open(what, None, None);
                (Step::Close(n), 420)
            }
            Step::Close(n) => {
                self.close(false);
                (if n + 1 < ROUNDS * PANELS.len() { Step::Open(n + 1) } else { Step::Move(0) }, 260)
            }
            Step::Move(n) => {
                // The last move brings the dock back to where it was.
                ask(m, "edge");
                self.set(|c| c.bar.edge = if c.bar.edge == Edge::Bottom { Edge::Top } else { Edge::Bottom });
                (if n < 5 { Step::Move(n + 1) } else { Step::Tuck(0) }, 700)
            }
            Step::Tuck(n) => {
                if let (Some(from), Some(was)) = (m.since.take(), n.checked_sub(1)) {
                    let mut pace = m.pace.lock().unwrap();
                    let from = from.min(pace.len());
                    m.called[was / EACH].extend(pace.split_off(from));
                }
                let last = n == EACH * CALLS.len();
                if last {
                    m.load.store(false, Relaxed);
                }
                if let Some(s) = self.screens.first() {
                    self.last = (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2);
                }
                self.set(|c| c.bar.hide = if last { Hide::Never } else { Hide::Always });
                self.look_around();
                (if last { Step::Rest } else { Step::Call(n) }, 800)
            }
            Step::Call(n) => {
                match n / EACH {
                    // What a long time without use does: nothing is kept ready any more.
                    1 => {
                        self.gfx.trim();
                        skew_platform::util::give_back();
                        skew_platform::util::forget_pages();
                    }
                    2 if !m.load.swap(true, Relaxed) => {
                        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
                            let load = m.load.clone();
                            std::thread::spawn(move || {
                                while load.load(Relaxed) {
                                    std::hint::spin_loop()
                                }
                            });
                        }
                    }
                    _ => {}
                }
                m.since = Some(m.pace.lock().unwrap().len());
                ask(m, CALLS[n / EACH]);
                if let Some(s) = self.screens.first() {
                    self.last = (s.m.x + s.m.w / 3, if self.st.cfg.bar.edge == Edge::Bottom { s.m.y + s.m.h - 1 } else { s.m.y });
                }
                self.at_the_edge(0);
                (Step::Tuck(n + 1), 600)
            }
            Step::Rest if m.moving.swap(false, Relaxed) => (Step::Rest, 6000),
            // Another program was installed or updated: Skew has read the list of apps, or is about to. That is no rest.
            Step::Rest | Step::End if m.apps && m.anew < 2 => {
                m.apps = false;
                m.anew += 1;
                m.rest = None;
                m.notes.push(format!("# rest begins anew, number {}: the apps of this computer changed", m.anew));
                (Step::Rest, 20_000)
            }
            Step::Rest => {
                m.rest = Some((Instant::now(), times().1, cycles()));
                (Step::End, REST)
            }
            Step::End => {
                let text = m.report();
                match m.file.take() {
                    Some(f) => drop(std::fs::write(f, text)),
                    None => {
                        let f = skew_platform::util::data_dir().join("numbers.txt");
                        if std::fs::write(&f, format!("{ABOUT}\n{text}")).is_ok() {
                            let _ = std::process::Command::new("notepad.exe").arg(f).spawn();
                        }
                    }
                }
                self.quit = true;
                return;
            }
        };
        if let Some(m) = &mut self.measure {
            m.step = next;
        }
        self.after(Tick::Measure, wait);
    }
}
