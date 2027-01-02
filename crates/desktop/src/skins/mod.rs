//! Skins on the desktop: one window for each, that is see-through where nothing is drawn. Without any there is nothing of
//! all this in memory.
pub mod paint;
pub mod pc;

use paint::Brush;
use pc::Pc;
use skew_core::desktop::Worn;
use skew_core::{rect, Rect};
use skew_platform::image::Pixels;
use skew_platform::util::{self, hwnd, id, Monitor};
use skew_skins::ini::decode;
use skew_skins::scene::Scene;
use skew_skins::{Press, Running, Skin, Wish};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The wheel, turned away from the hand and towards it.
pub const WHEEL_UP: u32 = WM_APP + 20;
pub const WHEEL_DOWN: u32 = WM_APP + 21;
/// No text file of a skin is larger.
const LARGE: u64 = 8 << 20;
/// A skin that asks to be read again each time it is read gets that no more often.
const CALM: Duration = Duration::from_secs(1);

/// Other computers are not asked for files: that would tell them who is signed in here.
pub fn near(file: &str) -> bool {
    !file.replace('/', "\\").starts_with("\\\\")
}

/// The skins in a folder, from there on. Not those that lie deeper than people put them.
pub fn all(folder: &Path) -> Vec<String> {
    fn walk(at: &Path, name: &str, deep: usize, out: &mut Vec<String>) {
        let Ok(dir) = std::fs::read_dir(at) else { return };
        for f in dir.flatten() {
            let (Ok(kind), n) = (f.file_type(), f.file_name().to_string_lossy().into_owned()) else { continue };
            let own = if name.is_empty() { n.clone() } else { format!("{name}\\{n}") };
            if out.len() >= 500 || n.starts_with(['.', '@']) {
                continue;
            } else if kind.is_dir() && deep < 6 {
                walk(&f.path(), &own, deep + 1, out);
            } else if kind.is_file() && deep > 0 && n.to_lowercase().ends_with(".ini") && !n.eq_ignore_ascii_case("desktop.ini") {
                out.push(own);
            }
        }
    }
    let mut out = vec![];
    walk(folder, "", 0, &mut out);
    out.sort_by_key(|f| f.to_lowercase());
    out
}
/// `Clock\\Big\\Big.ini` is `Big`, and `Clock\\Big\\Dark.ini` is `Big · Dark`.
pub fn name(file: &str) -> String {
    let mut p = file.rsplit('\\');
    let last = p.next().unwrap_or(file);
    let last = last.rsplit_once('.').map_or(last, |l| l.0);
    match p.next() {
        Some(f) if !f.eq_ignore_ascii_case(last) => format!("{f} · {last}"),
        _ => last.into(),
    }
}
/// Read a skin and all that belongs to it. `file` is its path from the folder of skins on.
pub fn read(folder: &Path, file: &str) -> Option<(Skin, Option<PathBuf>)> {
    let text = |p: &Path| {
        let small = std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= LARGE);
        small.then(|| std::fs::read(p).ok()).flatten().map(|b| decode(&b))
    };
    let path = folder.join(file);
    let here = path.parent()?;
    let root = Path::new(file).components().next()?.as_os_str().to_string_lossy().into_owned();
    let with = |p: &Path| format!("{}\\", p.display().to_string().trim_end_matches('\\'));
    let config = Path::new(file).parent().map(|p| p.display().to_string()).unwrap_or_default();
    let top = folder.join(&root);
    let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(with)).unwrap_or_default();
    let given: HashMap<String, String> = [
        ("@", with(&top.join("@Resources"))),
        ("currentpath", with(here)),
        ("currentfile", path.file_name()?.to_string_lossy().into_owned()),
        ("currentconfig", config),
        ("rootconfig", root),
        ("rootconfigpath", with(&top)),
        ("skinspath", with(folder)),
        ("settingspath", with(folder)),
        ("programpath", exe.clone()),
        ("programdrive", exe.get(..2).unwrap_or_default().to_string()),
        ("crlf", "\n".into()),
    ]
    .into_iter()
    .chain(screens())
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let file = |p: &str| if near(p) { text(&here.join(p.replace('/', "\\"))) } else { None };
    let skin = Skin::read(&text(&path)?, &given, &file);
    let fonts = top.join("@Resources").join("Fonts");
    Some((skin, fonts.is_dir().then_some(fonts)))
}
/// `#WORKAREAWIDTH#` and the like, of the main screen.
fn screens() -> Vec<(&'static str, String)> {
    let all = util::monitors();
    let Some(m) = all.iter().find(|m| m.primary).or(all.first()) else { return vec![] };
    let mut w = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut w as *mut _ as _), Default::default());
    }
    // In the points of a skin.
    let k = |v: i32| ((v as f32 / m.scale).round() as i32).to_string();
    vec![
        ("workareax", k(w.left)),
        ("workareay", k(w.top)),
        ("workareawidth", k(w.right - w.left)),
        ("workareaheight", k(w.bottom - w.top)),
        ("screenareax", k(m.x)),
        ("screenareay", k(m.y)),
        ("screenareawidth", k(m.w)),
        ("screenareaheight", k(m.h)),
    ]
}

struct One {
    worn: Worn,
    /// Its place in the settings.
    n: usize,
    age: Option<SystemTime>,
    run: Running,
    brush: Brush,
    window: isize,
    k: f32,
    r: Rect,
    screen: Monitor,
    next: Option<Instant>,
    begun: Instant,
    again: bool,
    shown: Scene,
    drawn: u64,
    pressed: u32,
}
impl Drop for One {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.window));
        }
    }
}
struct Drag {
    window: isize,
    from: (i32, i32),
    start: Rect,
    moved: bool,
}
#[derive(Default)]
pub struct Skins {
    list: Vec<One>,
    pc: Rc<Pc>,
    drag: Option<Drag>,
    /// What the list follows from.
    of: (Vec<Worn>, Vec<Monitor>),
    /// When their files were written.
    ages: Vec<Option<SystemTime>>,
    /// What skins wanted to start and were not allowed to.
    refused: Vec<String>,
    trouble: Vec<String>,
}
/// Something for the settings: which skin was put where.
pub struct Put {
    pub n: usize,
    pub file: String,
    pub screen: String,
    pub x: f32,
    pub y: f32,
}
impl Skins {
    pub fn windows(&self) -> impl Iterator<Item = isize> + '_ {
        self.list.iter().map(|o| o.window)
    }
    /// Show these. Those that are there already stay as they are.
    pub fn wear(&mut self, want: &[Worn], screens: &[Monitor], class: PCWSTR) {
        let folder = pc::folder();
        let ages: Vec<_> = want.iter().map(|w| std::fs::metadata(folder.join(&w.file)).and_then(|m| m.modified()).ok()).collect();
        if self.of.0 == want && self.of.1 == screens && self.ages == ages {
            return;
        }
        let moved = self.of.1 != screens;
        self.ages = ages;
        self.of = (want.to_vec(), screens.to_vec());
        let mut old = std::mem::take(&mut self.list);
        self.trouble.clear();
        for (n, w) in want.iter().enumerate() {
            if let Some(i) = old.iter().position(|o| !moved && o.worn == *w && o.age == self.ages[n]) {
                let mut o = old.remove(i);
                o.n = n;
                self.list.push(o);
                continue;
            }
            let screen = screens.iter().find(|m| if w.screen.is_empty() { m.primary } else { m.name == w.screen });
            let Some(m) = screen else { continue };
            match One::new(w, n, self.ages[n], m, class) {
                Ok(o) => self.list.push(o),
                Err(e) => self.trouble.push(format!("{}: {}", w.file, e.message())),
            }
        }
        if self.list.is_empty() {
            // Nothing stays behind for nobody.
            *self = Skins { of: std::mem::take(&mut self.of), ages: std::mem::take(&mut self.ages), trouble: std::mem::take(&mut self.trouble), ..Skins::default() };
        }
    }
    /// Whoever's turn it is. How many milliseconds until the next one's.
    pub fn tick(&mut self) -> Option<u32> {
        let now = Instant::now();
        for i in 0..self.list.len() {
            if self.list[i].next.is_some_and(|t| t <= now) {
                let wishes = self.list[i].round(&self.pc);
                self.grant(i, wishes, false);
            }
        }
        self.wait()
    }
    pub fn wait(&self) -> Option<u32> {
        let now = Instant::now();
        self.list.iter().filter_map(|o| o.next).min().map(|t| (t.saturating_duration_since(now).as_millis() as u32).max(10))
    }
    /// `pressed`: somebody asked for it just now.
    fn grant(&mut self, i: usize, wishes: Vec<Wish>, pressed: bool) {
        for w in wishes {
            match w {
                Wish::Refresh => {
                    let o = &mut self.list[i];
                    (o.again, o.next) = (true, Some(Instant::now().max(o.begun + CALM)));
                }
                Wish::Move(x, y) => {
                    let o = &mut self.list[i];
                    let r = rect(o.screen.x as f32 + x as f32 * o.screen.scale, o.screen.y as f32 + y as f32 * o.screen.scale, o.r.w, o.r.h);
                    o.go(r);
                }
                Wish::Open(what) => {
                    // Programs wait until people can be asked whether a skin may start them.
                    let web = what.len() == 1 && ["https://", "http://"].iter().any(|p| what[0].get(..p.len()).is_some_and(|s| s.eq_ignore_ascii_case(p)));
                    if pressed && web {
                        util::open(&what[0]);
                    } else if self.refused.len() < 50 {
                        self.refused.push(what.join(" "));
                    }
                }
                Wish::Unknown(_) => {}
            }
        }
    }
    /// `None` if that window is not one of these.
    pub fn mouse(&mut self, h: isize, m: u32, x: i32, y: i32, locked: bool) -> Option<Option<Put>> {
        let i = self.list.iter().position(|o| o.window == h)?;
        let o = &mut self.list[i];
        let at = ((x as f32 - o.r.x) / o.k, (y as f32 - o.r.y) / o.k);
        let press = match m {
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(hwnd(h)) };
                self.drag = Some(Drag { window: h, from: (x, y), start: o.r, moved: false });
                return Some(None);
            }
            WM_MOUSEMOVE => {
                if let Some(d) = self.drag.as_mut().filter(|d| d.window == h && !locked) {
                    let (dx, dy) = ((x - d.from.0) as f32, (y - d.from.1) as f32);
                    d.moved |= dx.hypot(dy) > 5.0;
                    if d.moved {
                        o.go(d.start.offset(dx, dy));
                    }
                }
                return Some(None);
            }
            WM_CAPTURECHANGED => {
                if let Some(d) = self.drag.take_if(|d| d.window == h).filter(|d| d.moved) {
                    o.go(d.start);
                }
                return Some(None);
            }
            WM_LBUTTONUP => {
                let d = self.drag.take();
                let _ = unsafe { ReleaseCapture() };
                match d {
                    Some(d) if d.moved => {
                        let put = o.put(&self.of.1);
                        self.of.0[o.n] = o.worn.clone();
                        return Some(Some(put));
                    }
                    Some(_) => Press::Left,
                    None => return Some(None),
                }
            }
            WM_RBUTTONUP if o.run.takes(at, Press::Right) => Press::Right,
            WM_RBUTTONUP => {
                crate::open_studio(&["skins"]);
                return Some(None);
            }
            WM_MBUTTONUP => Press::Middle,
            WHEEL_UP => Press::Up,
            WHEEL_DOWN => Press::Down,
            _ => return Some(None),
        };
        o.pressed += 1;
        o.tell(&self.pc);
        if let Some(wishes) = o.run.press(at, press, &*self.pc, &o.brush) {
            o.draw();
            self.grant(i, wishes, true);
        }
        Some(None)
    }
    pub fn report(&self) -> String {
        let mut s = String::new();
        for o in &self.list {
            s += &format!("skin {} at {:.0},{:.0} size {:.0}x{:.0} drawn {} missing {} pressed {}\n", o.worn.file, o.r.x, o.r.y, o.r.w, o.r.h, o.drawn, o.run.skin.ini.missing.len(), o.pressed);
        }
        for r in &self.refused {
            s += &format!("refused {r}\n");
        }
        for t in &self.trouble {
            s += &format!("no skin {t}\n");
        }
        s
    }
}
impl One {
    fn new(w: &Worn, n: usize, age: Option<SystemTime>, m: &Monitor, class: PCWSTR) -> Result<One> {
        let (skin, fonts) = read(&pc::folder(), &w.file).ok_or(Error::new(E_FAIL, "cannot be read"))?;
        let brush = Brush::new(fonts.as_deref())?;
        let window = unsafe {
            let me: HINSTANCE = GetModuleHandleW(None)?.into();
            let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
            let h = CreateWindowExW(ex, class, w!(""), WS_POPUP, m.x, m.y, 1, 1, None, None, Some(me), None)?;
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &BOOL(1) as *const _ as _, 4);
            id(h)
        };
        let now = Instant::now();
        Ok(One {
            worn: w.clone(),
            n,
            age,
            run: Running::new(skin),
            brush,
            window,
            k: m.scale * w.scale,
            r: Rect::default(),
            screen: m.clone(),
            next: Some(now),
            begun: now,
            again: false,
            shown: Scene::default(),
            drawn: 0,
            pressed: 0,
        })
    }
    /// Where it is, for skins that want to know.
    fn tell(&self, pc: &Pc) {
        let (r, k, m) = (self.r, self.k, &self.screen);
        let s = m.scale;
        pc.at.set([(r.x - m.x as f32) / s, (r.y - m.y as f32) / s, r.w / k, r.h / k, m.x as f32 / s, m.y as f32 / s, m.w as f32 / s, m.h as f32 / s]);
    }
    fn round(&mut self, pc: &Pc) -> Vec<Wish> {
        if std::mem::take(&mut self.again) {
            // Broken for a moment, while somebody writes it: the old one stays.
            if let Some((skin, fonts)) = read(&pc::folder(), &self.worn.file) {
                if let Ok(b) = Brush::new(fonts.as_deref()) {
                    self.brush = b;
                }
                (self.run, self.begun) = (Running::new(skin), Instant::now());
            }
        }
        self.tell(pc);
        let out = self.run.round(pc, &self.brush);
        // From when it should have been, so that a clock does not fall behind; but nothing is made up for.
        let now = Instant::now();
        self.next = self.run.every(pc).map(|ms| {
            let each = Duration::from_millis(ms as u64);
            let next = self.next.unwrap_or(now) + each;
            if next > now {
                next
            } else {
                now + each
            }
        });
        self.draw();
        out
    }
    /// Onto the screen, if it looks different.
    fn draw(&mut self) {
        let s = self.run.scene();
        if *s == self.shown && self.drawn > 0 {
            return;
        }
        let Ok((dc, size)) = self.brush.draw(s, self.k) else { return };
        self.shown = s.clone();
        let first = self.drawn == 0;
        self.drawn += 1;
        let m = &self.screen;
        if first {
            let (w, h) = (m.w as f32 - size.0 as f32, m.h as f32 - size.1 as f32);
            self.r = rect(m.x as f32 + (w.max(0.0) * self.worn.x).round(), m.y as f32 + (h.max(0.0) * self.worn.y).round(), 0.0, 0.0);
        }
        (self.r.w, self.r.h) = (size.0 as f32, size.1 as f32);
        unsafe {
            let h = hwnd(self.window);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let (to, from, size) = (POINT { x: self.r.x as i32, y: self.r.y as i32 }, POINT::default(), SIZE { cx: size.0, cy: size.1 });
            let _ = UpdateLayeredWindow(h, None, Some(&to), Some(&size), Some(dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
            if first {
                let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }
    fn go(&mut self, r: Rect) {
        (self.r.x, self.r.y) = (r.x.round(), r.y.round());
        unsafe {
            let _ = SetWindowPos(hwnd(self.window), None, self.r.x as i32, self.r.y as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
    /// It was let go here. On another screen it keeps its size until the next start.
    fn put(&mut self, screens: &[Monitor]) -> Put {
        let at = util::monitor_at(self.r.cx() as i32, self.r.cy() as i32);
        if let Some(m) = screens.iter().find(|m| m.id == at) {
            self.screen = m.clone();
        }
        let m = &self.screen;
        let share = |v: f32, free: f32| if free > 0.5 { (v / free).clamp(0.0, 1.0) } else { 0.0 };
        self.worn.x = share(self.r.x - m.x as f32, m.w as f32 - self.r.w);
        self.worn.y = share(self.r.y - m.y as f32, m.h as f32 - self.r.h);
        self.worn.screen = if m.primary { String::new() } else { m.name.clone() };
        Put { n: self.n, file: self.worn.file.clone(), screen: self.worn.screen.clone(), x: self.worn.x, y: self.worn.y }
    }
}

/// The same, small enough for a card.
pub fn small(folder: &Path, file: &str, rounds: usize) -> Option<Pixels> {
    let p = picture(folder, file, 1.0, rounds).ok()?;
    let k = (384.0 / p.w.max(1) as f32).min(216.0 / p.h.max(1) as f32);
    let to = |v: u32| ((v as f32 * k).round() as u32).max(1);
    Some(if k < 1.0 { p.shrink(to(p.w), to(p.h)) } else { p })
}
/// How a skin looks after so many rounds, for people to look at.
pub fn picture(folder: &Path, file: &str, k: f32, rounds: usize) -> Result<Pixels> {
    let (skin, fonts) = read(folder, file).ok_or(Error::new(E_FAIL, "cannot be read"))?;
    let (mut run, pc) = (Running::new(skin), Pc::default());
    let mut brush = Brush::new(fonts.as_deref())?;
    for n in 0..rounds {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(500));
        }
        run.round(&pc, &brush);
    }
    brush.draw(run.scene(), k)?;
    brush.pixels().ok_or(E_FAIL.into())
}
