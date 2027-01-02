//! The process behind the desktop: it watches what happens on the screens and decides who may move.
use crate::behind::{class, Behind, Sheets};
use crate::cores::Cores;
use crate::faces::{self, Facts, Focus, Habits, Switch, Tap, TRAFFIC};
use crate::far;
use crate::guest::Guest;
use crate::skins::{Skins, WHEEL_DOWN, WHEEL_UP};
use crate::wall::{Ask, Spec, Wall};
use skew_compose::{Bitmap, Gfx, Layer};
use skew_core::color::{self, Color, Palette};
use skew_core::config::{Clock, Config, Edge, Units};
use skew_core::date::Date;
use skew_core::desktop::{pace, seen, snap, Desktop, Fit, Kind, Moment, Pace, Play, Source, SLIVER};
use skew_core::lyrics::{self, Line};
use skew_core::zones::cities;
use skew_core::{i18n, profile, rect, store, Rect};
use skew_platform::clipboard::{self, Clip};
use skew_platform::image::Pixels;
use skew_platform::util::{self, hwnd, id, Monitor};
use skew_platform::{audio, media, net, power, stats, wallpaper, wins};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::System::DataExchange::RemoveClipboardFormatListener;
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
/// The next one of the wallpapers that take turns.
pub const NEXT: u32 = WM_APP + 5;

const MINUTE: usize = 1;
const LOOK: usize = 2;
const SAMPLE: usize = 3;
const RETRY: usize = 4;
const TRIM: usize = 5;
const WATCH: usize = 6;
const SETTLE: usize = 7;
/// The focus timer.
const SECOND: usize = 8;
/// The next line of a song.
const LINE: usize = 9;
/// The next second of the stopwatch.
const TICK: usize = 10;
/// Long enough to see which colour was copied.
const TAKEN: usize = 11;
/// The next skin.
const SKINS: usize = 12;
/// What another program draws, see `guest`.
const GUEST: usize = 13;
/// A new Explorer goes on building its desktop for a while, and may put its own wallpaper over ours once more. So it is
/// looked at every second for this many seconds, and built anew at most this often.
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
    /// The small picture of what we show on a screen.
    Small(String, Arc<Pixels>),
    /// The same for a screen with the wallpaper of Windows, and which one that is.
    Behind(String, String, Arc<Pixels>),
    /// All of those have been looked at.
    Peeked,
    Track(Option<media::Track>),
    Weather(Option<skew_core::feeds::Weather>),
    Sound(audio::Sound),
    Levels([f32; audio::BANDS]),
    Photo(String, Option<Pixels>),
    Code(Vec<(Date, u8, u32)>),
    Words(Song, Vec<Line>),
    Folder(String, Changed, Vec<(String, Option<Pixels>)>),
    /// All folders have been looked into.
    Looked,
    Copied(String),
    Net(net::Net),
    Apps(String, Vec<far::Found>),
    Rates(String, Option<Vec<skew_core::feeds::Rate>>),
    Machine(far::Machine),
}
/// When something last changed there, if that can be told.
type Changed = Option<std::time::SystemTime>;
/// Name, artist, seconds, and whether the network may be asked for its words.
type Song = (String, String, i64, bool);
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
    /// A record that goes round.
    spins: bool,
}
/// These show the weather.
const SKY: [Kind; 4] = [Kind::Weather, Kind::Hours, Kind::Day, Kind::Air];
/// These show how busy the computer is.
const BUSY: [Kind; 6] = [Kind::System, Kind::Rings, Kind::Cores, Kind::Network, Kind::Disks, Kind::Programs];
/// These change with the clock or with what the dock writes down.
const CLOCKS: [Kind; 29] = [
    Kind::Clock,
    Kind::Dial,
    Kind::Dots,
    Kind::Calendar,
    Kind::Year,
    Kind::Todo,
    Kind::Battery,
    Kind::Hands,
    Kind::Tall,
    Kind::Binary,
    Kind::Week,
    Kind::Gone,
    Kind::Sky,
    Kind::Hours,
    Kind::Until,
    Kind::Habit,
    Kind::Agenda,
    Kind::Screen,
    Kind::Code,
    Kind::Flip,
    Kind::World,
    Kind::Machine,
    Kind::Words,
    Kind::Quote,
    Kind::Day,
    Kind::Moon,
    Kind::Charge,
    Kind::Round,
    Kind::Date,
];
const MUSIC: [Kind; 4] = [Kind::Music, Kind::Record, Kind::Levels, Kind::Lyrics];
const SOUND: [Kind; 4] = [Kind::Volume, Kind::Mixer, Kind::Outputs, Kind::Switches];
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
    /// Which programs have a window, for those the wallpaper makes room for.
    open: wins::Lister,
    locked: bool,
    dark_screens: bool,
    gfx: Option<Rc<Gfx>>,
    items: Vec<Item>,
    drag: Option<Drag>,
    skins: Skins,
    guest: Guest,
    /// The main screen can be seen, and something may move on it.
    lively: bool,
    facts: Facts,
    /// What lies behind the widgets of a screen, small, by the name Windows has for it.
    small: HashMap<String, Arc<Pixels>>,
    /// Which wallpaper of Windows that was, on screens that show it.
    marks: HashMap<String, String>,
    /// Somebody looks at them right now, and has to do so once more.
    peeking: (bool, bool),
    /// The colour of what lies on the main screen.
    found: Option<Color>,
    player: Option<Sender<media::Cmd>>,
    mixer: Option<Sender<audio::Cmd>>,
    /// The list of programs is kept fresh.
    watches: bool,
    /// The app whose music is listened to.
    listens: Option<String>,
    /// A volume that is being pulled: the widget, the bar, the program.
    pull: Option<(isize, Rect, Option<usize>)>,
    focus_end: Option<Instant>,
    cores: Cores,
    code_at: Option<Instant>,
    /// The song whose words were asked for.
    song: Option<Song>,
    /// When something last changed in a folder that is shown.
    folders: HashMap<String, Changed>,
    /// Somebody looks into them right now, and has to do so once more.
    opening: bool,
    again: bool,
    /// What the shown apps were looked up for: what each widget says, and the pins of the dock.
    apps_of: (Vec<String>, Option<Vec<String>>),
    /// What the shown rates were asked for, and when it is time to ask again.
    rates_of: (Vec<String>, Option<Instant>),
    net: Option<Sender<net::Cmd>>,
    /// What lies on every screen that has nothing of its own, and what that followed from.
    now: String,
    turn: Option<(i64, bool, i64)>,
    skipped: i64,
    sampler: stats::Sampler,
    weather_at: Option<Instant>,
    looking: bool,
    /// How long a new desktop is still watched, and how often it may be put right.
    settling: (u32, u32),
    /// How often in vain, and why.
    tries: u32,
    trouble: String,
    /// What took longer than it should, for the report.
    slow: VecDeque<String>,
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
        let wall = Wall::start(move |name, p| l.send(Msg::Small(name, p)))?;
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
            open: wins::Lister::default(),
            locked: false,
            dark_screens: false,
            gfx: None,
            items: vec![],
            drag: None,
            skins: Skins::default(),
            guest: Guest::default(),
            lively: false,
            facts: Facts::default(),
            small: HashMap::new(),
            marks: HashMap::new(),
            peeking: (false, false),
            found: None,
            player: None,
            mixer: None,
            watches: false,
            listens: None,
            pull: None,
            focus_end: None,
            cores: Cores::default(),
            code_at: None,
            song: None,
            folders: HashMap::new(),
            opening: false,
            again: false,
            apps_of: Default::default(),
            rates_of: Default::default(),
            net: None,
            now: String::new(),
            turn: None,
            skipped: 0,
            sampler: Default::default(),
            weather_at: None,
            looking: false,
            settling: SETTLING,
            slow: Default::default(),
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
        host.guest.stop();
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
            WAKE | RELOAD | REPORT | NEXT | WM_TIMER | WM_CLIPBOARDUPDATE | WM_DISPLAYCHANGE | WM_WTSSESSION_CHANGE => push(Ev::Hub(m, w.0, l.0)),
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
                match skew_platform::alone::lowest(h) {
                    Some(after) => {
                        p.hwndInsertAfter = after;
                        p.flags &= !SWP_NOZORDER;
                    }
                    None => p.flags |= SWP_NOZORDER,
                }
            }
            WM_MOUSEWHEEL => {
                let (x, y) = util::cursor();
                push(Ev::Mouse(id(h), if (w.0 >> 16) as i16 > 0 { WHEEL_UP } else { WHEEL_DOWN }, x, y));
                return LRESULT(0);
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_CAPTURECHANGED | WM_MOUSEMOVE => {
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
            if cloaked != 0 || matches!(class(h).as_str(), "Progman" | "WorkerW" | "SkewGround" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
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
    fn late(&mut self, since: Instant, what: impl FnOnce() -> String) {
        let ms = since.elapsed().as_millis();
        if ms >= 500 {
            let what = what();
            self.slow.push_back(format!("{ms} ms at {} {what}", util::local_now().rem_euclid(3600)));
            if self.slow.len() > 20 {
                self.slow.pop_front();
            }
        }
    }
    fn event(&mut self, e: Ev) {
        let since = Instant::now();
        let name = match &e {
            Ev::Hub(m, w, _) => (*m, *w),
            Ev::Mouse(_, m, ..) => (*m, 0),
        };
        self.handle(e);
        self.late(since, || format!("message {:x} {:x}", name.0, name.1));
    }
    fn handle(&mut self, e: Ev) {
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
            Ev::Hub(NEXT, ..) => {
                self.skipped += 1;
                self.turn();
            }
            Ev::Hub(WM_TIMER, n, _) => match n {
                MINUTE => self.minute(),
                LOOK => {
                    self.timer(LOOK, None);
                    self.looking = false;
                    self.look();
                }
                WATCH => self.look(),
                SETTLE => self.settle(),
                SECOND => self.second(),
                TICK => self.tick(),
                SKINS => {
                    self.skins.tick();
                    self.pulse();
                }
                GUEST => {
                    let was = self.guest.covers();
                    self.guest();
                    if was != self.guest.covers() {
                        self.look();
                    }
                }
                TAKEN => {
                    self.timer(TAKEN, None);
                    self.facts.taken = None;
                    self.repaint(&[Kind::Colours]);
                }
                LINE => {
                    self.repaint(&[Kind::Lyrics]);
                    self.sing();
                }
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
                self.repaint(&[Kind::Battery, Kind::Charge]);
                self.look();
            }
            Ev::Hub(WM_CLIPBOARDUPDATE, ..) => self.copied(),
            Ev::Hub(WM_SETTINGCHANGE, what, _) if what as u32 != SPI_SETWORKAREA.0 => {
                if what as u32 == SPI_SETDESKWALLPAPER.0 {
                    self.peek();
                }
                self.soon();
            }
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
            Msg::Small(name, p) => {
                // It may have been on its way when something else was chosen.
                if self.source(&name) != Source::Windows {
                    self.small.insert(name, p);
                    self.colour();
                    self.repaint(&Kind::ALL);
                }
            }
            Msg::Behind(name, mark, p) => {
                if self.source(&name) == Source::Windows {
                    self.small.insert(name.clone(), p);
                    self.marks.insert(name, mark);
                    self.colour();
                    self.repaint(&Kind::ALL);
                }
            }
            Msg::Peeked => {
                if std::mem::take(&mut self.peeking).1 {
                    self.peek();
                }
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
                    self.repaint(&[Kind::Music, Kind::Record, Kind::Lyrics]);
                    self.music();
                } else {
                    // Somebody may have jumped to another place in the song.
                    self.repaint(&[Kind::Lyrics]);
                    self.sing();
                }
            }
            Msg::Weather(w) => {
                if w.is_some() {
                    self.facts.weather = w;
                    self.repaint(&SKY);
                }
            }
            Msg::Sound(s) => {
                self.facts.sound = s;
                self.repaint(&SOUND);
            }
            Msg::Levels(l) => {
                if self.listens.is_some() {
                    self.facts.levels = l;
                    self.repaint(&[Kind::Levels]);
                }
            }
            Msg::Photo(path, p) => {
                self.facts.photos.insert(path, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                self.repaint(&[Kind::Photo]);
            }
            Msg::Words(song, v) => {
                if self.song.as_ref() == Some(&song) {
                    self.facts.words = v;
                    self.repaint(&[Kind::Lyrics]);
                    self.sing();
                }
            }
            Msg::Folder(path, at, v) => {
                self.folders.insert(path.clone(), at);
                let v = v.into_iter().map(|(f, p)| (f, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))).collect();
                self.facts.folders.insert(path, v);
                self.repaint(&[Kind::Folder]);
            }
            Msg::Looked => {
                self.opening = false;
                if std::mem::take(&mut self.again) {
                    self.folders();
                }
            }
            Msg::Copied(t) => {
                let c = &mut self.facts.clips;
                c.retain(|o| *o != t);
                c.insert(0, t);
                c.truncate(faces::CLIPS);
                self.repaint(&[Kind::Clips]);
            }
            Msg::Net(n) => {
                self.facts.radios = (n.wifi, n.bluetooth);
                self.repaint(&[Kind::Switches]);
            }
            Msg::Apps(text, v) => {
                let v = v.into_iter().map(|(id, name, p)| (id, name, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))).collect();
                self.facts.apps.insert(text, v);
                self.repaint(&[Kind::Apps]);
            }
            Msg::Rates(text, v) => {
                if !self.rates_of.0.contains(&text) {
                    return;
                }
                if v.is_none() {
                    // Not again at once, and what was known before is better than nothing.
                    self.rates_of.1 = Some(Instant::now() + Duration::from_secs(600));
                }
                if v.is_some() || !matches!(self.facts.rates.get(&text), Some(Some(_))) {
                    self.facts.rates.insert(text, v);
                    self.repaint(&[Kind::Rates]);
                }
            }
            Msg::Machine(m) => {
                self.facts.machine = m;
                self.repaint(&[Kind::Machine]);
            }
            Msg::Code(v) => {
                if !v.is_empty() {
                    self.facts.code = v;
                    self.repaint(&[Kind::Code]);
                }
            }
        }
    }

    /// Read the settings again and follow them.
    fn load(&mut self) {
        let data = util::data_dir();
        let cfg = Desktop::load(&Desktop::path(&data));
        let shell = Config::load(&profile::settings(&data));
        skew_platform::image::MONO.store(shell.look.dark_icons, std::sync::atomic::Ordering::Relaxed);
        // Those that stay as they are should not blink.
        let lies = |c: &Desktop| c.widgets.iter().map(|w| (w.kind, w.screen.clone(), [w.x, w.y, w.scale].map(f32::to_bits))).collect::<Vec<_>>();
        let same = lies(&cfg) == lies(&self.cfg) && shell == self.shell && !self.items.is_empty();
        // What they say can be another matter.
        let said = same && cfg.widgets != self.cfg.widgets;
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
        f.name = self.shell.general.name.clone();
        f.fahrenheit = self.shell.weather.units == Units::Fahrenheit;
        let town = self.shell.weather.town.as_ref().map_or(String::new(), |t| t.name.clone());
        if town != f.town {
            (f.town, f.weather) = (town, None);
            self.weather_at = None;
        }
        f.place = self.shell.weather.town.as_ref().map(|t| (t.lat, t.lon));
        if f.github != self.shell.feeds.github {
            (f.github, f.code) = (self.shell.feeds.github.clone(), vec![]);
            self.code_at = None;
        }
        f.battery = power::battery();
        if !self.cfg.on {
            unsafe { PostQuitMessage(0) };
            return;
        }
        self.guest.forgive();
        self.turn = None;
        self.whose();
        self.arrange(!same);
        self.wear();
        if said {
            self.photos();
            self.apps();
            self.fetch();
            self.read();
            self.repaint(&Kind::ALL);
        }
    }
    /// Find out what belongs on the screens now. `true` when that is something else than before.
    fn whose(&mut self) -> bool {
        let minute = util::local_now().div_euclid(60);
        let every = self.cfg.turns.every as i64;
        let key = (if every > 0 { minute.div_euclid(every) } else { 0 }, util::system_look().dark, self.skipped);
        if self.turn == Some(key) {
            return false;
        }
        self.turn = Some(key);
        let there = |f: &str| f.is_empty() || f.starts_with("scene:") || std::path::Path::new(f).exists();
        let now = self.cfg.current(minute, key.2, key.1, there).to_string();
        let other = now != self.now;
        self.now = now;
        other
    }
    fn turn(&mut self) {
        if self.whose() && !self.sheets.is_empty() {
            self.arrange(false);
        }
    }
    /// Windows for every screen, and what belongs into them.
    fn arrange(&mut self, widgets: bool) {
        let now = util::monitors();
        let widgets = widgets || now != self.monitors;
        let whole = now != self.monitors || self.sheets.len() != now.len() || !self.sheets.iter().all(Sheets::stand);
        self.monitors = now;
        if whole {
            let since = Instant::now();
            // Its window hangs in one of those that go now.
            self.guest.stop();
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
            let trouble = self.trouble.clone();
            self.late(since, || format!("windows, step {} {trouble}", crate::behind::STEP.load(Relaxed)));
        }
        let spec = |(m, s): (&Monitor, &Sheets)| Spec {
            name: m.name.clone(),
            size: (m.w as u32, m.h as u32),
            sheets: *s,
            source: self.source(&m.name),
            fit: self.cfg.fit,
            play: self.cfg.play,
            sound: self.cfg.sound,
            main: m.primary,
        };
        self.wall.ask(Ask::Show(self.monitors.iter().zip(&self.sheets).map(spec).collect()));
        self.paces.clear();
        self.facts.screens = far::screens(&self.monitors);
        self.colour();
        self.peek();
        self.look();
        if !widgets {
            return;
        }
        if let Err(e) = self.place() {
            eprintln!("widgets: {e}");
        }
        self.wear();
    }
    fn wear(&mut self) {
        self.skins.wear(&self.cfg.skins, &self.monitors, WIDGET);
        self.pulse();
    }
    fn guest(&mut self) {
        let main = self.monitors.iter().position(|m| m.primary).and_then(|i| self.sheets.get(i));
        let next = self.guest.turn(main.filter(|_| self.cfg.song).map(|s| s.guest), self.lively);
        self.timer(GUEST, next);
    }
    /// Skins go on while somebody can see them.
    fn pulse(&self) {
        self.timer(SKINS, self.skins.wait().filter(|_| self.watched()));
    }
    /// What belongs on a screen.
    fn source(&self, screen: &str) -> Source {
        Source::parse(self.cfg.screens.get(screen).unwrap_or(&self.now))
    }
    /// Take the colours from what lies on the main screen now. Until that is known the ones before it stay.
    fn colour(&mut self) {
        let main = self.monitors.iter().find(|m| m.primary).and_then(|m| self.small.get(&m.name)).map(|s| s.rgba());
        if let Some(p) = main {
            self.found = Some(color::theme(&p));
            self.facts.swatches = color::swatches(&p, faces::SWATCHES);
        }
    }
    /// Look at the wallpaper of Windows where that is shown, if it is another one than before. Large pictures take a
    /// moment to read, so another thread does it.
    fn peek(&mut self) {
        let shown: Vec<_> = self.monitors.iter().filter(|m| self.source(&m.name) == Source::Windows).cloned().collect();
        self.marks.retain(|n, _| shown.iter().any(|m| m.name == *n));
        if shown.is_empty() || self.cfg.widgets.is_empty() {
            return;
        }
        if self.peeking.0 {
            self.peeking.1 = true;
            return;
        }
        self.peeking.0 = true;
        let (l, marks) = (self.link.clone(), self.marks.clone());
        util::thread("behind", move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            for m in shown {
                let p = wallpaper::current(m.x + m.w / 2, m.y + m.h / 2);
                let mark = wallpaper::mark(&p);
                if marks.get(&m.name) != Some(&mark) {
                    let h = (320 * m.h / m.w.max(1)).max(1) as u32;
                    l.send(Msg::Behind(m.name, mark, Arc::new(wallpaper::pixels(&p, 320, h))));
                }
            }
            l.send(Msg::Peeked);
        });
    }
    /// Nothing lies over the sheets, or no longer does.
    fn stands(&self) -> bool {
        // Not `all`, which would leave the screens after the first broken one as they are.
        self.sheets.iter().filter(|s| !s.stand() && !s.mend()).count() == 0
    }
    fn settle(&mut self) {
        self.settling.0 = self.settling.0.saturating_sub(1);
        if self.settling.0 == 0 {
            self.timer(SETTLE, None);
        } else if !self.stands() && self.settling.1 > 0 {
            self.settling.1 -= 1;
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
        let fullscreen = wins::game_running() || front != 0 && !matches!(class(hwnd(front)).as_str(), "Progman" | "WorkerW" | "SkewGround") && wins::fullscreen(front).is_some();
        let battery = power::battery();
        let sys = util::system_look();
        let app = !self.cfg.rests.is_empty() && self.open.list().iter().any(|w| self.cfg.rests.iter().any(|r| r.is(&w.exe)));
        let m = Moment {
            seen: 1.0,
            fullscreen,
            app,
            away: self.locked || self.dark_screens,
            battery: battery.is_some_and(|b| !b.plugged),
            saver: battery.is_some_and(|b| b.saver),
            calm: !sys.animations || unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0,
        };
        let hidden = self.seen.iter().all(|s| *s == 0.0);
        self.seen = self.monitors.iter().map(|s| if m.away || fullscreen { 0.0 } else { seen(free(s), &windows) }).collect();
        // Behind something large Explorer may have built its desktop anew.
        if hidden && self.seen.iter().any(|s| *s > 0.0) && !self.stands() {
            self.timer(RETRY, Some(50));
        }
        // Not every end of a window is told, such as when its program is killed. So look again while one is in the way.
        self.timer(WATCH, (!m.away && (app || self.seen.iter().any(|s| *s < SLIVER))).then_some(2000));
        let mut paces: Vec<_> = self.monitors.iter().zip(&self.seen).map(|(_, s)| pace(Moment { seen: if fullscreen { 0.0 } else { *s }, ..m }, self.cfg.play.on_battery)).collect();
        let main = self.monitors.iter().position(|m| m.primary).and_then(|i| paces.get_mut(i));
        self.lively = main.as_ref().is_some_and(|p| **p != Pace::Still);
        self.guest();
        if let Some(p) = main.filter(|_| self.guest.covers()) {
            *p = Pace::Still;
        }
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
        self.pulse();
        self.sampling();
        self.fetch();
        self.music();
        if self.focus_end.is_some() {
            self.second();
        }
        if self.facts.watch.since.is_some() {
            self.tick();
        }
        // While nobody sees it the change can wait.
        if self.watched() {
            self.turn();
        }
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
                self.items.push(Item { n, window: id(h), _target: target, layer, r, scale: k * w.scale, monitor: m.id, taps: vec![], old: true, spins: false });
            }
        }
        if !self.has(&MUSIC) {
            self.player = None;
        } else if self.player.is_none() {
            let l = self.link.clone();
            self.player = Some(media::start(Arc::new(move |t| l.send(Msg::Track(t))), Arc::new(|_| {})));
        }
        if !self.has(&SOUND) {
            (self.mixer, self.watches) = (None, false);
        } else if self.mixer.is_none() {
            let l = self.link.clone();
            self.mixer = Some(audio::start(Arc::new(move |s| l.send(Msg::Sound(s)))));
        }
        // Once it listens it stays, as it would not end by itself.
        if self.has(&[Kind::Switches]) && self.net.is_none() {
            let l = self.link.clone();
            self.net = Some(net::start(Arc::new(move |n| l.send(Msg::Net(n)))));
        }
        if self.has(&[Kind::Clips]) && self.shell.feeds.clipboard {
            clipboard::watch(self.hub);
            if self.facts.clips.is_empty() {
                self.copied();
            }
        } else {
            unsafe {
                let _ = RemoveClipboardFormatListener(hwnd(self.hub));
            }
            self.facts.clips.clear();
        }
        self.photos();
        self.apps();
        self.read();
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
        self.music();
        Ok(())
    }
    fn has(&self, kinds: &[Kind]) -> bool {
        self.cfg.widgets.iter().any(|w| kinds.contains(&w.kind))
    }
    /// Read the photos again, each as large as it is shown.
    fn photos(&mut self) {
        let mut all: Vec<(String, (u32, u32))> = vec![];
        for i in &self.items {
            let Some(w) = self.cfg.widgets.get(i.n).filter(|w| w.kind == Kind::Photo && !w.text.is_empty()) else { continue };
            let size = (i.r.w.ceil() as u32, i.r.h.ceil() as u32);
            match all.iter_mut().find(|a| a.0 == w.text) {
                Some(a) if a.1 .0 < size.0 => a.1 = size,
                Some(_) => {}
                None => all.push((w.text.clone(), size)),
            }
        }
        self.facts.photos.retain(|p, _| all.iter().any(|a| a.0 == *p));
        if all.is_empty() {
            return;
        }
        let l = self.link.clone();
        util::thread("photos", move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            for (path, size) in all {
                let p = crate::media::photo(&path, Fit::Fill, size, &Play::default()).ok();
                l.send(Msg::Photo(path, p));
            }
        });
    }
    /// What only moves while music plays and somebody can see it.
    fn music(&mut self) {
        let plays = self.facts.track.as_ref().filter(|t| t.playing && self.has(&MUSIC)).map(|t| t.app.clone());
        let goes = |i: &Item| self.monitors.iter().position(|m| m.id == i.monitor).and_then(|n| self.paces.get(n)).is_some_and(|p| *p == Pace::Go);
        let of = |i: &Item, k| self.cfg.widgets.get(i.n).is_some_and(|w| w.kind == k);
        let listens = plays.clone().filter(|_| self.items.iter().any(|i| of(i, Kind::Levels) && goes(i)));
        let spins: Vec<_> = self.items.iter().map(|i| of(i, Kind::Record) && goes(i) && plays.is_some()).collect();
        if listens != self.listens {
            match &listens {
                Some(app) => {
                    let l = self.link.clone();
                    audio::listen(app.clone(), Arc::new(move |v| l.send(Msg::Levels(v))));
                }
                None => audio::stop_listening(),
            }
            self.listens = listens;
            if self.listens.is_none() {
                self.facts.levels = Default::default();
                self.repaint(&[Kind::Levels]);
            }
        }
        for (i, on) in self.items.iter_mut().zip(spins) {
            if i.spins != on && spin(i, on).is_ok() {
                i.spins = on;
            }
        }
        if let Some(m) = &self.mixer {
            let on = self.has(&[Kind::Mixer]) && self.watched();
            if on != self.watches {
                self.watches = on;
                let _ = m.send(audio::Cmd::Watch(on));
            }
        }
        self.sing();
    }
    /// Fetch the words of the song that plays, and wake up for its next line.
    fn sing(&mut self) {
        let track = self.facts.track.as_ref().filter(|_| self.has(&[Kind::Lyrics]) && self.watched());
        let Some(t) = track else { return self.timer(LINE, None) };
        let song = (t.title.clone(), t.artist.clone(), t.duration.round() as i64, self.shell.feeds.lyrics);
        let wait = lyrics::next(&self.facts.words, t.now() + faces::EARLY).filter(|_| t.playing).map(|at| at - t.now() - faces::EARLY);
        if self.song.as_ref() != Some(&song) {
            self.song = Some(song.clone());
            self.facts.words.clear();
            self.timer(LINE, None);
            self.repaint(&[Kind::Lyrics]);
            let l = self.link.clone();
            return util::thread("lyrics", move || {
                let v = far::words(&song.0, &song.1, song.2 as f64, song.3);
                l.send(Msg::Words(song, v));
            });
        }
        self.timer(LINE, wait.map(|s| (s * 1000.0).ceil().clamp(20.0, 600_000.0) as u32));
    }
    /// Look into the folders that are shown, where something has changed since the last time. That is left to another
    /// thread, as a folder of another computer can take long to answer, and to only one of them at a time.
    fn folders(&mut self) {
        if self.opening {
            self.again = true;
            return;
        }
        let shown: Vec<_> = self.cfg.widgets.iter().filter(|w| w.kind == Kind::Folder && !w.text.is_empty()).map(|w| w.text.clone()).collect();
        self.folders.retain(|f, _| shown.contains(f));
        self.facts.folders.retain(|f, _| shown.contains(f));
        if shown.is_empty() {
            return;
        }
        self.opening = true;
        let (l, known) = (self.link.clone(), self.folders.clone());
        util::thread("folders", move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            for f in shown {
                let at = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
                if known.get(&f) != Some(&at) {
                    let v = far::newest(&f).into_iter().map(|p| (p.clone(), far::icon(&p))).collect();
                    l.send(Msg::Folder(f, at, v));
                }
            }
            l.send(Msg::Looked);
        });
    }
    /// Read what was copied, on another thread, as the program it comes from may take its time.
    fn copied(&mut self) {
        if !self.has(&[Kind::Clips]) || !self.shell.feeds.clipboard {
            return;
        }
        let l = self.link.clone();
        util::thread("clipboard", move || {
            let text = match clipboard::read(0) {
                Some(Clip::Text(t)) => t,
                Some(Clip::Files(f)) => f.join("\n"),
                _ => return,
            };
            l.send(Msg::Copied(text));
        });
    }
    /// The volume of everything or of one program, by where the bar was hit.
    fn pulled(&mut self, x: i32) {
        let Some((window, bar, which)) = self.pull else { return };
        let Some(i) = self.items.iter().find(|i| i.window == window) else { return };
        let v = (((x as f32 - i.r.x) / i.scale - bar.x) / bar.w).clamp(0.0, 1.0);
        let s = &mut self.facts.sound;
        let cmd = match which {
            None => {
                (s.volume, s.muted) = (v, v <= 0.001);
                audio::Cmd::Volume(v)
            }
            Some(n) => {
                let Some(p) = s.sessions.get_mut(n) else { return };
                (p.volume, p.muted) = (v, false);
                audio::Cmd::Session(p.exe.clone(), v)
            }
        };
        if let Some(m) = &self.mixer {
            let _ = m.send(cmd);
        }
        self.paint(window);
    }
    /// Find the apps that widgets start, when others are asked for than before.
    fn apps(&mut self) {
        let texts = self.said(Kind::Apps);
        let pins = self.shell.bar.pins.clone();
        let of = (texts, pins);
        if of == self.apps_of {
            return;
        }
        self.apps_of = of.clone();
        self.facts.apps.retain(|t, _| of.0.contains(t));
        if of.0.is_empty() {
            return;
        }
        let l = self.link.clone();
        util::thread("apps", move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            for (text, v) in far::apps(&of.0, of.1) {
                l.send(Msg::Apps(text, v));
            }
        });
    }
    /// What the widgets of a kind say, each only once.
    fn said(&self, kind: Kind) -> Vec<String> {
        let mut v: Vec<_> = self.cfg.widgets.iter().filter(|w| w.kind == kind).map(|w| w.text.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
    /// Exchange rates change once on a working day, so asking every few hours is plenty.
    fn rates(&mut self) {
        let texts = self.said(Kind::Rates);
        if texts != self.rates_of.0 {
            self.facts.rates.retain(|t, _| texts.contains(t));
            self.rates_of = (texts, None);
        }
        if self.rates_of.0.is_empty() || !self.watched() || self.rates_of.1.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.rates_of.1 = Some(Instant::now() + Duration::from_secs(3 * 3600));
        let (l, texts, from) = (self.link.clone(), self.rates_of.0.clone(), Date::of(util::local_now()).add(-30));
        util::thread("rates", move || {
            for t in texts {
                let codes = skew_core::feeds::currencies(&t);
                let v = skew_platform::web::get(&skew_core::feeds::rates_address(&codes, from)).ok().map(|j| skew_core::feeds::rates(&j, &codes)).filter(|v| !v.is_empty());
                l.send(Msg::Rates(t, v));
            }
        });
    }
    fn tapped(&mut self, n: usize, t: Tap) {
        let play = |c| {
            if let Some(p) = &self.player {
                let _ = p.send(c);
            }
        };
        let sound = |c| {
            if let Some(m) = &self.mixer {
                let _ = m.send(c);
            }
        };
        match t {
            Tap::Previous => play(media::Cmd::Prev),
            Tap::Toggle => play(media::Cmd::Toggle),
            Tap::Next => play(media::Cmd::Next),
            // Done while the button is down.
            Tap::Volume(_) => {}
            Tap::Mute(None) => sound(audio::Cmd::ToggleMute),
            Tap::Mute(Some(i)) => {
                if let Some(s) = self.facts.sound.sessions.get(i) {
                    sound(audio::Cmd::SessionMute(s.exe.clone(), !s.muted));
                    sound(audio::Cmd::Refresh);
                }
            }
            Tap::Output(i) => {
                if let Some(d) = self.facts.sound.devices.get(i) {
                    sound(audio::Cmd::Device(d.id.clone()));
                }
            }
            Tap::Focus => {
                self.facts.focus.runs = !self.facts.focus.runs;
                self.focus_end = self.facts.focus.runs.then(|| Instant::now() + Duration::from_secs(self.facts.focus.left as u64));
                self.second();
            }
            Tap::Again => {
                (self.facts.focus, self.focus_end) = (Focus::default(), None);
                self.second();
            }
            Tap::Open(which) => {
                let Some(folder) = self.cfg.widgets.get(self.items[n].n).map(|w| w.text.clone()) else { return };
                let target = match which {
                    None => Some(folder),
                    Some(i) => self.facts.folders.get(&folder).and_then(|l| l.get(i)).map(|f| f.0.clone()),
                };
                if let Some(t) = target {
                    // The program that opens may take its time to answer.
                    util::thread("open", move || {
                        util::open(&t);
                    });
                }
            }
            Tap::Copy(i) => {
                if let Some(t) = self.facts.clips.get(i) {
                    clipboard::write(self.hub, &Clip::Text(t.clone()));
                }
            }
            Tap::Another => {
                self.facts.another += 1;
                self.repaint(&[Kind::Quote]);
            }
            Tap::Search => {
                crate::tell_dock(crate::SEARCH);
            }
            Tap::Swatch(i) => {
                if let Some(c) = self.facts.swatches.get(i) {
                    clipboard::write(self.hub, &Clip::Text(c.hex()));
                    self.facts.taken = Some(i);
                    self.timer(TAKEN, Some(1500));
                    self.repaint(&[Kind::Colours]);
                }
            }
            Tap::Watch => {
                let w = &mut self.facts.watch;
                *w = faces::Watch { before: w.total(), since: w.since.is_none().then(Instant::now) };
                self.tick();
            }
            Tap::Zero => {
                let w = &mut self.facts.watch;
                *w = faces::Watch { before: Duration::ZERO, since: w.since.map(|_| Instant::now()) };
                self.tick();
            }
            Tap::Launch(i) => {
                let Some(text) = self.cfg.widgets.get(self.items[n].n).map(|w| &w.text) else { return };
                if let Some(id) = self.facts.apps.get(text).and_then(|l| l.get(i)).map(|a| a.0.clone()) {
                    // As with files, the app may take its time.
                    util::thread("launch", move || {
                        skew_platform::apps::launch(&id, false);
                    });
                }
            }
            Tap::Switch(what) => {
                let net = |c| {
                    if let Some(n) = &self.net {
                        let _ = n.send(c);
                    }
                };
                match what {
                    Switch::Wifi => net(net::Cmd::WifiPower(self.facts.radios.0 != Some(true))),
                    Switch::Bluetooth => net(net::Cmd::BluetoothPower(self.facts.radios.1 != Some(true))),
                    Switch::Sound => sound(audio::Cmd::ToggleMute),
                    Switch::Dark => {
                        let on = !util::system_look().dark;
                        util::thread("dark", move || far::darken(on));
                    }
                }
            }
            Tap::Done(back) => {
                let Some(name) = self.cfg.widgets.get(self.items[n].n).map(|w| w.text.clone()) else { return };
                let day = Date::of(util::local_now()).add(-back).key();
                let path = habits();
                let mut all: Habits = store::load(&path);
                let days = all.entry(name).or_default();
                if !days.remove(&day) {
                    days.insert(day);
                }
                let _ = store::save(&path, &all);
                self.facts.habits = all;
                self.repaint(&[Kind::Habit]);
            }
        }
    }
    /// The focus timer goes on, also where nobody sees it.
    fn second(&mut self) {
        let f = &mut self.facts.focus;
        if let Some(end) = self.focus_end {
            f.left = end.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as i64;
            if f.left == 0 {
                // After work the break begins by itself. After the break somebody has to be back.
                *f = Focus { left: if f.rest { Focus::WORK } else { Focus::REST }, runs: !f.rest, rest: !f.rest };
                self.focus_end = f.runs.then(|| Instant::now() + Duration::from_secs(f.left as u64));
                unsafe {
                    let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
                }
            }
        }
        let left = self.focus_end.map(|e| e.saturating_duration_since(Instant::now()).as_millis() as u32);
        let wait = left.map(|l| if self.watched() && self.has(&[Kind::Focus]) { (l % 1000).max(20) } else { l.max(20) });
        self.timer(SECOND, wait);
        self.repaint(&[Kind::Focus]);
    }
    /// The stopwatch shows its next second. Where nobody sees it, it only counts.
    fn tick(&mut self) {
        let w = self.facts.watch;
        let on = w.since.is_some() && self.watched() && self.has(&[Kind::Stopwatch]);
        self.timer(TICK, on.then(|| 1000 - w.total().subsec_millis() + 5));
        self.repaint(&[Kind::Stopwatch]);
    }
    /// Colours for a place on the screen: light letters where the wallpaper is dark.
    fn palette(&self, i: &Item) -> Palette {
        let look = &self.shell.look;
        let sys = util::system_look();
        let monitor = self.monitors.iter().find(|m| m.id == i.monitor);
        let small = monitor.and_then(|m| self.small.get(&m.name));
        let accent = crate::accent(look, self.found);
        let plate = self.cfg.widgets.get(i.n).is_some_and(|w| w.plate);
        let dark = if plate {
            look.dark(sys.dark)
        } else {
            match (small, monitor) {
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
            }
        };
        if plate && !look.design.classic() {
            return Palette::of(look.design, dark, accent);
        }
        let p = Palette::new(dark, accent, (look.tint + 0.1).min(0.85));
        let accent = if look.design.coloured() { p.accent } else { p.text };
        Palette { design: look.design, accent, ..p }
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
        self.facts.dark = util::system_look().dark;
        let c = self.palette(&self.items[n]);
        let i = &self.items[n];
        let Some(w) = self.cfg.widgets.get(i.n) else { return };
        if let Some(g) = &self.gfx {
            g.shared.set_skin(&c);
        }
        let (sw, sh) = w.kind.size();
        let mut taps = vec![];
        let ok = i.layer.paint(sw, sh, i.scale, |p| taps = faces::draw(p, w, c, &self.facts));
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
        let all: Vec<isize> = self.items.iter().map(|i| i.window).chain(self.skins.windows()).collect();
        let Some(first) = all.first().copied() else { return };
        let mut up = false;
        unsafe {
            let mut at = GetTopWindow(None).ok();
            while let Some(h) = at {
                if id(h) == first {
                    break;
                }
                if IsWindowVisible(h).as_bool() && matches!(class(h).as_str(), "Progman" | "WorkerW" | "SkewGround") {
                    up = true;
                    break;
                }
                at = GetWindow(h, GW_HWNDNEXT).ok();
            }
            // In front of it now, they no longer tell; the window that has the keyboard does.
            if RAISED.get() && !up {
                up = matches!(class(hwnd(wins::foreground())).as_str(), "Progman" | "WorkerW" | "SkewGround");
            }
            if up == RAISED.get() {
                return;
            }
            RAISED.set(up);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            for i in all {
                if up {
                    let _ = SetWindowPos(hwnd(i), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                } else {
                    RAISED.set(true);
                    let _ = SetWindowPos(hwnd(i), Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
                    RAISED.set(false);
                    let _ = SetWindowPos(hwnd(i), Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
                }
            }
        }
    }
    fn mouse(&mut self, h: isize, m: u32, x: i32, y: i32) {
        if let Some(put) = self.skins.mouse(h, m, x, y, self.cfg.locked) {
            if let Some(p) = put {
                // Someone may have changed other settings since.
                let path = Desktop::path(&util::data_dir());
                let mut cfg = Desktop::load(&path);
                if let Some(s) = cfg.skins.get_mut(p.n).filter(|s| s.file == p.file) {
                    (s.screen, s.x, s.y) = (p.screen, p.x, p.y);
                    let _ = cfg.save(&path);
                    self.cfg.skins = cfg.skins;
                }
            }
            return self.pulse();
        }
        let Some(n) = self.items.iter().position(|i| i.window == h) else { return };
        match m {
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(hwnd(h)) };
                if let Some((bar, Tap::Volume(which))) = self.hit(n, x, y) {
                    self.pull = Some((h, bar, which));
                    self.pulled(x);
                    return;
                }
                self.drag = Some(Drag { window: h, from: (x, y), start: self.items[n].r, moved: false });
            }
            WM_MOUSEMOVE if self.pull.is_some() => self.pulled(x),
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
                self.pull = None;
                let _ = unsafe { ReleaseCapture() };
                match d {
                    Some(d) if d.moved => self.drop(n),
                    Some(_) => {
                        if let Some((_, t)) = self.hit(n, x, y) {
                            self.tapped(n, t);
                        }
                    }
                    None => {}
                }
            }
            WM_CAPTURECHANGED => {
                // Told late by the one before, it says nothing about a press on another widget.
                self.pull.take_if(|p| p.0 == h);
                if let Some(d) = self.drag.take_if(|d| d.window == h).filter(|d| d.moved) {
                    self.go(n, d.start);
                }
            }
            WM_RBUTTONUP => crate::open_studio(&["widgets"]),
            _ => {}
        }
    }
    /// What of a widget lies under the pointer.
    fn hit(&self, n: usize, x: i32, y: i32) -> Option<(Rect, Tap)> {
        let i = &self.items[n];
        let (px, py) = ((x as f32 - i.r.x) / i.scale, (y as f32 - i.r.y) / i.scale);
        i.taps.iter().find(|t| t.0.contains(px, py)).copied()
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
        self.read();
        self.repaint(&CLOCKS);
        // Windows does not always say when its slide show goes on.
        if self.watched() {
            self.peek();
        }
        if !self.stands() {
            self.arrange(true);
        }
        self.look();
    }
    /// What others have written down.
    fn read(&mut self) {
        let file = |name: &str| store::read(&util::data_dir().join(name));
        if self.has(&[Kind::Agenda, Kind::Day]) {
            // As with the list below: what cannot be read is left alone.
            if let Some(v) = file("events.json").and_then(|t| serde_json::from_str(&t).ok()) {
                self.facts.events = v;
            }
        }
        if self.has(&[Kind::Screen]) {
            if let Some(t) = file("screen.json").and_then(|t| serde_json::from_str::<store::ScreenTime>(&t).ok()) {
                self.facts.screen = t.top(Date::of(util::local_now()), 5);
            }
        }
        if self.has(&[Kind::Habit]) {
            self.facts.habits = store::load(&habits());
        }
        // Once a minute, as summer can begin somewhere.
        let texts = self.cfg.widgets.iter().filter(|w| w.kind == Kind::World);
        self.facts.cities = texts.flat_map(|w| cities(&w.text)).map(|c| (c.to_string(), far::ahead(c))).collect();
        self.folders();
        if self.has(&[Kind::Words]) {
            let m = skew_core::date::minutes(util::local_now()) as i32;
            let h = if self.facts.h24 { m / 60 } else { (m / 60 + 11) % 12 + 1 };
            // On the hour there is nothing to add.
            let n = if m % 60 == 0 { vec![h] } else { vec![h, m % 60] };
            self.facts.spelled = far::spell(&n, i18n::tag()).unwrap_or_default();
        }
        if self.has(&[Kind::Machine]) && self.facts.machine == far::Machine::default() {
            let l = self.link.clone();
            util::thread("machine", move || l.send(Msg::Machine(far::machine())));
        }
        if self.has(&[Kind::Todo, Kind::Day]) {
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
        let on = self.watched() && self.has(&BUSY);
        self.timer(SAMPLE, on.then_some(3000));
    }
    fn sample(&mut self) {
        let s = self.sampler.sample(true, false, true);
        self.facts.traffic.push_back((s.down, s.up));
        if self.facts.traffic.len() > TRAFFIC {
            self.facts.traffic.pop_front();
        }
        self.facts.stats = s;
        if self.has(&[Kind::Cores]) {
            self.facts.cores = self.cores.sample();
        }
        if self.has(&[Kind::Programs]) {
            self.facts.busy = self.sampler.top(6, false);
        }
        self.repaint(&BUSY);
    }
    fn fetch(&mut self) {
        self.rates();
        let user = &self.facts.github;
        if self.code_at.is_none_or(|t| t.elapsed() > Duration::from_secs(3 * 3600))
            && self.watched()
            && self.has(&[Kind::Code])
            && !user.is_empty()
            && user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            self.code_at = Some(Instant::now());
            let (l, url) = (self.link.clone(), format!("https://github.com/users/{user}/contributions"));
            util::thread("github", move || {
                if let Ok(t) = skew_platform::web::get(&url) {
                    l.send(Msg::Code(skew_core::feeds::contributions(&t)));
                }
            });
        }
        let due = self.weather_at.is_none_or(|t| t.elapsed() > Duration::from_secs(1800));
        let Some(t) = self.shell.weather.town.as_ref().filter(|_| due) else { return };
        if !self.watched() || !self.has(&SKY) {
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
        for t in &self.sheets {
            s += &format!("order {}\n", t.order());
        }
        for (h, r) in covers() {
            s += &format!("window {} {:.0}x{:.0} at {:.0},{:.0}\n", class(h), r.w, r.h, r.x, r.y);
        }
        for t in self.wall.told() {
            s += &format!("wall {} pace {} frames {} asleep {} what {} error {}\n", t.name, t.pace, t.frames, t.asleep, t.what, if t.error.is_empty() { "none" } else { &t.error });
            s += &format!("gap {:.1}\n", t.gap);
        }
        s += &format!("sound {}\nshows {}\nfocus {} {}\n", self.wall.sound(), self.now, self.facts.focus.left, self.facts.focus.runs);
        for i in &self.items {
            let kind = self.cfg.widgets.get(i.n).map(|w| w.kind);
            s += &format!("widget {kind:?} at {:.0},{:.0} size {:.0}x{:.0} old {}\n", i.r.x, i.r.y, i.r.w, i.r.h, i.old);
        }
        s += &self.skins.report();
        s += &self.guest.report();
        s += &format!("copied {}\n", self.facts.clips.len());
        s += &format!("apps {}\n", self.facts.apps.values().map(Vec::len).sum::<usize>());
        s += &format!("rates {}\n", self.facts.rates.values().flatten().map(Vec::len).sum::<usize>());
        s += &format!("another {}\n", self.facts.another);
        s += &format!("accent {}\nswatches {}\nwatch {}\n", crate::accent(&self.shell.look, self.found).hex(), self.facts.swatches.len(), self.facts.watch.total().as_secs());
        for t in &self.slow {
            s += &format!("slow {t}\n");
        }
        s += &format!("settling {} {}\n", self.settling.0, self.settling.1);
        let to = util::data_dir().join("desktop-report.txt");
        let _ = store::write_atomic(&to, s.as_bytes());
    }
}

fn habits() -> std::path::PathBuf {
    profile::home(&util::data_dir()).join("habits.json")
}
/// Windows turns it, so we have nothing to do for that. It goes on from where it stopped.
fn spin(i: &Item, on: bool) -> Result<()> {
    let v = &i.layer.visual;
    if !on {
        return v.StopAnimation(h!("RotationAngleInDegrees"));
    }
    let c = v.Compositor()?;
    v.SetCenterPoint(windows_numerics::Vector3 { X: i.r.w / 2.0, Y: i.r.h / 2.0, Z: 0.0 })?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    let even = c.CreateLinearEasingFunction()?;
    a.InsertExpressionKeyFrameWithEasingFunction(0.0, h!("this.StartingValue"), &even)?;
    a.InsertExpressionKeyFrameWithEasingFunction(1.0, h!("this.StartingValue + 360"), &even)?;
    a.SetDuration(windows::Foundation::TimeSpan { Duration: 72_000_000 })?;
    a.SetIterationBehavior(windows::UI::Composition::AnimationIterationBehavior::Forever)?;
    v.StartAnimation(h!("RotationAngleInDegrees"), &a)
}
