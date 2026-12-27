//! The process behind the desktop: it watches what happens on the screens and decides who may move.
use crate::behind::{class, Behind, Sheets};
use crate::faces::{self, Facts, Tap};
use crate::wall::{Ask, Spec, Wall};
use skew_compose::{Bitmap, Gfx, Layer};
use skew_core::color::{self, Color, Palette};
use skew_core::config::{Clock, Config, Edge, Look, Theme, Units};
use skew_core::desktop::{pace, seen, snap, Desktop, Kind, Moment, Pace, SLIVER};
use skew_core::{i18n, profile, rect, store, Rect};
use skew_platform::image::Pixels;
use skew_platform::util::{self, hwnd, id, Monitor};
use skew_platform::{media, power, stats, wins};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const HUB: PCWSTR = w!("SkewDesktop");
const WIDGET: PCWSTR = w!("SkewWidget");
const WAKE: u32 = WM_APP + 1;
/// The settings have changed.
pub const RELOAD: u32 = WM_APP + 2;
/// Write down how things are, for tests and for whoever helps.
pub const REPORT: u32 = WM_APP + 3;
pub const QUIT: u32 = WM_APP + 4;

const MINUTE: usize = 1;
const LOOK: usize = 2;
const SAMPLE: usize = 3;
const RETRY: usize = 4;
const TRIM: usize = 5;
const WATCH: usize = 6;
const SETTLE: usize = 7;
/// A new Explorer goes on building its desktop for a while, and may put its own wallpaper over ours once more. So it is
/// looked at every second for this many seconds, and put right at most this often.
const SETTLING: (u32, u32) = (40, 8);
/// Windows come and go in bursts; looking once afterwards is enough.
const CALM: u32 = 150;
/// Free space at the edges, and what the dock takes.
const MARGIN: f32 = 20.0;
const DOCK: f32 = 76.0;

enum Msg {
    /// Explorer ended.
    Lost,
    Windows,
    Small(Arc<Pixels>),
    Track(Option<media::Track>),
    Weather(Option<skew_core::feeds::Weather>),
}
enum Ev {
    Hub(u32, usize, isize),
    Mouse(isize, u32, i32, i32),
}
thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static PUMP: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// Windows has brought the desktop to the front, and the widgets are part of it.
    static RAISED: Cell<bool> = const { Cell::new(false) };
    static REBUILT: Cell<u32> = const { Cell::new(0) };
}
#[derive(Clone)]
struct Link(Arc<Mutex<Vec<Msg>>>, isize);
impl Link {
    fn send(&self, m: Msg) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(m);
        let _ = unsafe { PostMessageW(Some(hwnd(self.1)), WAKE, WPARAM(0), LPARAM(0)) };
    }
}

struct Item {
    /// Its place in the settings.
    n: usize,
    window: isize,
    _target: DesktopWindowTarget,
    layer: Layer,
    /// In pixels, and the units of the design in a pixel.
    r: Rect,
    scale: f32,
    monitor: isize,
    taps: Vec<(Rect, Tap)>,
    /// It has to be painted once it can be seen.
    old: bool,
}
struct Drag {
    window: isize,
    from: (i32, i32),
    start: Rect,
    moved: bool,
}
struct Host {
    hub: isize,
    link: Link,
    behind: Behind,
    wall: Wall,
    sheets: Vec<Sheets>,
    cfg: Desktop,
    shell: Config,
    monitors: Vec<Monitor>,
    seen: Vec<f32>,
    paces: Vec<Pace>,
    locked: bool,
    dark_screens: bool,
    gfx: Option<Rc<Gfx>>,
    items: Vec<Item>,
    drag: Option<Drag>,
    facts: Facts,
    small: Option<Arc<Pixels>>,
    player: Option<Sender<media::Cmd>>,
    sampler: stats::Sampler,
    weather_at: Option<Instant>,
    looking: bool,
    /// How long a new desktop is still watched, and how often it may be put right.
    settling: (u32, u32),
    /// How often in vain, and why.
    tries: u32,
    trouble: String,
}

/// Another copy that runs already.
pub fn other() -> Option<HWND> {
    unsafe { FindWindowW(HUB, None).ok() }
}
pub fn tell(what: u32) -> bool {
    other().is_some_and(|h| unsafe { PostMessageW(Some(h), what, WPARAM(0), LPARAM(0)) }.is_ok())
}

/// Stay until told otherwise, or until the process `with` ends.
pub fn run(with: Option<u32>) -> Result<()> {
    unsafe {
        let _one = CreateMutexW(None, true, w!("Local\\SkewDesktop"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            tell(RELOAD);
            return Ok(());
        }
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let me: HINSTANCE = GetModuleHandleW(None)?.into();
        REBUILT.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(hub), hInstance: me, lpszClassName: HUB, ..Default::default() });
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(widget), hInstance: me, lpszClassName: WIDGET, hCursor: cursor, ..Default::default() });
        // A window that is never shown, but hears what Windows tells everybody.
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, HUB, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(me), None)?;
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        let _power = RegisterPowerSettingNotification(HANDLE(h.0), &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        let link = Link(Default::default(), id(h));
        if let Some(pid) = with {
            let to = id(h);
            util::thread("dock", move || {
                if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    WaitForSingleObject(p, INFINITE);
                }
                let _ = PostMessageW(Some(hwnd(to)), QUIT, WPARAM(0), LPARAM(0));
            });
        }
        wins::FOLLOW.store(true, std::sync::atomic::Ordering::Relaxed);
        let l = link.clone();
        wins::watch(Arc::new(move |_| l.send(Msg::Windows)));
        let l = link.clone();
        let behind = Behind::start(move || l.send(Msg::Lost))?;
        let l = link.clone();
        let wall = Wall::start(move |p| l.send(Msg::Small(p)))?;
        let mut host = Host {
            hub: id(h),
            link,
            behind,
            wall,
            sheets: vec![],
            cfg: Desktop::default(),
            shell: Config::default(),
            monitors: vec![],
            seen: vec![],
            paces: vec![],
            locked: false,
            dark_screens: false,
            gfx: None,
            items: vec![],
            drag: None,
            facts: Facts::default(),
            small: None,
            player: None,
            sampler: Default::default(),
            weather_at: None,
            looking: false,
            settling: SETTLING,
            tries: 0,
            trouble: String::new(),
        };
        host.load();
        host.minute();
        let host = Rc::new(RefCell::new(host));
        let pump = {
            let host = host.clone();
            move || {
                // Busy: whoever is at it takes care of what has just been added.
                let Ok(mut host) = host.try_borrow_mut() else { return };
                while let Some(e) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
                    host.event(e);
                }
            }
        };
        PUMP.set(Some(Rc::new(pump)));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        PUMP.set(None);
        let mut host = host.borrow_mut();
        host.wall.ask(Ask::Quit);
        let _ = host.behind.arrange(vec![]);
        host.items.drain(..).for_each(drop);
        Ok(())
    }
}
fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| q.push_back(e));
    if let Some(p) = PUMP.with_borrow(|p| p.clone()) {
        p();
    }
}
unsafe extern "system" fn hub(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            QUIT | WM_CLOSE => PostQuitMessage(0),
            WM_ENDSESSION if w.0 != 0 => PostQuitMessage(0),
            WM_POWERBROADCAST if w.0 as u32 == PBT_POWERSETTINGCHANGE => {
                let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    push(Ev::Hub(m, 1, s.Data[0] as isize));
                }
            }
            WAKE | RELOAD | REPORT | WM_TIMER | WM_DISPLAYCHANGE | WM_WTSSESSION_CHANGE => push(Ev::Hub(m, w.0, l.0)),
            WM_POWERBROADCAST => push(Ev::Hub(m, 0, 0)),
            WM_SETTINGCHANGE => push(Ev::Hub(m, w.0, 0)),
            _ if m == REBUILT.get() && m != 0 => push(Ev::Hub(m, 0, 0)),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(1)
    }
}
unsafe extern "system" fn widget(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_WINDOWPOSCHANGING if !RAISED.get() => {
                // Whoever moves it, it stays behind all others.
                let p = &mut *(l.0 as *mut WINDOWPOS);
                p.hwndInsertAfter = HWND_BOTTOM;
                p.flags &= !SWP_NOZORDER;
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED | WM_MOUSEMOVE => {
                if m == WM_MOUSEMOVE && w.0 & 1 == 0 {
                    return LRESULT(0);
                }
                let (x, y) = util::cursor();
                push(Ev::Mouse(id(h), m, x, y));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

/// Every window that hides what lies behind it, in pixels.
fn covers() -> Vec<(HWND, Rect)> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(l.0 as *mut Vec<(HWND, Rect)>);
            let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_TRANSPARENT) {
                return true.into();
            }
            if ex.contains(WS_EX_LAYERED) {
                let (mut alpha, mut how) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
                // One that hands over its own picture can have holes anywhere.
                if GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut how)).is_err() || how.contains(LWA_COLORKEY) || how.contains(LWA_ALPHA) && alpha < 250 {
                    return true.into();
                }
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if cloaked != 0 || matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                return true.into();
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_ok() && r.right > r.left && r.bottom > r.top {
                out.push((h, rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)));
            }
            true.into()
        }
    }
    let mut v: Vec<(HWND, Rect)> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize));
    }
    v
}
fn whole(m: &Monitor) -> Rect {
    rect(m.x as f32, m.y as f32, m.w as f32, m.h as f32)
}
/// Without what a taskbar or a dock keeps for itself.
fn free(m: &Monitor) -> Rect {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(HMONITOR(m.id as _), &mut i) }.as_bool() {
        return whole(m);
    }
    let w = i.rcWork;
    rect(w.left as f32, w.top as f32, (w.right - w.left) as f32, (w.bottom - w.top) as f32)
}

impl Host {
    fn timer(&self, n: usize, ms: Option<u32>) {
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(hwnd(self.hub)), n, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(hwnd(self.hub)), n);
                }
            }
        }
    }
    fn event(&mut self, e: Ev) {
        match e {
            Ev::Mouse(h, m, x, y) => self.mouse(h, m, x, y),
            Ev::Hub(WAKE, ..) => {
                let all = std::mem::take(&mut *self.link.0.lock().unwrap_or_else(|e| e.into_inner()));
                for m in all {
                    self.message(m);
                }
            }
            Ev::Hub(RELOAD, ..) => self.load(),
            Ev::Hub(REPORT, ..) => self.report(),
            Ev::Hub(WM_TIMER, n, _) => match n {
                MINUTE => self.minute(),
                LOOK => {
                    self.timer(LOOK, None);
                    self.looking = false;
                    self.look();
                }
                WATCH => self.look(),
                SETTLE => self.settle(),
                SAMPLE => self.sample(),
                RETRY => {
                    self.timer(RETRY, None);
                    self.arrange(false);
                }
                TRIM => {
                    self.timer(TRIM, None);
                    if let Some(g) = &self.gfx {
                        g.trim();
                    }
                    util::give_back();
                }
                _ => {}
            },
            Ev::Hub(WM_WTSSESSION_CHANGE, what, _) => {
                match what as u32 {
                    WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT => self.locked = true,
                    WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT => self.locked = false,
                    _ => {}
                }
                self.look();
            }
            Ev::Hub(WM_POWERBROADCAST, 1, on) => {
                self.dark_screens = on == 0;
                self.look();
            }
            Ev::Hub(WM_POWERBROADCAST, ..) => {
                self.facts.battery = power::battery();
                self.repaint(&[Kind::Battery]);
                self.look();
            }
            Ev::Hub(WM_SETTINGCHANGE, what, _) if what as u32 != SPI_SETWORKAREA.0 => self.soon(),
            // A new resolution, a new screen, a new Explorer.
            Ev::Hub(..) => {
                self.sheets.clear();
                self.settling = SETTLING;
                self.timer(RETRY, Some(400));
            }
        }
    }
    fn message(&mut self, m: Msg) {
        match m {
            Msg::Windows => self.soon(),
            Msg::Lost => {
                self.sheets.clear();
                self.tries = 0;
                self.settling = SETTLING;
                self.timer(RETRY, Some(500));
            }
            Msg::Small(p) => {
                self.small = Some(p);
                self.repaint(&Kind::ALL);
            }
            Msg::Track(t) => {
                let art = |t: &Option<media::Track>| t.as_ref().and_then(|t| t.cover.as_ref()).map(Arc::as_ptr);
                if art(&t) != art(&self.facts.track) {
                    self.facts.cover = t.as_ref().and_then(|t| t.cover.as_ref()).map(|c| {
                        let s = c.w.min(220);
                        let c = c.shrink(s, s * c.h / c.w.max(1));
                        Bitmap::new(c.w, c.h, c.bgra)
                    });
                }
                // It also tells where in the song it is, which is not shown here.
                let shown = |t: &Option<media::Track>| t.as_ref().map(|t| (t.title.clone(), t.artist.clone(), t.playing, t.can_prev, t.can_next, t.cover.as_ref().map(Arc::as_ptr)));
                let other = shown(&t) != shown(&self.facts.track);
                self.facts.track = t;
                if other {
                    self.repaint(&[Kind::Music]);
                }
            }
            Msg::Weather(w) => {
                if w.is_some() {
                    self.facts.weather = w;
                    self.repaint(&[Kind::Weather]);
                }
            }
        }
    }

    /// Read the settings again and follow them.
    fn load(&mut self) {
        let data = util::data_dir();
        let cfg = Desktop::load(&Desktop::path(&data));
        let shell = Config::load(&profile::settings(&data));
        // Those that stay as they are should not blink.
        let same = cfg.widgets == self.cfg.widgets && shell == self.shell && !self.items.is_empty();
        (self.cfg, self.shell) = (cfg, shell);
        let sys = util::system_look();
        i18n::set_language(i18n::resolve(&self.shell.general.language, sys.language));
        let f = &mut self.facts;
        f.h24 = match self.shell.general.clock {
            Clock::Auto => sys.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        };
        f.monday = self.shell.general.week_starts_monday;
        f.fahrenheit = self.shell.weather.units == Units::Fahrenheit;
        let town = self.shell.weather.town.as_ref().map_or(String::new(), |t| t.name.clone());
        if town != f.town {
            (f.town, f.weather) = (town, None);
            self.weather_at = None;
        }
        f.battery = power::battery();
        if !self.cfg.on {
            unsafe { PostQuitMessage(0) };
            return;
        }
        self.arrange(!same);
    }
    /// Windows for every screen, and what belongs into them.
    fn arrange(&mut self, widgets: bool) {
        let now = util::monitors();
        let widgets = widgets || now != self.monitors;
        let whole = now != self.monitors || self.sheets.len() != now.len() || !self.sheets.iter().all(Sheets::stand);
        self.monitors = now;
        if whole {
            let rects = self.monitors.iter().map(|m| RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h }).collect();
            match self.behind.arrange(rects) {
                Ok(s) => {
                    (self.sheets, self.tries, self.trouble) = (s, 0, String::new());
                    self.timer(SETTLE, Some(1000));
                }
                Err(e) => {
                    // Explorer is on its way. If it takes long, there may be none at all.
                    self.sheets.clear();
                    self.trouble = format!("{:08x} {}", e.code().0, e.message());
                    self.tries += 1;
                    self.timer(RETRY, Some(if self.tries < 100 { 500 } else { 30_000 }));
                }
            }
        }
        let spec = |(m, s): (&Monitor, &Sheets)| Spec {
            name: m.name.clone(),
            size: (m.w as u32, m.h as u32),
            sheets: *s,
            source: self.cfg.source(&m.name),
            fit: self.cfg.fit,
            play: self.cfg.play,
            main: m.primary,
        };
        self.wall.ask(Ask::Show(self.monitors.iter().zip(&self.sheets).map(spec).collect()));
        self.paces.clear();
        self.look();
        if !widgets {
            return;
        }
        if let Err(e) = self.place() {
            eprintln!("widgets: {e}");
        }
    }
    fn settle(&mut self) {
        let (left, mends) = &mut self.settling;
        *left = left.saturating_sub(1);
        if *left == 0 {
            self.timer(SETTLE, None);
        } else if *mends > 0 && !self.sheets.is_empty() && !self.sheets.iter().all(Sheets::stand) {
            *mends -= 1;
            self.arrange(false);
        }
    }
    /// Look at the screens in a moment.
    fn soon(&mut self) {
        if !self.looking {
            self.looking = true;
            self.timer(LOOK, Some(CALM));
        }
    }
    fn look(&mut self) {
        let windows: Vec<_> = covers().into_iter().map(|w| w.1).collect();
        let front = wins::foreground();
        let fullscreen = wins::game_running() || front != 0 && !matches!(class(hwnd(front)).as_str(), "Progman" | "WorkerW") && wins::fullscreen(front).is_some();
        let battery = power::battery();
        let sys = util::system_look();
        let m = Moment {
            seen: 1.0,
            fullscreen,
            away: self.locked || self.dark_screens,
            battery: battery.is_some_and(|b| !b.plugged),
            saver: battery.is_some_and(|b| b.saver),
            calm: !sys.animations || unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0,
        };
        self.seen = self.monitors.iter().map(|s| if m.away || fullscreen { 0.0 } else { seen(free(s), &windows) }).collect();
        // Not every end of a window is told, such as when its program is killed. So look again while one is in the way.
        self.timer(WATCH, (!m.away && self.seen.iter().any(|s| *s < SLIVER)).then_some(2000));
        let paces: Vec<_> = self.monitors.iter().zip(&self.seen).map(|(_, s)| pace(Moment { seen: if fullscreen { 0.0 } else { *s }, ..m }, self.cfg.play.on_battery)).collect();
        for (i, p) in paces.iter().enumerate() {
            if self.paces.get(i) != Some(p) {
                self.wall.ask(Ask::Pace(self.monitors[i].name.clone(), *p));
            }
        }
        self.paces = paces;
        self.level();
        let old: Vec<_> = self.items.iter().filter(|i| i.old).map(|i| i.window).collect();
        for w in old {
            self.paint(w);
        }
        self.sampling();
        self.fetch();
    }

    // Widgets.

    fn screen_of(&self, name: &str) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.name == name).or_else(|| self.monitors.iter().find(|m| m.primary)).or(self.monitors.first())
    }
    /// Where widgets may lie, in units of the design from the corner of the screen.
    fn room(&self, m: &Monitor) -> Rect {
        let k = m.scale;
        let mut r = free(m);
        // The dock may lie over the free part, so its strip is left alone in any case.
        let (dock, all) = (DOCK * k, whole(m));
        match self.shell.bar.edge {
            Edge::Bottom => r.h = r.bottom().min(all.bottom() - dock) - r.y,
            Edge::Top => {
                let y = r.y.max(all.y + dock);
                r = rect(r.x, y, r.w, r.bottom() - y);
            }
        }
        r.offset(-all.x, -all.y).scale(1.0 / k).inset(MARGIN, MARGIN)
    }
    fn place(&mut self) -> Result<()> {
        for i in self.items.drain(..) {
            unsafe {
                let _ = DestroyWindow(hwnd(i.window));
            }
        }
        if self.cfg.widgets.is_empty() {
            self.gfx = None;
            return Ok(());
        }
        let gfx = match &self.gfx {
            Some(g) => g.clone(),
            None => Gfx::new()?,
        };
        gfx.shared.set_family(&self.shell.look.font);
        gfx.shared.set_locale(i18n::tag());
        self.gfx = Some(gfx.clone());
        let me: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
        for (n, w) in self.cfg.widgets.iter().enumerate() {
            let Some(m) = self.screen_of(&w.screen) else { continue };
            let k = m.scale;
            let r = w.place(self.room(m)).scale(k).offset(m.x as f32, m.y as f32);
            unsafe {
                let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
                let h = CreateWindowExW(ex, WIDGET, w!(""), WS_POPUP, r.x.round() as i32, r.y.round() as i32, r.w.ceil() as i32, r.h.ceil() as i32, None, None, Some(me), None)?;
                // The wish of whoever wants to see the desktop does not reach it.
                let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &BOOL(1) as *const _ as _, 4);
                let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
                let layer = gfx.layer()?;
                target.SetRoot(&layer.visual)?;
                self.items.push(Item { n, window: id(h), _target: target, layer, r, scale: k * w.scale, monitor: m.id, taps: vec![], old: true });
            }
        }
        let has = |k| self.cfg.widgets.iter().any(|w| w.kind == k);
        if has(Kind::Music) && self.player.is_none() {
            let l = self.link.clone();
            self.player = Some(media::start(Arc::new(move |t| l.send(Msg::Track(t))), Arc::new(|_| {})));
        }
        self.read_todos();
        let all: Vec<_> = self.items.iter().map(|i| i.window).collect();
        for w in all {
            self.paint(w);
            unsafe {
                let _ = SetWindowPos(hwnd(w), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
        self.level();
        self.sampling();
        self.fetch();
        Ok(())
    }
    /// Colours for a place on the screen: light letters where the wallpaper is dark.
    fn palette(&self, i: &Item) -> Palette {
        let look = &self.shell.look;
        let sys = util::system_look();
        let main = self.monitors.iter().find(|m| m.id == i.monitor).filter(|m| m.primary);
        let small = self.small.as_ref().filter(|_| main.is_some());
        let accent = match look.accent.as_str() {
            "windows" => sys.accent.map(|c| color::readable(color::rgb(c))),
            "" => small.and_then(|s| color::accent(&s.rgba())).map(|c| color::readable(color::vivid(c))),
            c => Color::parse(c),
        };
        let accent = accent.or_else(|| Color::parse(Look::OWN)).unwrap_or(Color::WHITE);
        let dark = match (self.cfg.widgets.get(i.n).is_some_and(|w| w.plate), look.theme) {
            (true, Theme::Dark) => true,
            (true, Theme::Light) => false,
            (true, Theme::Auto) => sys.dark,
            (false, _) => match (small, main) {
                (Some(s), Some(m)) => {
                    let r = i.r.offset(-m.x as f32, -m.y as f32).scale(s.w as f32 / m.w as f32);
                    let (x0, x1) = ((r.x.max(0.0) as u32).min(s.w - 1), (r.right().max(1.0) as u32).min(s.w));
                    let (y0, y1) = ((r.y.max(0.0) as u32).min(s.h - 1), (r.bottom().max(1.0) as u32).min(s.h));
                    let (mut sum, mut n) = (0.0, 0.0);
                    for y in y0..y1 {
                        for p in s.bgra[((y * s.w + x0) * 4) as usize..((y * s.w + x1.max(x0)) * 4) as usize].as_chunks::<4>().0 {
                            sum += (p[2] as f32 * 0.3 + p[1] as f32 * 0.59 + p[0] as f32 * 0.11) / 255.0;
                            n += 1.0;
                        }
                    }
                    n == 0.0 || sum / n < 0.62
                }
                _ => true,
            },
        };
        Palette::new(dark, accent, (look.tint + 0.1).min(0.85))
    }
    fn paint(&mut self, window: isize) {
        let Some(n) = self.items.iter().position(|i| i.window == window) else { return };
        // Nobody sees it, so it waits.
        let seen = self.monitors.iter().position(|m| m.id == self.items[n].monitor).and_then(|i| self.seen.get(i)).is_none_or(|s| *s > 0.0);
        if !seen {
            self.items[n].old = true;
            return;
        }
        self.facts.now = util::local_now();
        let c = self.palette(&self.items[n]);
        let i = &self.items[n];
        let Some(w) = self.cfg.widgets.get(i.n) else { return };
        let (sw, sh) = w.kind.size();
        let mut taps = vec![];
        let ok = i.layer.paint(sw, sh, i.scale, |p| taps = faces::draw(p, w.kind, w.plate, c, &self.facts));
        if ok.is_err() && self.gfx.as_ref().is_some_and(|g| g.recover()) {
            self.items.iter_mut().for_each(|i| i.old = true);
            self.timer(LOOK, Some(CALM));
            return;
        }
        let i = &mut self.items[n];
        (i.taps, i.old) = (taps, false);
        self.timer(TRIM, Some(4000));
    }
    fn repaint(&mut self, kinds: &[Kind]) {
        let which: Vec<_> = self.items.iter().filter(|i| self.cfg.widgets.get(i.n).is_some_and(|w| kinds.contains(&w.kind))).map(|i| i.window).collect();
        for w in which {
            self.paint(w);
        }
    }
    /// Behind all other windows, except while Windows has the desktop itself in front of them.
    fn level(&mut self) {
        let Some(first) = self.items.first().map(|i| i.window) else { return };
        let mut up = false;
        unsafe {
            let mut at = GetTopWindow(None).ok();
            while let Some(h) = at {
                if id(h) == first {
                    break;
                }
                if IsWindowVisible(h).as_bool() && matches!(class(h).as_str(), "Progman" | "WorkerW") {
                    up = true;
                    break;
                }
                at = GetWindow(h, GW_HWNDNEXT).ok();
            }
            // In front of it now, they no longer tell; the window that has the keyboard does.
            if RAISED.get() && !up {
                up = matches!(class(hwnd(wins::foreground())).as_str(), "Progman" | "WorkerW");
            }
            if up == RAISED.get() {
                return;
            }
            RAISED.set(up);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            for i in &self.items {
                if up {
                    let _ = SetWindowPos(hwnd(i.window), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                } else {
                    RAISED.set(true);
                    let _ = SetWindowPos(hwnd(i.window), Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                    RAISED.set(false);
                    let _ = SetWindowPos(hwnd(i.window), Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
                }
            }
        }
    }
    fn mouse(&mut self, h: isize, m: u32, x: i32, y: i32) {
        let Some(n) = self.items.iter().position(|i| i.window == h) else { return };
        match m {
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(hwnd(h)) };
                self.drag = Some(Drag { window: h, from: (x, y), start: self.items[n].r, moved: false });
            }
            WM_MOUSEMOVE => {
                let locked = self.cfg.locked;
                let Some(d) = self.drag.as_mut().filter(|d| d.window == h && !locked) else { return };
                let (dx, dy) = ((x - d.from.0) as f32, (y - d.from.1) as f32);
                d.moved |= dx.hypot(dy) > 5.0;
                if d.moved {
                    let r = d.start.offset(dx, dy);
                    self.go(n, r);
                }
            }
            WM_LBUTTONUP => {
                let d = self.drag.take();
                let _ = unsafe { ReleaseCapture() };
                match d {
                    Some(d) if d.moved => self.drop(n),
                    Some(_) => {
                        let i = &self.items[n];
                        let (px, py) = ((x as f32 - i.r.x) / i.scale, (y as f32 - i.r.y) / i.scale);
                        let hit = i.taps.iter().find(|t| t.0.contains(px, py)).map(|t| t.1);
                        if let (Some(t), Some(p)) = (hit, &self.player) {
                            let _ = p.send(match t {
                                Tap::Previous => media::Cmd::Prev,
                                Tap::Toggle => media::Cmd::Toggle,
                                Tap::Next => media::Cmd::Next,
                            });
                        }
                    }
                    None => {}
                }
            }
            WM_CAPTURECHANGED => {
                if let Some(d) = self.drag.take().filter(|d| d.moved) {
                    self.go(n, d.start);
                }
            }
            WM_RBUTTONUP => crate::open_studio(&["widgets"]),
            _ => {}
        }
    }
    fn go(&mut self, n: usize, r: Rect) {
        let i = &mut self.items[n];
        i.r = r;
        unsafe {
            let _ = SetWindowPos(hwnd(i.window), None, r.x.round() as i32, r.y.round() as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
        }
    }
    /// It was let go: line it up and remember the place, on the screen it is on now.
    fn drop(&mut self, n: usize) {
        let r = self.items[n].r;
        let at = util::monitor_at(r.cx() as i32, r.cy() as i32);
        let Some(m) = self.monitors.iter().find(|m| m.id == at).cloned() else { return };
        let room = self.room(&m);
        let own = |r: Rect| r.offset(-m.x as f32, -m.y as f32).scale(1.0 / m.scale);
        let others: Vec<_> = self.items.iter().enumerate().filter(|(j, i)| *j != n && i.monitor == m.id).map(|(_, i)| own(i.r)).collect();
        let same = self.items[n].monitor == m.id;
        let index = self.items[n].n;
        // Someone may have changed other settings since.
        let path = Desktop::path(&util::data_dir());
        let mut cfg = Desktop::load(&path);
        let (Some(w), Some(old)) = (cfg.widgets.get_mut(index), self.cfg.widgets.get(index)) else { return self.load() };
        if w.kind != old.kind {
            return self.load();
        }
        let (sw, sh) = (w.kind.size().0 * w.scale, w.kind.size().1 * w.scale);
        let mine = own(r);
        let to = snap(rect(mine.x, mine.y, sw, sh), &others, room, 12.0);
        w.put(to, room);
        w.screen = if m.primary { String::new() } else { m.name.clone() };
        let _ = cfg.save(&path);
        self.cfg = cfg;
        if same {
            self.go(n, to.scale(m.scale).offset(m.x as f32, m.y as f32));
            self.paint(self.items[n].window);
        } else {
            // Another screen can have another scale.
            let _ = self.place();
        }
    }

    // What they show.

    fn minute(&mut self) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 60_000) as u32;
        self.timer(MINUTE, Some(60_000 - ms + 30));
        self.facts.battery = power::battery();
        self.read_todos();
        self.repaint(&[Kind::Clock, Kind::Dial, Kind::Dots, Kind::Calendar, Kind::Year, Kind::Todo, Kind::Battery]);
        if !self.sheets.is_empty() && !self.sheets.iter().all(Sheets::stand) {
            self.arrange(true);
        }
        self.look();
    }
    fn read_todos(&mut self) {
        if self.cfg.widgets.iter().any(|w| w.kind == Kind::Todo) {
            // The dock writes it, so a moment of trouble must not move it out of the way.
            let text = store::read(&util::data_dir().join("todos.json")).unwrap_or_default();
            if let Some(v) = crate::todos(&text) {
                self.facts.todos = v;
            }
        }
    }
    fn watched(&self) -> bool {
        self.seen.iter().any(|s| *s > 0.0)
    }
    fn sampling(&mut self) {
        let on = self.watched() && self.cfg.widgets.iter().any(|w| w.kind == Kind::System);
        self.timer(SAMPLE, on.then_some(3000));
    }
    fn sample(&mut self) {
        let s = self.sampler.sample(true, false);
        self.facts.stats = s;
        self.repaint(&[Kind::System]);
    }
    fn fetch(&mut self) {
        let due = self.weather_at.is_none_or(|t| t.elapsed() > Duration::from_secs(1800));
        let Some(t) = self.shell.weather.town.as_ref().filter(|_| due) else { return };
        if !self.watched() || !self.cfg.widgets.iter().any(|w| w.kind == Kind::Weather) {
            return;
        }
        self.weather_at = Some(Instant::now());
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
            t.lat, t.lon
        );
        let l = self.link.clone();
        util::thread("weather", move || l.send(Msg::Weather(skew_platform::web::get(&url).ok().and_then(|j| skew_core::feeds::weather(&j)))));
    }
    fn report(&self) {
        let mut s = format!("pid {}\nraised {}\nstands {}\ntrouble {}\n", std::process::id(), RAISED.get(), !self.sheets.is_empty() && self.sheets.iter().all(Sheets::stand), self.trouble);
        for (i, m) in self.monitors.iter().enumerate() {
            s += &format!("screen {} {}x{} at {},{} scale {} seen {:.2}\n", m.name, m.w, m.h, m.x, m.y, m.scale, self.seen.get(i).unwrap_or(&-1.0));
        }
        for (h, r) in covers() {
            s += &format!("window {} {:.0}x{:.0} at {:.0},{:.0}\n", class(h), r.w, r.h, r.x, r.y);
        }
        for t in self.wall.told() {
            s += &format!("wall {} pace {} frames {} asleep {} what {} error {}\n", t.name, t.pace, t.frames, t.asleep, t.what, if t.error.is_empty() { "none" } else { &t.error });
        }
        for i in &self.items {
            let kind = self.cfg.widgets.get(i.n).map(|w| w.kind);
            s += &format!("widget {kind:?} at {:.0},{:.0} size {:.0}x{:.0} old {}\n", i.r.x, i.r.y, i.r.w, i.r.h, i.old);
        }
        let to = util::data_dir().join("desktop-report.txt");
        let _ = store::write_atomic(&to, s.as_bytes());
    }
}
