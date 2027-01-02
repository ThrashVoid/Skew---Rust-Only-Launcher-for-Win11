//! The window itself: its frame, what it shows, and everything that reaches it.
use crate::ui::{asked, wear, Float, Hit, Out, Spot, Ui};
use crate::uia::{self, Ask as Asked, Node, Role};
use crate::{block, most, App, Button, Drag, How, Id, Item, Key, Mods, Options, Phase, Stage};
use skew_compose::effect::Effect;
use skew_compose::glass::{fade, go, tiles, ui_color};
use skew_compose::parts::{glide, Frame};
use skew_compose::{Gfx, Layer};
use skew_core::color::{Color, Palette};
use skew_core::config::{Config, MotionSpeed, MotionStyle, Skin};
use skew_core::design::Design;
use skew_core::edit::{Move, TextBox};
use skew_core::pixel;
use skew_core::{i18n, profile, rect, Rect};
use skew_motion::{Animated, Motion, Speed, Style};
use skew_platform::clipboard::{self, Clip};
use skew_platform::image::Pixels;
use skew_platform::slow::{self, note};
use skew_platform::util::{self, hwnd};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, ScreenToClient, ValidateRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryPoint, SetCurrentProcessExplicitAppUserModelID, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionBorderMode, CompositionColorBrush, CompositionEffectSourceParameter, ContainerVisual, InsetClip, SpriteVisual};
use windows_numerics::Vector2;

const CLASS: PCWSTR = w!("SkewWindow");
/// A thread or a timer has something to say.
const WAKE: u32 = WM_APP + 1;
const TIMER: usize = 1;
/// A thread waits for the window to come to rest: first the compositor takes what was painted, then the timer waits for
/// the first quiet moment, because Windows sends one only when there is nothing else.
const REST: u32 = WM_APP + 2;
const TAKEN: u32 = WM_APP + 3;
const QUIET: usize = 2;
const QUIET_MS: u32 = 50;
/// Mouse travel that turns a click into a drag, and how far one notch of the wheel goes.
const TRAVEL: f32 = 5.0;
const NOTCH: f32 = 110.0;
const MENU_ROW: f32 = 32.0;
const MENU_LINE: f32 = 9.0;
const BAR: f32 = 4.0;
/// How dense the glass of floating parts is: text on it has to be read over any picture.
const PLATE: f32 = 0.66;

/// What Windows tells the window, in physical pixels of its inside.
pub(crate) enum Ev {
    Move(f32, f32),
    Leave,
    Down(Button, bool, f32, f32),
    Up(Button, f32, f32),
    Lost,
    Wheel(f32, f32, f32),
    Key(Key),
    Char(char),
    Size,
    Dpi,
    Active(bool),
    Shown(bool),
    Settings,
    Dropped(Vec<String>, f32, f32),
    Close,
    Wake,
    /// Somebody waits for the window to come to rest, and it has.
    Rest,
    Quiet,
    /// A screen reader has come, or wants something from a place.
    Told,
    Ask(usize, Asked),
}
#[derive(Clone, Default)]
struct Edge {
    caption: Rect,
    most: Rect,
    /// Things in the caption that can be clicked.
    holes: Vec<Rect>,
    least: (i32, i32),
}
thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static PUMP: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static EDGE: RefCell<Edge> = RefCell::new(Edge::default());
    /// We are giving the mouse back ourselves, because the button is up.
    static LETTING_GO: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<bool> = const { Cell::new(false) };
    /// The number Windows gave to the message about another accent.
    static LOOK: Cell<u32> = const { Cell::new(0) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    /// The window covers its screen and has no frame.
    static FULL: Cell<bool> = const { Cell::new(false) };
}

/// Sends messages to the window from any thread.
pub struct Link<M> {
    tx: Sender<M>,
    window: isize,
    woken: Arc<AtomicBool>,
    /// Who waits for the window to have nothing to do.
    waiting: Arc<Mutex<Vec<Sender<()>>>>,
}
impl<M> Clone for Link<M> {
    fn clone(&self) -> Self {
        Link { tx: self.tx.clone(), window: self.window, woken: self.woken.clone(), waiting: self.waiting.clone() }
    }
}
impl<M: Send + 'static> Link<M> {
    /// `false` when the window is gone, and with it the reason to go on.
    pub fn send(&self, m: M) -> bool {
        let ok = self.tx.send(m).is_ok();
        // One wake-up is enough for any number of messages.
        if ok && !self.woken.swap(true, Relaxed) {
            let _ = unsafe { PostMessageW(Some(hwnd(self.window)), WAKE, WPARAM(0), LPARAM(0)) };
        }
        ok
    }
    /// Wait until the window has painted what it was asked to and has nothing left to do. For threads that make Windows
    /// load a lot: meanwhile whatever the window needs from a library for the first time waits behind them, and drawing
    /// something new goes on for a moment after it was painted. At once when the window is gone.
    pub fn wait_for_rest(&self) {
        let (tx, rx) = channel();
        self.waiting.lock().unwrap().push(tx);
        if unsafe { PostMessageW(Some(hwnd(self.window)), REST, WPARAM(0), LPARAM(0)) }.is_ok() {
            let _ = rx.recv();
        }
    }
    /// Do something slow on a thread of its own, which can send as many messages as it likes.
    pub fn work(&self, f: impl FnOnce(Link<M>) + Send + 'static) {
        let l = self.clone();
        std::thread::spawn(move || f(l));
    }
}

/// What must be painted again.
#[derive(Clone, Copy, PartialEq)]
enum Paint {
    All,
    Rows(Id),
    Nothing,
}
/// What an [`App`] can ask of its window. Every call to the app is followed by drawing everything again, unless it
/// asks for less.
pub struct Cx<'a, A: App> {
    link: &'a Link<A::Msg>,
    fields: &'a mut HashMap<Id, TextBox>,
    field: &'a mut Option<Id>,
    /// In units of the design, not pixels.
    pub size: (f32, f32),
    pointer: (Option<(f32, f32)>, Instant),
    over: Option<Id>,
    ringed: bool,
    full: bool,
    paint: Paint,
    asks: Vec<Ask<A>>,
}
enum Ask<A: App> {
    Menu((f32, f32), Vec<Item<A::Act>>),
    Scroll(Id, f32, bool),
    See(Id, usize),
    Say(String),
    After(Instant, A::Msg),
    Full(bool),
    Hide,
    Close,
}
impl<A: App> Cx<'_, A> {
    pub fn link(&self) -> Link<A::Msg> {
        self.link.clone()
    }
    /// The native window, as the owner of dialogs and menus of Windows.
    pub fn window(&self) -> isize {
        self.link.window
    }
    /// Nothing that can be seen has changed.
    pub fn still(&mut self) {
        self.paint = Paint::Nothing;
    }
    /// Draw everything again; only [`App::moved`] has to say so.
    pub fn redraw(&mut self) {
        self.paint = Paint::All;
    }
    /// Only the rows of this list have changed. Their number has not.
    pub fn only_rows(&mut self, list: Id) {
        self.paint = Paint::Rows(list);
    }
    pub fn after(&mut self, ms: u64, m: A::Msg) {
        self.asks.push(Ask::After(Instant::now() + Duration::from_millis(ms), m));
    }
    pub fn menu(&mut self, at: (f32, f32), items: Vec<Item<A::Act>>) {
        self.asks.push(Ask::Menu(at, items));
    }
    /// Move a list so that this row can be seen, as little as possible.
    pub fn see(&mut self, list: Id, row: usize) {
        self.asks.push(Ask::See(list, row));
    }
    /// Have a screen reader say this, if there is one.
    pub fn say(&mut self, text: &str) {
        self.asks.push(Ask::Say(text.into()));
    }
    /// To the top, at once: the list shows something else now.
    pub fn rewind(&mut self, list: Id) {
        self.asks.push(Ask::Scroll(list, 0.0, true));
    }
    /// Cover the whole screen, without a frame, or be a window again.
    pub fn set_full(&mut self, on: bool) {
        self.asks.push(Ask::Full(on));
    }
    pub fn full(&self) -> bool {
        self.full
    }
    /// Take the pointer out of sight until it moves.
    pub fn hide_pointer(&mut self) {
        self.asks.push(Ask::Hide);
    }
    pub fn close(&mut self) {
        self.asks.push(Ask::Close);
    }
    pub fn text(&self, field: Id) -> &str {
        self.fields.get(field).map_or("", |t| &t.text)
    }
    pub fn set_text(&mut self, field: Id, text: &str) {
        self.fields.entry(field).or_default().set(text);
    }
    /// Give the keyboard to a field, with all of its text selected, or to none.
    pub fn focus(&mut self, field: Option<Id>) {
        *self.field = field;
        if let Some(f) = field {
            self.fields.entry(f).or_default().select_all();
        }
    }
    pub fn focused(&self) -> Option<Id> {
        *self.field
    }
    /// Tab has reached one of the buttons.
    pub fn ringed(&self) -> bool {
        self.ringed
    }
    /// Where the pointer is, if it is over the window, and since when it has not moved.
    pub fn pointer(&self) -> (Option<(f32, f32)>, Duration) {
        (self.pointer.0, self.pointer.1.elapsed())
    }
    /// The list under the pointer.
    pub fn over(&self) -> Option<Id> {
        self.over
    }
}

/// One surface with a light under what the pointer is on.
struct Plane<A> {
    holder: ContainerVisual,
    clip: InsetClip,
    /// Everything that scrolls.
    moving: ContainerVisual,
    glow: Frame,
    layer: Layer,
    out: Out<A>,
}
impl<A> Plane<A> {
    fn new(gfx: &Rc<Gfx>, c: &Palette) -> Result<Plane<A>> {
        let holder = gfx.compositor.CreateContainerVisual()?;
        let clip = gfx.compositor.CreateInsetClip()?;
        holder.SetClip(&clip)?;
        let moving = gfx.compositor.CreateContainerVisual()?;
        holder.Children()?.InsertAtTop(&moving)?;
        let glow = Frame::new(gfx, (8000.0, 8000.0), 0.0, c.glow)?;
        moving.Children()?.InsertAtTop(&glow.visual)?;
        let layer = gfx.layer()?;
        moving.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Plane { holder, clip, moving, glow, layer, out: Out::default() })
    }
    fn place(&self, r: Rect) -> Result<()> {
        glide(&self.holder, r.x.round(), r.y.round(), None)?;
        self.holder.SetSize(Vector2 { X: r.w, Y: r.h })?;
        // The clip follows the size; nothing is cut inside of it.
        self.clip.SetRightInset(0.0)
    }
}
struct List<A> {
    plane: Plane<A>,
    bar: Frame,
    area: Rect,
    row: f32,
    rows: usize,
    /// The rows that are painted.
    now: Option<(usize, usize)>,
    y: Animated,
    float: Option<(Float, Option<Plate>)>,
}
/// The glass under a part that floats.
struct Plate {
    all: ContainerVisual,
    parts: [SpriteVisual; 2],
}
struct Sheet<A> {
    plane: Plane<A>,
    veil: SpriteVisual,
    r: Rect,
}
struct Menu<A> {
    plane: Plane<A>,
    items: Vec<Item<A>>,
    r: Rect,
    chosen: Option<usize>,
}
#[derive(Clone, Copy, PartialEq)]
enum On {
    Base,
    List(Id),
    Sheet,
    Menu,
}
/// A place for a screen reader: its number, that of its list, and where it is in the window.
struct Reach<A> {
    id: usize,
    parent: usize,
    r: Rect,
    /// Scrolled out of sight.
    hidden: bool,
    spot: Spot<A>,
}
struct Press<A> {
    at: (f32, f32),
    spot: Option<Spot<A>>,
    button: Button,
    double: bool,
    dragged: bool,
}

struct Host<A: App> {
    app: A,
    gfx: Rc<Gfx>,
    window: isize,
    _target: DesktopWindowTarget,
    scale: f32,
    size: (f32, f32),
    c: Palette,
    motion: Motion,
    glass: bool,
    /// What was set when it was last dressed.
    worn: Look,
    /// All of it, cut to the corners of the theme.
    root: ContainerVisual,
    /// What is behind the window, blurred, where Windows does not do that itself.
    behind: SpriteVisual,
    ground: SpriteVisual,
    /// The line around the window.
    rim: Frame,
    base: Plane<A::Act>,
    caret: SpriteVisual,
    lists: HashMap<Id, List<A::Act>>,
    /// Parts that fade away, and when they are gone.
    leaving: Vec<(Instant, ContainerVisual)>,
    /// Where it was before it covered the screen.
    before: Option<WINDOWPLACEMENT>,
    /// The pointer is out of sight, and was here then.
    unseen: Option<(f32, f32)>,
    stages: HashMap<Id, Stage>,
    /// The graphics card they were filled with, counted.
    filled: u64,
    sheet: Option<Sheet<A::Act>>,
    menu: Option<Menu<A::Act>>,
    fields: HashMap<Id, TextBox>,
    field: Option<Id>,
    /// What Tab has reached, among the places of the front, and the line around it.
    tab: Option<usize>,
    ring: Frame,
    paint: Vec<Paint>,
    hover: Option<(On, Rect)>,
    press: Option<Press<A::Act>>,
    /// The bar of this list is held, this far below its top.
    held: Option<(Id, f32)>,
    selecting: bool,
    pointer: (Option<(f32, f32)>, Instant),
    active: bool,
    timers: Vec<(Instant, A::Msg)>,
    link: Link<A::Msg>,
    rx: Receiver<A::Msg>,
    title: String,
    first: bool,
    done: bool,
}

/// Colours, language and movement as they are set for the dock.
#[derive(Clone, PartialEq)]
struct Look {
    c: Palette,
    motion: Motion,
    glass: bool,
    size: f32,
    font: String,
    language: &'static str,
    dark_icons: bool,
}
fn look(dark: Option<bool>) -> Look {
    let mut cfg = Config::load(&profile::settings(&util::data_dir()));
    let sys = util::system_look();
    skew_platform::image::MONO.store(cfg.look.dark_icons, Relaxed);
    // For pictures, whatever is chosen on this computer.
    if dark.is_some() && std::env::var_os("SKEW_SKIN").is_some_and(|s| s == "pixel") {
        cfg.look.skin = Skin::Pixel;
    }
    if let Some(d) = asked().filter(|_| dark.is_some()) {
        cfg.look.design = d;
    }
    // A picture in a given look comes in the language that was set before.
    if dark.is_none() {
        i18n::set_language(i18n::resolve(&cfg.general.language, sys.language));
    }
    let drawn = dark.is_some();
    let dark = dark.unwrap_or(cfg.look.dark(sys.dark));
    // What the dock found in the wallpaper.
    let found = || std::fs::read_to_string(util::data_dir().join("accent")).ok().and_then(|c| Color::parse(&c));
    let accent = match cfg.look.accent.as_str() {
        "windows" => sys.accent.map(|c| skew_core::color::readable(skew_core::color::rgb(c))),
        "" if !drawn => found(),
        c => Color::parse(c),
    };
    let motion = Motion {
        style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
        speed: match cfg.look.speed {
            MotionSpeed::Relaxed => Speed::Relaxed,
            MotionSpeed::Normal => Speed::Normal,
            MotionSpeed::Snappy => Speed::Snappy,
        },
        reduced: !sys.animations,
    };
    // Text on a window has to be read for longer than that on the dock, so its glass is denser.
    // Pictures have no wallpaper to go by.
    let other = if drawn { skew_core::color::rgb(0x7aa2f7) } else { skew_core::color::PLAIN };
    wear(cfg.look.design);
    let c = cfg.look.palette(dark, accent.unwrap_or(other), 0.2);
    Look { c, motion, glass: sys.transparency && !cfg.look.solid(), size: cfg.general.size.factor(), font: cfg.look.font, language: i18n::tag(), dark_icons: cfg.look.dark_icons }
}

/// In points of the screen, whole ones, as the painter draws it.
fn px(r: Rect, k: f32) -> Rect {
    let (x, y) = ((r.x * k).round(), (r.y * k).round());
    rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
}

impl<A: App> Host<A> {
    fn call(&mut self, f: impl FnOnce(&mut A, &mut Cx<A>)) {
        self.call_for(Paint::All, f)
    }
    /// `paint`: what is painted again, unless the app says otherwise.
    fn call_for(&mut self, paint: Paint, f: impl FnOnce(&mut A, &mut Cx<A>)) {
        let over = self.pointer.0.and_then(|p| self.under(p));
        let mut cx = Cx {
            ringed: self.tab.is_some(),
            full: self.before.is_some(),
            link: &self.link,
            fields: &mut self.fields,
            field: &mut self.field,
            size: self.size,
            pointer: self.pointer,
            over,
            paint,
            asks: vec![],
        };
        f(&mut self.app, &mut cx);
        let (paint, asks) = (cx.paint, cx.asks);
        self.paint.push(paint);
        for a in asks {
            match a {
                Ask::Say(t) => uia::announce(self.window, &t),
                Ask::After(t, m) => self.timers.push((t, m)),
                Ask::Close => self.close(),
                Ask::Full(on) => self.cover(on),
                Ask::Hide => self.unseen = self.pointer.0,
                Ask::Menu(at, items) => drop(self.open(at, items)),
                Ask::Scroll(id, y, at_once) => {
                    // The rows may only just have changed, so the list has to know about them first.
                    self.settle();
                    self.scroll_to(id, y, at_once);
                }
                Ask::See(id, row) => {
                    self.settle();
                    if let Some(l) = self.lists.get(id) {
                        let (y, top) = (l.y.target(), row as f32 * l.row);
                        let to = if top < y { top } else { y.max(top + l.row - l.area.h) };
                        self.scroll_to(id, to, false);
                    }
                    if uia::wanted() {
                        uia::announce(self.window, &self.row_name(id, row));
                    }
                }
            }
        }
    }
    fn close(&mut self) {
        let mut ok = true;
        self.call(|a, cx| ok = a.closing(cx));
        if ok {
            self.done = true;
            self.clear_stages();
            let _ = unsafe { DestroyWindow(hwnd(self.window)) };
        }
    }

    /// The list at this place; what floats comes first.
    fn under(&self, p: (f32, f32)) -> Option<Id> {
        let at = |float: bool| self.lists.iter().find(|l| l.1.float.is_some() == float && l.1.area.contains(p.0, p.1)).map(|l| *l.0);
        at(true).or_else(|| at(false))
    }
    /// Cover the screen, or go back to where it was.
    fn cover(&mut self, on: bool) {
        if on == self.before.is_some() {
            return;
        }
        let h = hwnd(self.window);
        let frame = (WS_CAPTION | WS_THICKFRAME).0 as isize;
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_STYLE);
            FULL.set(on);
            if on {
                let mut was = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut was);
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
                self.before = Some(was);
                let r = i.rcMonitor;
                SetWindowLongPtrW(h, GWL_STYLE, style & !frame);
                self.corners();
                let _ = SetWindowPos(h, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
            } else if let Some(was) = self.before.take() {
                SetWindowLongPtrW(h, GWL_STYLE, style | frame);
                self.corners();
                let _ = SetWindowPlacement(h, &was);
                let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
            }
        }
        self.measure();
        self.shut_menu();
        self.paint.push(Paint::All);
    }
    fn corners(&self) {
        // The corners of the themes are rounder than those of Windows, so they cut their own.
        let own = self.c.skin == Skin::Pixel || !self.c.design.classic();
        let how = if own || self.before.is_some() { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
        let _ = unsafe { DwmSetWindowAttribute(hwnd(self.window), DWMWA_WINDOW_CORNER_PREFERENCE, &how.0 as *const _ as _, 4) };
    }

    // Painting.

    fn restyle(&mut self) -> Result<()> {
        let l = look(None);
        self.gfx.shared.set_family(&l.font);
        self.gfx.shared.set_locale(i18n::tag());
        self.gfx.shared.set_skin(&l.c);
        (self.c, self.motion, self.glass) = (l.c, l.motion, l.glass);
        self.worn = l.clone();
        self.scale = unsafe { GetDpiForWindow(hwnd(self.window)) } as f32 / 96.0 * l.size;
        self.measure();
        let set = |k: DWMWINDOWATTRIBUTE, v: i32| unsafe { DwmSetWindowAttribute(hwnd(self.window), k, &v as *const _ as _, 4) };
        let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE, self.c.dark as i32);
        self.corners();
        let own = !self.c.design.classic();
        // Windows blurs what is behind, puts the shadow around it, and does neither for a window nobody looks at.
        // Its blur knows nothing of the corners of the themes, which take the one for brushes.
        let kind = if self.glass && !own { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_NONE };
        self.glass &= set(DWMWA_SYSTEMBACKDROP_TYPE, kind.0).is_ok();
        let _ = set(DWMWA_USE_HOSTBACKDROPBRUSH, (self.glass && own) as i32);
        let _ = set(DWMWA_BORDER_COLOR, if own { DWMWA_COLOR_NONE } else { DWMWA_COLOR_DEFAULT } as i32);
        let side = if own { 0 } else { -1 };
        // Windows would draw a line along the whole upper edge, past the round corners, and a shadow with square ones.
        let _ = set(DWMWA_NCRENDERING_POLICY, if own { DWMNCRP_DISABLED.0 } else { DWMNCRP_USEWINDOWSTYLE.0 });
        let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd(self.window), &MARGINS { cxLeftWidth: side, cxRightWidth: side, cyTopHeight: side, cyBottomHeight: side }) };
        if self.glass && own {
            self.behind.SetBrush(&self.gfx.compositor.CreateHostBackdropBrush()?)?;
        }
        self.behind.SetIsVisible(self.glass && own)?;
        // Without a shadow a white window needs a line that can be seen on white.
        let rim = if self.c.design == Design::Daylight { Color::BLACK.alpha(0.14) } else { self.c.rim };
        self.rim.color(&self.gfx, rim)?;
        // With "Show accent color on title bars" Windows paints a strip in that colour where its own caption would be,
        // under what we draw. The documentation names this value only for borders; scripts/top-test.ps1 shows that it works here.
        let _ = set(DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE as i32);
        let ground = match self.glass {
            // Text on a window is read for longer than that on a panel, so its glass is denser.
            true if own => self.c.tint.1.alpha(self.c.tint.1.a.max(0.74)),
            true => self.c.tint.0,
            false => self.c.solid,
        };
        if self.c.skin == Skin::Pixel {
            let k = (pixel::CELL * self.scale).round().max(1.0);
            self.ground.SetBrush(&tiles(&self.gfx, &pixel::ground(&self.c), pixel::TILE, k)?)?;
        } else {
            self.ground.SetBrush(&self.brush(ground)?)?;
        }
        self.caret.SetBrush(&self.brush(self.c.accent)?)?;
        self.ring.color(&self.gfx, self.c.accent)?;
        // They are made anew in the colours of now.
        for (_, l) in self.lists.drain() {
            self.base.holder.Children()?.Remove(&l.plane.holder)?;
        }
        self.clear_stages();
        self.base.glow.color(&self.gfx, self.c.glow)?;
        self.drop_sheet();
        self.shut_menu();
        self.paint.push(Paint::All);
        Ok(())
    }
    fn brush(&self, c: Color) -> Result<CompositionColorBrush> {
        self.gfx.compositor.CreateColorBrushWithColor(ui_color(c))
    }
    fn measure(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetClientRect(hwnd(self.window), &mut r) }.is_ok() && r.right > 0 && r.bottom > 0 {
            self.size = (r.right as f32 / self.scale, r.bottom as f32 / self.scale);
            let _ = self.round_off(r.right as f32, r.bottom as f32);
        }
    }
    /// Cut the window to the corners of the theme, unless it fills the screen.
    fn round_off(&self, w: f32, h: f32) -> Result<()> {
        let fills = self.before.is_some() || unsafe { IsZoomed(hwnd(self.window)) }.as_bool();
        if self.c.design.classic() || fills {
            self.root.SetClip(None)?;
            return self.rim.hide(Duration::ZERO);
        }
        let q = self.c.design.kit().window * self.scale;
        let v = Vector2 { X: q, Y: q };
        self.root.SetBorderMode(CompositionBorderMode::Soft)?;
        self.root.SetClip(&self.gfx.compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, v, v, v, v)?)?;
        self.rim.go(rect(0.0, 0.0, w, h), q, None, Duration::ZERO)
    }
    /// Paint what has changed.
    fn settle(&mut self) {
        if self.done || self.paint.iter().all(|p| *p == Paint::Nothing) {
            return self.paint.clear();
        }
        let what = std::mem::take(&mut self.paint);
        if self.repaint(&what).is_err() && self.gfx.recover() {
            let _ = self.repaint(&[Paint::All]);
        }
    }
    fn repaint(&mut self, what: &[Paint]) -> Result<()> {
        let k = self.scale;
        if what.contains(&Paint::All) || self.base.layer.stale() {
            let (w, h) = self.size;
            let whole = Vector2 { X: (w * k).ceil(), Y: (h * k).ceil() };
            self.ground.SetSize(whole)?;
            self.behind.SetSize(whole)?;
            self.base.place(rect(0.0, 0.0, whole.X, whole.Y))?;
            let mut out = Out::default();
            let (app, c, active, fields, field) = (&self.app, self.c, self.active, &self.fields, self.field);
            let most = unsafe { IsZoomed(hwnd(self.window)) }.as_bool();
            note(|| "painting the window".into(), || self.base.layer.paint(w, h, k, |p| app.draw(&mut Ui { p, c, active, most, fields, field, out: &mut out })))?;
            self.base.out = out;
            note(|| "painting the lists".into(), || self.arrange())?;
            note(|| "the stages".into(), || self.set_stages())?;
            self.paint_sheet()?;
            self.place_caret()?;
            self.place_ring()?;
            let title = self.app.title();
            if title != self.title {
                let _ = unsafe { SetWindowTextW(hwnd(self.window), &HSTRING::from(&title)) };
                self.title = title;
            }
        } else {
            for w in what {
                if let Paint::Rows(id) = w {
                    self.paint_rows(id, true)?;
                }
            }
        }
        let p = self.pointer.0;
        self.point(p);
        self.tell();
        if std::mem::take(&mut self.first) {
            // Only now, with something to show.
            unsafe {
                let _ = note(|| "showing the window".into(), || ShowWindow(hwnd(self.window), SW_SHOWNORMAL));
                note(|| "bringing it to the front".into(), || util::foreground(hwnd(self.window)));
            }
        }
        Ok(())
    }
    /// Lists that were announced, where they were announced; the others go.
    fn arrange(&mut self) -> Result<()> {
        let wanted: Vec<_> = self.base.out.lists.iter().map(|l| (l.id, l.area, l.row, l.rows, l.float)).collect();
        let gone: Vec<Id> = self.lists.keys().filter(|id| !wanted.iter().any(|w| w.0 == **id)).copied().collect();
        for id in gone {
            if let Some(l) = self.lists.remove(id) {
                if l.float.is_some() {
                    let t = self.motion.popover();
                    fade(&l.plane.holder, None, 0.0, t, Duration::ZERO)?;
                    self.leaving.push((Instant::now() + t, l.plane.holder));
                } else {
                    self.base.holder.Children()?.Remove(&l.plane.holder)?;
                }
                self.hover = None;
            }
        }
        for (id, area, row, rows, float) in wanted {
            if !self.lists.contains_key(id) {
                let plane = Plane::new(&self.gfx, &self.c)?;
                let bar = Frame::new(&self.gfx, (8000.0, 8000.0), 0.0, self.c.faint)?;
                plane.holder.Children()?.InsertAtTop(&bar.visual)?;
                // Under a sheet or a menu that is open.
                let kids = self.base.holder.Children()?;
                match (float, &self.sheet, &self.menu) {
                    (None, ..) => kids.InsertAbove(&plane.holder, &self.base.moving)?,
                    (_, Some(s), _) => kids.InsertBelow(&plane.holder, &s.veil)?,
                    (_, _, Some(m)) => kids.InsertBelow(&plane.holder, &m.plane.holder)?,
                    _ => kids.InsertAtTop(&plane.holder)?,
                }
                let float = float.map(|f| Ok::<_, Error>((f, if f == Float::Bare { None } else { Some(self.plate(&plane)?) }))).transpose()?;
                if float.is_some() {
                    fade(&plane.holder, Some(0.0), 1.0, self.motion.content_in(), Duration::ZERO)?;
                }
                self.lists.insert(id, List { plane, bar, area, row, rows, now: None, y: Animated::new(0.0), float });
            }
            let (k, square) = (self.scale, self.c.skin == Skin::Pixel);
            let l = self.lists.get_mut(id).unwrap();
            if l.row != row || l.area.w != area.w {
                l.now = None;
            }
            (l.area, l.row, l.rows) = (area, row, rows);
            l.plane.place(px(area, k))?;
            if let (Some((_, Some(p))), Some(Float::Plate(radius))) = (&l.float, float) {
                let (w, h) = ((area.w * k).round(), (area.h * k).round());
                let size = Vector2 { X: w, Y: h };
                p.parts.iter().try_for_each(|v| v.SetSize(size))?;
                p.all.SetSize(size)?;
                let r = if square { 0.0 } else { radius * k };
                let r = Vector2 { X: r, Y: r };
                p.all.SetBorderMode(CompositionBorderMode::Soft)?;
                p.all.SetClip(&self.gfx.compositor.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r)?)?;
            }
            if let (Some(f), Some(to)) = (&mut l.float, float) {
                f.0 = to;
            }
            let y = l.y.target().min(most(rows, row, area.h));
            if y != l.y.target() {
                l.y.set(y);
            }
            self.paint_rows(id, true)?;
        }
        Ok(())
    }
    /// Glass that blurs what the window itself shows there: a film, a picture.
    fn plate(&self, on: &Plane<A::Act>) -> Result<Plate> {
        let c = &self.gfx.compositor;
        let (all, frost, tint) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        if self.glass {
            let src = CompositionEffectSourceParameter::Create(h!("below"))?;
            let brush = c.CreateEffectFactory(&Effect::blur(src.cast::<IGraphicsEffectSource>()?, 18.0 * self.scale))?.CreateBrush()?;
            brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
            frost.SetBrush(&brush)?;
        }
        tint.SetBrush(&self.brush(self.c.solid.alpha(if self.glass { PLATE } else { 1.0 }))?)?;
        all.Children()?.InsertAtTop(&frost)?;
        all.Children()?.InsertAtTop(&tint)?;
        on.holder.Children()?.InsertAtBottom(&all)?;
        Ok(Plate { all, parts: [frost, tint] })
    }
    /// Stages that were announced, where they were announced; the others go.
    fn set_stages(&mut self) -> Result<()> {
        let wanted = std::mem::take(&mut self.base.out.stages);
        let gone: Vec<Id> = self.stages.keys().filter(|id| !wanted.iter().any(|w| w.0 == **id)).copied().collect();
        for id in gone {
            self.drop_stage(id);
        }
        let now = self.gfx.generation();
        let lost = std::mem::replace(&mut self.filled, now) != now;
        for (id, r) in wanted {
            let r = px(r, self.scale);
            let (size, at) = ((r.w.round(), r.h.round()), (r.x.round(), r.y.round()));
            let fresh = !self.stages.contains_key(id);
            if fresh {
                let visual = self.gfx.compositor.CreateContainerVisual()?;
                visual.SetClip(&self.gfx.compositor.CreateInsetClip()?)?;
                self.base.holder.Children()?.InsertAbove(&visual, &self.base.moving)?;
                self.stages.insert(id, Stage { visual, compositor: self.gfx.compositor.clone(), gfx: self.gfx.clone(), motion: self.motion, size, scale: self.scale, c: self.c });
            }
            let s = self.stages.get_mut(id).unwrap();
            glide(&s.visual, at.0, at.1, None)?;
            if fresh || lost || s.size != size || s.scale != self.scale {
                (s.size, s.scale) = (size, self.scale);
                s.visual.SetSize(Vector2 { X: size.0, Y: size.1 })?;
                self.app.staged(id, Some(s));
            }
        }
        Ok(())
    }
    fn drop_stage(&mut self, id: Id) {
        if let Some(s) = self.stages.remove(id) {
            self.app.staged(id, None);
            if let Ok(kids) = self.base.holder.Children() {
                let _ = kids.Remove(&s.visual);
            }
        }
    }
    fn clear_stages(&mut self) {
        let all: Vec<Id> = self.stages.keys().copied().collect();
        all.into_iter().for_each(|id| self.drop_stage(id));
    }
    /// Paint the rows around where the list is going, if they are not there yet, or `again`.
    fn paint_rows(&mut self, id: Id, again: bool) -> Result<()> {
        let k = self.scale;
        let Some(l) = self.lists.get_mut(id) else { return Ok(()) };
        let now = Instant::now();
        let y = l.y.target();
        let want = block(l.rows, l.row, l.area.h, y, l.now);
        let was = l.now;
        if again || Some(want) != was {
            let mut out = Out::default();
            let (app, c, active, fields, field) = (&self.app, self.c, self.active, &self.fields, self.field);
            let (w, row) = (l.area.w, l.row);
            let plate = if let Some((Float::Plate(r), _)) = l.float { Some(r) } else { None };
            l.plane.layer.paint(w, ((want.1 - want.0) as f32 * row).max(1.0), k, |p| {
                if let Some(r) = plate {
                    p.stroke(p.area(), r, 1.0, c.line);
                }
                let mut ui = Ui { p, c, active, most: false, fields, field, out: &mut out };
                for i in want.0..want.1 {
                    app.row(id, i, rect(0.0, (i - want.0) as f32 * row, w, row), &mut ui);
                }
            })?;
            l.plane.out = out;
            l.now = Some(want);
        }
        let to = (want.0 as f32 * l.row - y) * k;
        let from = (want.0 as f32 * l.row - l.y.value(now)) * k;
        if l.y.settled(now) {
            glide(&l.plane.moving, 0.0, to.round(), None)?;
        } else if was.map(|w| w.0) != Some(want.0) {
            // The picture has another beginning now, so the movement goes on from there.
            go(&l.plane.moving, h!("Offset.Y"), Some(from), to.round(), self.motion.retreat(), Duration::ZERO)?;
            self.hover = None;
        } else {
            go(&l.plane.moving, h!("Offset.Y"), None, to.round(), self.motion.retreat(), Duration::ZERO)?;
        }
        let all = l.rows as f32 * l.row;
        if all > l.area.h + 0.5 {
            let h = (l.area.h * l.area.h / all).max(28.0);
            let top = (l.area.h - h) * (y / most(l.rows, l.row, l.area.h));
            l.bar.go(px(rect(l.area.w - BAR - 2.0, top, BAR, h), k), BAR / 2.0 * k, self.motion.retreat(), self.motion.popover())?;
        } else {
            l.bar.hide(Duration::ZERO)?;
        }
        Ok(())
    }
    fn scroll_to(&mut self, id: Id, y: f32, at_once: bool) {
        let on = self.motion.retreat().filter(|_| !at_once);
        let Some(l) = self.lists.get_mut(id) else { return };
        let y = y.clamp(0.0, most(l.rows, l.row, l.area.h));
        if y == l.y.target() {
            return;
        }
        l.y.go(Instant::now(), y, on);
        if self.paint_rows(id, false).is_err() {
            self.paint.push(Paint::All);
        }
        self.tell();
    }
    fn paint_sheet(&mut self) -> Result<()> {
        let Some((w, h)) = self.app.sheet() else {
            self.drop_sheet();
            return Ok(());
        };
        let k = self.scale;
        let (w, h) = (w.min(self.size.0 - 24.0), h.min(self.size.1 - 24.0));
        let r = rect(((self.size.0 - w) / 2.0).round(), ((self.size.1 - h) * 0.4).round(), w, h);
        let fresh = self.sheet.is_none();
        if fresh {
            let plane = Plane::new(&self.gfx, &self.c)?;
            let veil = self.gfx.compositor.CreateSpriteVisual()?;
            veil.SetBrush(&self.brush(Color::BLACK.alpha(if self.c.dark { 0.45 } else { 0.25 }))?)?;
            let kids = self.base.holder.Children()?;
            kids.InsertAtTop(&veil)?;
            kids.InsertAtTop(&plane.holder)?;
            self.shut_menu();
            self.sheet = Some(Sheet { plane, veil, r });
            (self.hover, self.tab) = (None, None);
        }
        let Some(s) = &mut self.sheet else { return Ok(()) };
        s.r = r;
        s.veil.SetSize(Vector2 { X: (self.size.0 * k).ceil(), Y: (self.size.1 * k).ceil() })?;
        s.plane.place(px(r, k))?;
        let mut out = Out::default();
        let (app, c, active, fields, field) = (&self.app, self.c, self.active, &self.fields, self.field);
        s.plane.layer.paint(w, h, k, |p| draw_sheet(app, &mut Ui { p, c, active, most: false, fields, field, out: &mut out }))?;
        s.plane.out = out;
        if fresh {
            let t = self.motion.content_out();
            fade(&s.veil, Some(0.0), 1.0, t, Duration::ZERO)?;
            fade(&s.plane.holder, Some(0.0), 1.0, t, Duration::ZERO)?;
        }
        Ok(())
    }
    fn drop_sheet(&mut self) {
        if let Some(s) = self.sheet.take() {
            if let Ok(kids) = self.base.holder.Children() {
                let _ = kids.Remove(&s.veil);
                let _ = kids.Remove(&s.plane.holder);
            }
            (self.hover, self.tab) = (None, None);
        }
    }
    /// Where the fields are: on the sheet while there is one. With the place of that surface in the window.
    fn front(&self) -> (&Out<A::Act>, f32, f32) {
        self.sheet.as_ref().map_or((&self.base.out, 0.0, 0.0), |s| (&s.plane.out, s.r.x, s.r.y))
    }
    fn place_caret(&mut self) -> Result<()> {
        let (front, dx, dy) = self.front();
        let at = front.caret.filter(|_| self.active).map(|r| rect(r.x + dx, r.y + dy, r.w, r.h));
        self.caret.SetIsVisible(at.is_some())?;
        if let Some(r) = at {
            let r = px(r, self.scale);
            glide(&self.caret, r.x.round(), r.y.round(), None)?;
            self.caret.SetSize(Vector2 { X: r.w.round().max(1.0), Y: r.h.round() })?;
            // Input methods put their own window here.
            use windows::Win32::UI::Input::Ime::*;
            unsafe {
                let c = ImmGetContext(hwnd(self.window));
                if !c.is_invalid() {
                    let form = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: r.x as i32, y: r.y as i32 }, ..Default::default() };
                    let _ = ImmSetCompositionWindow(c, &form);
                    let _ = ImmReleaseContext(hwnd(self.window), c);
                }
            }
        }
        // What Windows asks about the frame is answered from here, also while the window is busy.
        let k = self.scale;
        let out = &self.base.out;
        EDGE.with_borrow_mut(|e| {
            e.caption = px(out.caption.unwrap_or_default(), k);
            e.most = out.spots.iter().find(|s| s.act == Hit::Most).map(|s| px(s.r, k)).unwrap_or_default();
            e.holes = out.spots.iter().filter(|s| s.act != Hit::Most).map(|s| px(s.r, k)).collect();
        });
        Ok(())
    }

    // The way through with Tab, and what a screen reader is told.

    fn place_ring(&mut self) -> Result<()> {
        let (front, dx, dy) = self.front();
        let at = self.tab.and_then(|i| front.spots.get(i)).filter(|_| self.active).map(|s| rect(s.r.x + dx, s.r.y + dy, s.r.w, s.r.h));
        match at {
            Some(r) => self.ring.go(px(r.inset(-2.0, -2.0), self.scale), 11.0 * self.scale, self.motion.follow(), Duration::ZERO),
            None => self.ring.hide(Duration::ZERO),
        }
    }
    fn step(&mut self, back: bool) {
        let front = self.front().0;
        // The buttons of the window have keys of their own.
        let ways: Vec<usize> = front.spots.iter().enumerate().filter(|s| matches!(s.1.act, Hit::Act(_) | Hit::Field(_))).map(|s| s.0).collect();
        let here = ways.iter().position(|i| self.tab == Some(*i) || matches!(front.spots[*i].act, Hit::Field(f) if self.field == Some(f)));
        let n = ways.len();
        let next = match (here, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n.saturating_sub(1),
        };
        let Some(&to) = ways.get(next) else { return };
        let act = front.spots[to].act.clone();
        // A field shows by itself that it has the keyboard.
        (self.field, self.tab) = if let Hit::Field(f) = act { (Some(f), None) } else { (None, Some(to)) };
        if let Some(f) = self.field {
            self.fields.entry(f).or_default().select_all();
        }
        self.paint.push(Paint::All);
    }
    fn press(&mut self, s: Spot<A::Act>, how: How) {
        let show = |how| {
            let _ = unsafe { ShowWindow(hwnd(self.window), how) };
        };
        match s.act {
            Hit::Act(act) => {
                self.shut_menu();
                self.call(|a, cx| a.act(act, how, cx));
            }
            _ if how.button != Button::Left => {}
            Hit::Close => self.close(),
            Hit::Least => show(SW_MINIMIZE),
            Hit::Most => show(if unsafe { IsZoomed(hwnd(self.window)) }.as_bool() { SW_RESTORE } else { SW_MAXIMIZE }),
            Hit::Field(_) => {}
        }
    }
    /// The places of a list with their rows, each with its number in its row.
    fn rows(l: &List<A::Act>) -> impl Iterator<Item = (usize, usize, &Spot<A::Act>)> {
        let first = l.now.map_or(0, |n| n.0);
        let mut last = (usize::MAX, 0);
        l.plane.out.spots.iter().map(move |s| {
            let row = first + (s.r.cy() / l.row).max(0.0) as usize;
            last = if last.0 == row { (row, last.1 + 1) } else { (row, 0) };
            (row, last.1, s)
        })
    }
    fn row_name(&self, id: Id, row: usize) -> String {
        self.lists.get(id).and_then(|l| Self::rows(l).find(|r| r.0 == row)).map_or(String::new(), |r| r.2.label.clone())
    }
    /// Every place that can be reached now.
    fn places(&self) -> Vec<Reach<A::Act>> {
        let mut v = vec![];
        if let Some(m) = &self.menu {
            let there = |r: Rect| rect(r.x + m.r.x, r.y + m.r.y, r.w, r.h);
            return m.plane.out.spots.iter().enumerate().map(|(i, s)| Reach { id: uia::plain(i), parent: 0, r: there(s.r), hidden: false, spot: s.clone() }).collect();
        }
        let (front, dx, dy) = self.front();
        for (i, s) in front.spots.iter().enumerate() {
            v.push(Reach { id: uia::plain(i), parent: 0, r: rect(s.r.x + dx, s.r.y + dy, s.r.w, s.r.h), hidden: false, spot: s.clone() });
        }
        if self.sheet.is_none() {
            // In the order in which they were announced.
            for (no, at) in self.base.out.lists.iter().enumerate() {
                let Some(l) = self.lists.get(at.id) else { continue };
                let top = l.now.map_or(0.0, |n| n.0 as f32 * l.row) - l.y.target();
                for (row, nth, s) in Self::rows(l) {
                    let r = rect(s.r.x + l.area.x, s.r.y + l.area.y + top, s.r.w, s.r.h);
                    let hidden = r.bottom() <= l.area.y || r.y >= l.area.bottom();
                    v.push(Reach { id: uia::row(no, row, nth), parent: uia::list(no), r, hidden, spot: s.clone() });
                }
            }
        }
        v
    }
    fn tell(&self) {
        if !uia::wanted() {
            return;
        }
        let k = self.scale;
        let mut s = uia::Snap { title: self.app.title(), ..Default::default() };
        if self.menu.is_none() && self.sheet.is_none() {
            for (no, at) in self.base.out.lists.iter().enumerate() {
                s.nodes.push(Node { id: uia::list(no), parent: 0, name: String::new(), role: Role::List, r: px(at.area, k), text: None, hidden: false });
            }
        }
        for Reach { id, parent, r, hidden, spot } in self.places() {
            let field = if let Hit::Field(f) = spot.act { Some(f) } else { None };
            if self.menu.is_none() && (field.is_some() && field == self.field || self.tab.is_some_and(|t| uia::plain(t) == id)) {
                s.focus = id;
            }
            let role = if field.is_some() {
                Role::Field
            } else if parent != 0 {
                Role::Row
            } else {
                Role::Button
            };
            let text = field.map(|f| self.fields.get(f).map_or(String::new(), |t| t.text.clone()));
            s.nodes.push(Node { id, parent, name: spot.label, role, r: px(r, k), text, hidden });
        }
        uia::publish(self.window, s);
    }
    fn asked(&mut self, id: usize, a: Asked) {
        let Some(Reach { r, spot, .. }) = self.places().into_iter().find(|p| p.id == id) else { return };
        match (a, &spot.act) {
            (Asked::Text(t), Hit::Field(f)) => {
                let f = *f;
                let was = self.fields.get(f).map_or(String::new(), |t| t.text.clone());
                self.fields.entry(f).or_default().set(&t);
                self.edited(f, was);
            }
            (Asked::Text(_), _) => {}
            (Asked::Press, _) => self.press(spot, How { at: (r.x, r.bottom()), ..Default::default() }),
        }
    }

    // Menus.

    fn open(&mut self, at: (f32, f32), items: Vec<Item<A::Act>>) -> Result<()> {
        self.shut_menu();
        let wide = items.iter().map(|i| match i {
            Item::Act { label, hint, .. } => self.gfx.shared.measure(label, 13.0, 400, None).0 + self.gfx.shared.measure(hint, 12.0, 400, None).0 + if hint.is_empty() { 0.0 } else { 26.0 },
            Item::Off(l) => self.gfx.shared.measure(l, 13.0, 400, None).0,
            Item::Line => 0.0,
        });
        let w = (wide.fold(0f32, f32::max) + 64.0).clamp(160.0, 380.0);
        let h = 12.0 + items.iter().map(|i| if matches!(i, Item::Line) { MENU_LINE } else { MENU_ROW }).sum::<f32>();
        // Inside the window, next to the pointer, on the side with room.
        let x = if at.0 + w + 8.0 > self.size.0 { (at.0 - w).max(8.0) } else { at.0 };
        let y = if at.1 + h + 8.0 > self.size.1 { (self.size.1 - h - 8.0).max(8.0) } else { at.1 };
        let plane = Plane::new(&self.gfx, &self.c)?;
        plane.holder.SetOpacity(0.0)?;
        self.base.holder.Children()?.InsertAtTop(&plane.holder)?;
        self.menu = Some(Menu { plane, items, r: rect(x, y, w, h), chosen: None });
        self.paint_menu()?;
        if let Some(m) = &self.menu {
            fade(&m.plane.holder, Some(0.0), 1.0, self.motion.content_out(), Duration::ZERO)?;
        }
        Ok(())
    }
    fn paint_menu(&mut self) -> Result<()> {
        let k = self.scale;
        let (c, fields) = (self.c, &self.fields);
        let Some(m) = &mut self.menu else { return Ok(()) };
        m.plane.place(px(m.r, k))?;
        let mut out = Out::default();
        let (items, chosen) = (&m.items, m.chosen);
        m.plane.layer.paint(m.r.w, m.r.h, k, |p| {
            let whole = p.area();
            let round = if c.design.classic() { 12.0 } else { c.design.kit().row + 6.0 };
            p.fill(whole, round, c.solid);
            p.stroke(whole, round, 1.0, c.line);
            let mut ui = Ui { p, c, active: true, most: false, fields, field: None, out: &mut out };
            let mut a = whole.inset(6.0, 6.0);
            for (i, item) in items.iter().enumerate() {
                match item {
                    Item::Line => ui.p.fill(a.cut_top(MENU_LINE).inset(8.0, (MENU_LINE - 1.0) / 2.0), 0.0, c.line),
                    Item::Off(l) => ui.text(l, a.cut_top(MENU_ROW).inset(34.0, 0.0), 13.0, 400, c.faint),
                    Item::Act { glyph, label, hint, act } => {
                        let r = a.cut_top(MENU_ROW);
                        if chosen == Some(i) {
                            ui.p.fill(r, if ui.classic() { 10.0 } else { round - 6.0 }, if ui.classic() { c.track } else { ui.chosen() });
                        }
                        if let Some(g) = glyph {
                            ui.p.icon(*g, rect(r.x + 8.0, r.y, 20.0, r.h), 14.0, c.dim);
                        }
                        ui.text(label, rect(r.x + 34.0, r.y, r.w - 40.0, r.h), 13.0, 400, c.text);
                        ui.right(hint, r.inset(12.0, 0.0), 12.0, 400, c.faint);
                        ui.spot(r, label, None, act.clone());
                    }
                }
            }
        })?;
        m.plane.out = out;
        self.tell();
        Ok(())
    }
    fn shut_menu(&mut self) {
        if let Some(m) = self.menu.take() {
            let _ = self.base.holder.Children().and_then(|c| c.Remove(&m.plane.holder));
            self.hover = None;
        }
    }
    fn menu_key(&mut self, k: Key) {
        let Some(m) = &mut self.menu else { return };
        let all: Vec<usize> = m.items.iter().enumerate().filter(|i| matches!(i.1, Item::Act { .. })).map(|i| i.0).collect();
        let at = m.chosen.and_then(|c| all.iter().position(|i| *i == c));
        match VIRTUAL_KEY(k.code) {
            VK_ESCAPE | VK_LEFT => self.shut_menu(),
            VK_DOWN if !all.is_empty() => m.chosen = Some(all[at.map_or(0, |i| (i + 1) % all.len())]),
            VK_UP if !all.is_empty() => m.chosen = Some(all[at.map_or(all.len() - 1, |i| (i + all.len() - 1) % all.len())]),
            VK_RETURN | VK_SPACE => {
                if let Some(Item::Act { act, .. }) = m.chosen.and_then(|i| m.items.get(i)).cloned() {
                    let how = How { at: (m.r.x, m.r.y), ..Default::default() };
                    self.shut_menu();
                    self.call(|a, cx| a.act(act, how, cx));
                }
                return;
            }
            _ => {}
        }
        let _ = self.paint_menu();
    }

    // The mouse.

    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (x / self.scale, y / self.scale)
    }
    /// What can be clicked here, and where that is on its surface.
    fn hit(&self, p: (f32, f32)) -> Option<(On, Spot<A::Act>)> {
        let find = |o: &Out<A::Act>, x: f32, y: f32| o.spots.iter().rev().find(|s| s.r.contains(x, y)).cloned();
        if let Some(m) = &self.menu {
            return m.r.contains(p.0, p.1).then(|| find(&m.plane.out, p.0 - m.r.x, p.1 - m.r.y)).flatten().map(|s| (On::Menu, s));
        }
        let base = find(&self.base.out, p.0, p.1).map(|s| (On::Base, s));
        if let Some(s) = &self.sheet {
            if s.r.contains(p.0, p.1) {
                return find(&s.plane.out, p.0 - s.r.x, p.1 - s.r.y).map(|s| (On::Sheet, s));
            }
            // The window itself can still be closed and moved out of the way.
            return base.filter(|b| matches!(b.1.act, Hit::Least | Hit::Most | Hit::Close));
        }
        if let Some(id) = self.under(p) {
            let l = &self.lists[id];
            {
                let top = l.now.map_or(0.0, |n| n.0 as f32 * l.row);
                if let Some(s) = find(&l.plane.out, p.0 - l.area.x, p.1 - l.area.y + l.y.value(Instant::now()) - top) {
                    return Some((On::List(id), s));
                }
            }
            if l.float.is_some() {
                // Beside its buttons there is glass, and what lies under it is not meant.
                return None;
            }
        }
        base
    }
    fn plane(&self, on: On) -> Option<&Plane<A::Act>> {
        match on {
            On::Base => Some(&self.base),
            On::List(id) => self.lists.get(id).map(|l| &l.plane),
            On::Sheet => self.sheet.as_ref().map(|s| &s.plane),
            On::Menu => self.menu.as_ref().map(|m| &m.plane),
        }
    }
    /// Light up what is under the pointer.
    fn point(&mut self, p: Option<(f32, f32)>) {
        let hit = p.filter(|_| self.press.as_ref().is_none_or(|q| !q.dragged)).and_then(|p| self.hit(p));
        if let Some((On::Menu, s)) = &hit {
            let Some(m) = &mut self.menu else { return };
            let i = m.items.iter().position(|i| matches!((i, &s.act), (Item::Act { act, .. }, Hit::Act(a)) if act == a));
            if i != m.chosen {
                m.chosen = i;
                let _ = self.paint_menu();
            }
        }
        let text = matches!(hit, Some((_, Spot { act: Hit::Field(_), .. })));
        if p.is_some() {
            unsafe {
                if self.unseen.is_some() {
                    SetCursor(None);
                } else if let Ok(c) = LoadCursorW(None, if text { IDC_IBEAM } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
            }
        }
        let lit = hit.and_then(|(on, s)| Some((on, s.r, s.glow?)));
        let now = lit.map(|l| (l.0, l.1));
        if now == self.hover {
            return;
        }
        let (k, m) = (self.scale, self.motion);
        if let Some((on, _)) = self.hover.filter(|h| now.is_none_or(|n| n.0 != h.0)) {
            if let Some(p) = self.plane(on) {
                let _ = p.glow.hide(m.popover());
            }
        }
        if let Some((on, r, q)) = lit {
            if let Some(p) = self.plane(on) {
                let _ = p.glow.go(px(r, k), q * k, m.follow(), m.content_out());
            }
        }
        self.hover = now;
    }
    fn down(&mut self, button: Button, double: bool, p: (f32, f32)) {
        let hit = self.hit(p);
        if self.menu.is_some() && !matches!(hit, Some((On::Menu, _))) {
            self.shut_menu();
            self.point(Some(p));
            return;
        }
        if hit.is_none() && self.sheet.as_ref().is_some_and(|s| !s.r.contains(p.0, p.1)) {
            return self.call(|a, cx| a.leave_sheet(cx));
        }
        // The bar of a list is easier to catch than it looks.
        let bar = self.lists.iter().filter(|_| self.sheet.is_none()).find_map(|(id, l)| {
            let near = rect(l.area.right() - 14.0, l.area.y, 14.0, l.area.h).contains(p.0, p.1);
            let b = l.bar.at().filter(|_| near)?.scale(1.0 / self.scale);
            let y = p.1 - l.area.y;
            Some((*id, if y >= b.y && y <= b.bottom() { y - b.y } else { b.h / 2.0 }))
        });
        if let (Some(b), Button::Left) = (bar, button) {
            self.held = Some(b);
            return self.pull(p);
        }
        let spot = hit.map(|h| h.1);
        if self.tab.take().is_some() {
            self.paint.push(Paint::All);
        }
        if let (Some(Spot { act: Hit::Field(id), .. }), Button::Left) = (&spot, button) {
            let id = *id;
            let was = self.field.replace(id);
            if double {
                self.fields.entry(id).or_default().select_all();
            } else {
                self.place(id, p.0, was == Some(id) && mods().shift);
                self.selecting = true;
            }
            self.paint.push(Paint::All);
        } else if self.field.is_some() {
            self.field = None;
            self.paint.push(Paint::All);
        }
        self.press = Some(Press { at: p, spot, button, double, dragged: false });
    }
    /// Put the caret of a field at `x`.
    fn place(&mut self, id: Id, x: f32, select: bool) {
        let (front, dx, _) = self.front();
        let Some((_, r, size)) = front.edits.iter().find(|e| e.0 == id).copied() else { return };
        let x = x - dx;
        let t = self.fields.entry(id).or_default();
        t.place(self.gfx.shared.char_at(&t.text, size, 400, x - r.x), select);
    }
    fn pull(&mut self, p: (f32, f32)) {
        let Some((id, grip)) = self.held else { return };
        let Some(l) = self.lists.get(id) else { return };
        let Some(h) = l.bar.at().map(|b| b.h / self.scale) else { return };
        let share = (p.1 - l.area.y - grip) / (l.area.h - h).max(1.0);
        self.scroll_to(id, share * most(l.rows, l.row, l.area.h), true);
    }
    fn moved(&mut self, p: (f32, f32)) {
        // Windows also tells of a move when only what lies under the pointer has changed.
        if self.unseen.is_some_and(|u| (p.0 - u.0).hypot(p.1 - u.1) < 2.0) {
            return;
        }
        self.unseen = None;
        let still = self.pointer.0 == Some(p);
        self.pointer = (Some(p), Instant::now());
        if !still {
            self.call_for(Paint::Nothing, |a, cx| a.moved(Some(p), cx));
        }
        if self.held.is_some() {
            return self.pull(p);
        }
        if let (true, Some(f)) = (self.selecting, self.field) {
            self.place(f, p.0, true);
            return self.paint.push(Paint::All);
        }
        if let Some(q) = self.press.as_mut().filter(|q| q.button == Button::Left) {
            let far = (p.0 - q.at.0).hypot(p.1 - q.at.1) > TRAVEL;
            if q.dragged || far {
                let phase = if std::mem::replace(&mut q.dragged, true) { Phase::Move } else { Phase::Begin };
                self.point(None);
                return self.drag(phase, p);
            }
        }
        self.point(Some(p));
    }
    fn drag(&mut self, phase: Phase, at: (f32, f32)) {
        let act = |s: &Spot<A::Act>| if let Hit::Act(a) = &s.act { Some(a.clone()) } else { None };
        let Some(q) = &self.press else { return };
        let (from, first) = (q.at, q.spot.as_ref().and_then(act));
        let over = self.hit(at).and_then(|h| act(&h.1));
        self.call(|a, cx| a.drag(Drag { phase, act: first, over, from, at }, cx));
    }
    fn up(&mut self, button: Button, p: (f32, f32)) {
        self.held = None;
        self.selecting = false;
        let Some(q) = self.press.as_ref().filter(|q| q.button == button) else { return };
        if q.dragged {
            self.drag(Phase::End(true), p);
            self.press = None;
            return self.point(Some(p));
        }
        let (double, spot) = (q.double, q.spot.clone());
        self.press = None;
        // Only what was pressed can be released.
        let now = self.hit(p).map(|h| h.1);
        let Some(s) = spot.filter(|s| now.is_some_and(|n| n.act == s.act)) else { return };
        self.press(s, How { button, double, mods: mods(), at: p });
    }
    fn wheel(&mut self, by: f32, p: (f32, f32)) {
        self.shut_menu();
        if self.sheet.is_some() {
            return;
        }
        if let Some((id, y)) = self.under(p).filter(|id| self.lists[id].float.is_none()).map(|id| (id, self.lists[id].y.target())) {
            self.scroll_to(id, y - by * NOTCH, false);
        } else {
            self.call(|a, cx| {
                if !a.wheel(by, p, mods(), cx) {
                    cx.still();
                }
            });
        }
        self.hover = None;
    }

    // The keyboard.

    fn key(&mut self, k: Key) {
        if self.menu.is_some() {
            return self.menu_key(k);
        }
        if let Some(id) = self.field {
            if self.edit(id, k) {
                return;
            }
        }
        if self.sheet.is_some() && k.code == VK_ESCAPE.0 {
            return self.call(|a, cx| a.leave_sheet(cx));
        }
        if let Some(i) = self.tab.filter(|_| matches!(VIRTUAL_KEY(k.code), VK_RETURN | VK_SPACE)) {
            let (front, dx, dy) = self.front();
            if let Some(s) = front.spots.get(i).cloned() {
                let at = (s.r.x + dx, s.r.bottom() + dy);
                return self.press(s, How { mods: k.mods, at, ..Default::default() });
            }
        }
        let mut used = false;
        self.call(|a, cx| {
            used = a.key(k, cx);
            if !used {
                cx.still();
            }
        });
        if !used && VIRTUAL_KEY(k.code) == VK_TAB && !k.mods.ctrl && !k.mods.alt {
            return self.step(k.mods.shift);
        }
        if !used && (self.field.is_some() || self.tab.is_some()) && k.code == VK_ESCAPE.0 {
            (self.field, self.tab) = (None, None);
            self.paint.push(Paint::All);
        }
    }
    /// A key for the field. `false` when it means nothing there.
    fn edit(&mut self, id: Id, k: Key) -> bool {
        let m = k.mods;
        let window = self.window;
        let t = self.fields.entry(id).or_default();
        let was = t.text.clone();
        let copy = |s: String| s.is_empty() || clipboard::write(window, &Clip::Text(s));
        match (VIRTUAL_KEY(k.code), m.ctrl) {
            _ if m.alt => return false,
            (VK_LEFT, c) => t.go(if c { Move::WordLeft } else { Move::Left }, m.shift),
            (VK_RIGHT, c) => t.go(if c { Move::WordRight } else { Move::Right }, m.shift),
            (VK_HOME, _) => t.go(Move::Start, m.shift),
            (VK_END, _) => t.go(Move::End, m.shift),
            (VK_BACK, c) => t.delete(if c { Move::WordLeft } else { Move::Left }),
            (VK_DELETE, c) => t.delete(if c { Move::WordRight } else { Move::Right }),
            (VK_A, true) => t.select_all(),
            (VK_C, true) => drop(copy(t.selected())),
            (VK_X, true) => {
                if t.selection().0 != t.selection().1 && copy(t.selected()) {
                    t.delete(Move::Left);
                }
            }
            (VK_V, true) => {
                if let Some(Clip::Text(s)) = clipboard::read(window) {
                    t.insert(&s);
                }
            }
            _ => return false,
        }
        self.edited(id, was);
        true
    }
    fn edited(&mut self, id: Id, was: String) {
        self.paint.push(Paint::All);
        let text = self.fields.get(id).map_or(String::new(), |t| t.text.clone());
        if text != was {
            self.call(|a, cx| a.typed(id, &text, cx));
        }
    }
    fn char(&mut self, c: char) {
        let Some(id) = self.field.filter(|_| !c.is_control() && self.menu.is_none()) else { return };
        let t = self.fields.entry(id).or_default();
        let was = t.text.clone();
        t.insert(c.encode_utf8(&mut [0; 4]));
        self.edited(id, was);
    }

    fn event(&mut self, e: Ev) {
        if self.done {
            return;
        }
        match e {
            Ev::Move(x, y) => self.moved(self.at(x, y)),
            Ev::Leave => {
                (self.pointer.0, self.unseen) = (None, None);
                self.point(None);
                self.call_for(Paint::Nothing, |a, cx| a.moved(None, cx));
            }
            Ev::Down(b, double, x, y) => self.down(b, double, self.at(x, y)),
            Ev::Up(b, x, y) => self.up(b, self.at(x, y)),
            Ev::Lost => {
                (self.held, self.selecting) = (None, false);
                if self.press.as_ref().is_some_and(|p| p.dragged) {
                    let at = self.pointer.0.unwrap_or_default();
                    self.drag(Phase::End(false), at);
                }
                self.press = None;
            }
            Ev::Wheel(by, x, y) => self.wheel(by, self.at(x, y)),
            Ev::Key(k) => self.key(k),
            Ev::Char(c) => self.char(c),
            Ev::Size => {
                self.measure();
                self.shut_menu();
                self.paint.push(Paint::All);
            }
            // Windows says so for many things that do not concern us, and dressing anew closes an open menu.
            Ev::Settings if look(None) == self.worn => {}
            Ev::Dpi | Ev::Settings => {
                let _ = self.restyle();
                self.measure();
            }
            Ev::Active(on) => {
                self.active = on;
                if !on {
                    self.shut_menu();
                }
                self.call(|a, cx| a.active(on, cx));
            }
            Ev::Shown(on) => self.call(|a, cx| a.shown(on, cx)),
            Ev::Dropped(files, x, y) => {
                let at = self.at(x, y);
                let over = self.hit(at).and_then(|h| if let Hit::Act(a) = h.1.act { Some(a) } else { None });
                self.call(|a, cx| a.dropped(files, over, cx));
            }
            Ev::Close => self.close(),
            Ev::Wake => {}
            Ev::Rest => self.rest(),
            Ev::Quiet => self.link.waiting.lock().unwrap().clear(),
            Ev::Told => self.tell(),
            Ev::Ask(id, a) => self.asked(id, a),
        }
    }
    fn rest(&self) {
        let window = self.window;
        let taken = move || drop(unsafe { PostMessageW(Some(hwnd(window)), TAKEN, WPARAM(0), LPARAM(0)) });
        if self.gfx.compositor.RequestCommitAsync().and_then(|c| c.when(move |_| taken())).is_err() {
            taken();
        }
    }
    fn turn(&mut self) {
        self.link.woken.store(false, Relaxed);
        while let Ok(m) = self.rx.try_recv() {
            note(|| "a message from a thread".into(), || self.call(|a, cx| a.message(m, cx)));
        }
        let now = Instant::now();
        while let Some(i) = self.timers.iter().position(|t| t.0 <= now) {
            let m = self.timers.swap_remove(i).1;
            self.call(|a, cx| a.message(m, cx));
        }
        note(|| "painting".into(), || self.settle());
        if self.done {
            return;
        }
        let gone = |l: &(Instant, ContainerVisual)| l.0 <= now;
        for l in self.leaving.extract_if(.., |l| gone(l)) {
            let _ = self.base.holder.Children().and_then(|c| c.Remove(&l.1));
        }
        unsafe {
            match self.timers.iter().map(|t| t.0).chain(self.leaving.iter().map(|l| l.0)).min() {
                Some(t) => {
                    SetTimer(Some(hwnd(self.window)), TIMER, t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1, None);
                }
                None => drop(KillTimer(Some(hwnd(self.window)), TIMER)),
            }
        }
    }
}

fn draw_sheet<A: App>(app: &A, ui: &mut Ui<A::Act>) {
    let r = ui.area();
    let round = if ui.classic() { 16.0 } else { ui.kit().panel };
    ui.p.fill(r, round, ui.c.solid);
    ui.p.stroke(r, round, 1.0, ui.c.line);
    app.draw_sheet(r, ui);
}
fn mods() -> Mods {
    let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    Mods { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU) }
}
pub(crate) fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| {
        // Only where the pointer is now matters.
        if matches!((&e, q.back()), (Ev::Move(..), Some(Ev::Move(..))) | (Ev::Size, Some(Ev::Size))) {
            q.pop_back();
        }
        q.push_back(e);
    });
    // Also while Windows runs a loop of its own, as it does during resizing.
    let pump = PUMP.with_borrow(|p| p.clone());
    if let Some(p) = pump {
        p();
    }
}
fn frame(h: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

unsafe extern "system" fn noted(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    note(|| format!("message {m:#x}"), || unsafe { proc(h, m, w, l) })
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let (fx, fy) = (x as f32, y as f32);
        let inside = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = ScreenToClient(h, &mut p);
            (p.x as f32, p.y as f32)
        };
        let side = || if (w.0 >> 16) & 0xffff == 1 { Button::Back } else { Button::Forward };
        let down = |b, double| {
            SetCapture(h);
            push(Ev::Down(b, double, fx, fy));
        };
        let up = |b| {
            // Windows says `WM_CAPTURECHANGED` before this returns. That is not the mouse being taken away: the press still
            // waits for its release, and would be forgotten.
            LETTING_GO.set(true);
            let _ = ReleaseCapture();
            LETTING_GO.set(false);
            push(Ev::Up(b, fx, fy));
        };
        match m {
            // All of it is inside.
            WM_NCCALCSIZE if FULL.get() => return LRESULT(0),
            WM_NCCALCSIZE if w.0 != 0 => {
                // The frame stays at the sides, where the window is resized; the caption is ours.
                let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                let r = DefWindowProcW(h, m, w, l);
                p.rgrc[0].top = if IsZoomed(h).as_bool() { top + frame(h) } else { top };
                return r;
            }
            WM_NCHITTEST if FULL.get() => return LRESULT(HTCLIENT as isize),
            WM_NCHITTEST => {
                let r = DefWindowProcW(h, m, w, l);
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let (cx, cy) = inside(x, y);
                let e = EDGE.with_borrow(|e| e.clone());
                let hit = if e.most.contains(cx, cy) {
                    // Windows shows its layouts over it.
                    HTMAXBUTTON
                } else if e.holes.iter().any(|r| r.contains(cx, cy)) {
                    HTCLIENT
                } else if cy < frame(h) as f32 * 0.7 && !IsZoomed(h).as_bool() {
                    HTTOP
                } else if e.caption.contains(cx, cy) {
                    HTCAPTION
                } else {
                    HTCLIENT
                };
                return LRESULT(hit as isize);
            }
            WM_NCMOUSEMOVE => {
                let (cx, cy) = inside(x, y);
                push(Ev::Move(cx, cy));
            }
            WM_NCMOUSELEAVE => push(Ev::Leave),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 as u32 == HTMAXBUTTON => {
                let (cx, cy) = inside(x, y);
                push(Ev::Down(Button::Left, false, cx, cy));
                return LRESULT(0);
            }
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
                let (cx, cy) = inside(x, y);
                push(Ev::Up(Button::Left, cx, cy));
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if !WATCHED.replace(true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                push(Ev::Move(fx, fy));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(false);
                push(Ev::Leave);
            }
            WM_LBUTTONDOWN => down(Button::Left, false),
            WM_LBUTTONDBLCLK => down(Button::Left, true),
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => down(Button::Right, false),
            WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => down(Button::Middle, false),
            WM_XBUTTONDOWN | WM_XBUTTONDBLCLK => {
                down(side(), false);
                return LRESULT(1);
            }
            WM_LBUTTONUP => up(Button::Left),
            WM_RBUTTONUP => up(Button::Right),
            WM_MBUTTONUP => up(Button::Middle),
            WM_XBUTTONUP => {
                up(side());
                return LRESULT(1);
            }
            // Also when a second button goes down, and then the mouse stays with us.
            WM_CAPTURECHANGED if !LETTING_GO.get() && l.0 != h.0 as isize => push(Ev::Lost),
            WM_MOUSEWHEEL => {
                let (cx, cy) = inside(x, y);
                push(Ev::Wheel((w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32, cx, cy));
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => return LRESULT(1),
            WM_KEYDOWN | WM_SYSKEYDOWN if w.0 as u16 != VK_PROCESSKEY.0 => {
                push(Ev::Key(Key { code: w.0 as u16, mods: mods() }));
                // Alt+F4 and Alt+Space are for Windows.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
                return LRESULT(0);
            }
            WM_GETMINMAXINFO => {
                let i = &mut *(l.0 as *mut MINMAXINFO);
                let least = EDGE.with_borrow(|e| e.least);
                i.ptMinTrackSize = POINT { x: least.0, y: least.1 };
                return LRESULT(0);
            }
            WM_SIZE => {
                match w.0 as u32 {
                    SIZE_MINIMIZED => push(Ev::Shown(false)),
                    how => {
                        push(Ev::Size);
                        if how == SIZE_RESTORED || how == SIZE_MAXIMIZED {
                            push(Ev::Shown(true));
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_PAINT => {
                // There is nothing to paint in the usual way.
                let _ = ValidateRect(Some(h), None);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                push(Ev::Dpi);
                return LRESULT(0);
            }
            WM_ACTIVATE => push(Ev::Active(w.0 & 0xffff != WA_INACTIVE as usize)),
            WM_SETTINGCHANGE => push(Ev::Settings),
            WM_DROPFILES => {
                let d = HDROP(w.0 as _);
                let mut p = POINT::default();
                let _ = DragQueryPoint(d, &mut p);
                let files = clipboard::dropped(d);
                DragFinish(d);
                push(Ev::Dropped(files, p.x as f32, p.y as f32));
                return LRESULT(0);
            }
            WM_CLOSE => {
                push(Ev::Close);
                return LRESULT(0);
            }
            WM_GETOBJECT => {
                if let Some(r) = uia::answer(h, w, l) {
                    return r;
                }
            }
            WM_DESTROY => {
                uia::forget(util::id(h));
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WAKE => {
                push(Ev::Wake);
                return LRESULT(0);
            }
            REST => {
                push(Ev::Rest);
                return LRESULT(0);
            }
            TAKEN => {
                SetTimer(Some(h), QUIET, QUIET_MS, None);
                return LRESULT(0);
            }
            WM_TIMER if w.0 == QUIET => {
                let _ = KillTimer(Some(h), QUIET);
                push(Ev::Quiet);
                return LRESULT(0);
            }
            WM_TIMER if w.0 == TIMER => {
                push(Ev::Wake);
                return LRESULT(0);
            }
            // The dock has found another colour in the wallpaper.
            _ if m == LOOK.get() && m != 0 => {
                push(Ev::Settings);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

fn ready() -> Result<windows::System::DispatcherQueueController> {
    unsafe {
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })
    }
}

/// Ask every window of ours to close, in whichever process it is.
pub fn close_all() {
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, CLASS, None) } {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        last = Some(h);
    }
}

/// Show the window and stay until it is closed. `make` gets the way for threads to reach it, and must not take long:
/// the window appears as soon as it returns, and what takes time arrives later as a message.
pub fn run<A: App>(o: Options, make: impl FnOnce(Link<A::Msg>) -> A) -> Result<()> {
    let _queue = ready()?;
    unsafe {
        windows::Win32::System::Ole::OleInitialize(None)?;
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(o.name));
        let me = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(noted),
            hInstance: me.into(),
            // The first icon of the program; there is none in tests.
            hIcon: LoadIconW(Some(me.into()), PCWSTR(1 as _)).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let l = look(None);
        let o = Options { size: crate::size(o.size), ..o };
        // Without a menu of the system Windows draws no buttons of its own, and snapping still works.
        let style = WS_OVERLAPPED | WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        let guess = GetDpiForSystem() as f32 / 96.0 * l.size;
        let h =
            CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, w!(""), style, CW_USEDEFAULT, CW_USEDEFAULT, (o.size.0 * guess) as i32, (o.size.1 * guess) as i32, None, None, Some(me.into()), None)?;
        // In the middle of its screen, and never larger than that.
        let k = GetDpiForWindow(h) as f32 / 96.0 * l.size;
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
        let (rw, rh) = (i.rcWork.right - i.rcWork.left, i.rcWork.bottom - i.rcWork.top);
        let (w, t) = (((o.size.0 * k) as i32).min(rw - 24), ((o.size.1 * k) as i32).min(rh - 24));
        EDGE.with_borrow_mut(|e| e.least = (((o.least.0 * k) as i32).min(w), ((o.least.1 * k) as i32).min(t)));
        let _ = SetWindowPos(h, None, i.rcWork.left + (rw - w) / 2, i.rcWork.top + (rh - t) / 2, w, t, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        LOOK.set(skew_platform::wallpaper::look_message());
        // One that runs as administrator hears nothing from the dock otherwise.
        let _ = ChangeWindowMessageFilterEx(h, LOOK.get(), MSGFLT_ALLOW, None);
        // The whole window is glass, not just a frame.
        let _ = DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
        DragAcceptFiles(h, true);

        let gfx = note(|| "the graphics card".into(), Gfx::new)?;
        skew_platform::ahead::read();
        let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let ground = gfx.compositor.CreateSpriteVisual()?;
        let base = Plane::new(&gfx, &l.c)?;
        let caret = gfx.compositor.CreateSpriteVisual()?;
        let behind = gfx.compositor.CreateSpriteVisual()?;
        root.Children()?.InsertAtTop(&behind)?;
        root.Children()?.InsertAtTop(&ground)?;
        root.Children()?.InsertAtTop(&base.holder)?;
        root.Children()?.InsertAtTop(&caret)?;
        let ring = Frame::new(&gfx, (8000.0, 8000.0), (2.0 * k).round(), l.c.accent)?;
        root.Children()?.InsertAtTop(&ring.visual)?;
        let rim = Frame::new(&gfx, (8000.0, 8000.0), k.round().max(1.0), l.c.rim)?;
        root.Children()?.InsertAtTop(&rim.visual)?;
        let (tx, rx) = channel();
        let window = util::id(h);
        let link = Link { tx, window, woken: Default::default(), waiting: Default::default() };
        let host = Rc::new(RefCell::new(Host {
            app: note(|| "making the app".into(), || make(link.clone())),
            gfx,
            window,
            _target: target,
            scale: k,
            size: o.size,
            c: l.c,
            motion: l.motion,
            glass: l.glass,
            worn: l.clone(),
            root,
            behind,
            ground,
            rim,
            base,
            caret,
            lists: HashMap::new(),
            leaving: vec![],
            before: None,
            unseen: None,
            stages: HashMap::new(),
            filled: 0,
            sheet: None,
            menu: None,
            fields: HashMap::new(),
            field: None,
            tab: None,
            ring,
            paint: vec![],
            hover: None,
            press: None,
            held: None,
            selecting: false,
            pointer: (None, Instant::now()),
            active: true,
            timers: vec![],
            link,
            rx,
            title: String::new(),
            first: true,
            done: false,
        }));
        QUEUE.with_borrow_mut(|q| q.clear());
        {
            let mut host = host.borrow_mut();
            host.restyle()?;
            host.measure();
        }
        let pump = {
            let host = host.clone();
            move || {
                // Busy: whoever is at it takes care of what has just been added.
                let Ok(mut host) = host.try_borrow_mut() else { return };
                loop {
                    while let Some(e) = QUEUE.with_borrow_mut(|q| q.pop_front()) {
                        host.event(e);
                    }
                    host.turn();
                    if QUEUE.with_borrow(|q| q.is_empty()) {
                        return;
                    }
                }
            }
        };
        slow::watch(window);
        note(|| "the first picture".into(), &pump);
        PUMP.set(Some(Rc::new(pump)));
        let mut m = MSG::default();
        while slow::rest(|| "waiting for a message".into(), || GetMessageW(&mut m, None, 0, 0)).as_bool() {
            let _ = note(|| "translating a key".into(), || TranslateMessage(&m));
            note(|| format!("dispatching {:#x}", m.message), || DispatchMessageW(&m));
        }
        PUMP.set(None);
    }
    Ok(())
}

/// A picture of the window as it would look, without one. `scroll`: how far its lists are down.
pub fn snapshot<A: App>(app: &A, size: (f32, f32), scale: f32, dark: bool, scroll: f32) -> Result<Pixels> {
    let _queue = ready()?;
    let l = look(Some(dark));
    let gfx = Gfx::new()?;
    gfx.shared.set_family(&l.font);
    gfx.shared.set_locale(i18n::tag());
    gfx.shared.set_skin(&l.c);
    let (c, fields) = (l.c, HashMap::new());
    let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
    let bgra = gfx.offscreen(w, h, scale, |p| {
        let whole = p.area();
        p.fill(whole, 0.0, c.solid);
        p.fill(whole, 0.0, c.tint.0);
        p.ground(whole, 0.0);
        let mut out = Out::default();
        app.draw(&mut Ui { p, c, active: true, most: false, fields: &fields, field: None, out: &mut out });
        for l in &out.lists {
            let y = scroll.min(most(l.rows, l.row, l.area.h));
            let (a, b) = block(l.rows, l.row, l.area.h, y, None);
            p.clip(l.area);
            if let Some(Float::Plate(r)) = l.float {
                p.fill(l.area, r, c.solid.alpha(0.9));
                p.stroke(l.area, r, 1.0, c.line);
            }
            p.inner(rect(l.area.x, l.area.y - y, l.area.w, l.rows as f32 * l.row), |p| {
                let mut rows = Out::default();
                let mut ui = Ui { p, c, active: true, most: false, fields: &fields, field: None, out: &mut rows };
                for i in a..b {
                    app.row(l.id, i, rect(0.0, i as f32 * l.row, l.area.w, l.row), &mut ui);
                }
            });
            p.unclip();
        }
        if let Some((w, h)) = app.sheet() {
            p.fill(whole, 0.0, Color::BLACK.alpha(if c.dark { 0.45 } else { 0.25 }));
            p.inner(rect(((whole.w - w) / 2.0).round(), ((whole.h - h) * 0.4).round(), w, h), |p| {
                draw_sheet(app, &mut Ui { p, c, active: true, most: false, fields: &fields, field: None, out: &mut Out::default() });
            });
        }
    })?;
    Ok(Pixels { w, h, bgra })
}
