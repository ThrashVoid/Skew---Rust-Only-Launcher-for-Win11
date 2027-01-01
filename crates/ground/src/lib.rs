#![cfg(windows)]
//! The desktop itself, for when Skew runs without Explorer: the wallpaper of Windows, the icons of the files on the desktop,
//! and what looks after the parts of Windows that are still needed (`platform/alone.rs`).
//!
//! `skew --ground <process>` is a process of its own. It is the second one that waits for the dock to end, next to the guard, so
//! that Explorer comes back even if both the dock and the guard are gone. It goes by itself once there is a taskbar again.
//!
//! The living wallpaper and the widgets hang below this window the way they hang below that of Explorer otherwise.
mod icon;
mod place;

use icon::Look;
use place::{Item, Kind};
use skew_core::i18n::tr;
use skew_core::swipes::Wish;
use skew_platform::alone::{self, ICON};
use skew_platform::util::{self, hwnd, id, Monitor};
use skew_platform::{disk, taskbar, touchpad, wallpaper};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Something changed in a folder.
const CHANGED: u32 = WM_APP + 2;
/// The items have been read, or a picture has arrived.
const NEWS: u32 = WM_APP + 3;
/// A menu or a drag has ended.
const FREE: u32 = WM_APP + 4;
const READ: usize = 1;
const RUNTIME: usize = 2;
const SCREENS: usize = 3;
const STRANDED: usize = 4;
/// How often it is looked whether the runtime is still needed, and how many times it must not be before it goes.
const EVERY: u32 = 15_000;
const SPARE: u32 = 4;
/// How often to look for an app that waits for the runtime in vain, while somebody uses the computer.
const GLANCE: u32 = 3000;
/// By then an app shows its window, in seconds.
const SLOW: u64 = 5;

struct Tile {
    window: isize,
    item: Item,
    picture: Option<skew_platform::image::Pixels>,
}
#[derive(Default)]
struct News {
    items: Option<Vec<Item>>,
    pictures: Vec<(PathBuf, skew_platform::image::Pixels)>,
}
struct Ground {
    window: isize,
    tiles: Vec<Tile>,
    chosen: Option<PathBuf>,
    under: isize,
    /// Where a press began, while it can still become a drag.
    pressed: Option<(isize, i32, i32)>,
    busy: bool,
    news: Arc<Mutex<News>>,
    unused: u32,
    /// Apps of Windows that have been seen, or helped.
    known: Vec<u32>,
    helped: Option<Instant>,
    monitors: Vec<Monitor>,
    explorer: u32,
    /// Explorer was about to come then.
    leaving: Option<Instant>,
    _watch: Vec<disk::Watch>,
}
thread_local!(static GROUND: RefCell<Option<Ground>> = const { RefCell::new(None) });
/// Windows calls back while we call it. Then whoever is at it already goes on.
fn with(f: impl FnOnce(&mut Ground)) {
    GROUND.with(|g| {
        if let Ok(mut g) = g.try_borrow_mut() {
            if let Some(g) = g.as_mut() {
                f(g)
            }
        }
    });
}

/// `skew --ground`, with the process to look after.
pub fn run(args: &[String]) {
    let Some(dock) = args.first().and_then(|a| a.parse::<u32>().ok()) else {
        eprintln!("this is started by Skew itself");
        std::process::exit(2);
    };
    // After a restart the one of the copy before is about to go.
    let mine = (0..100).any(|_| {
        let there = unsafe { FindWindowW(alone::GROUND, None) }.is_ok();
        if there {
            std::thread::sleep(Duration::from_millis(100));
        }
        !there
    });
    if !mine || !alone::on() {
        return;
    }
    if let Err(e) = show(dock) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The dock has ended. The guard is quicker; this is for when there is none.
fn look_after(dock: u32, window: isize) {
    util::thread("dock", move || {
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, dock) {
                WaitForSingleObject(p, INFINITE);
                let _ = CloseHandle(p);
            }
        }
        std::thread::sleep(Duration::from_secs(8));
        // Another dock starts a ground of its own as soon as this one is gone.
        if unsafe { FindWindowW(w!("SkewShell"), None) }.is_err() && alone::back() {
            taskbar::restore();
        }
        let _ = unsafe { PostMessageW(Some(hwnd(window)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    });
}

fn show(dock: u32) -> Result<()> {
    unsafe {
        let me: HINSTANCE = GetModuleHandleW(None)?.into();
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let base = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, hInstance: me, hCursor: arrow, ..Default::default() };
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(ground), lpszClassName: alone::GROUND, ..base });
        RegisterClassExW(&WNDCLASSEXW { lpfnWndProc: Some(tile), lpszClassName: ICON, style: CS_DBLCLKS, ..base });
        let r = everything();
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, alone::GROUND, w!("Skew"), WS_POPUP | WS_CLIPCHILDREN, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(me), None)?;
        let window = id(h);
        let to = move || {
            let _ = PostMessageW(Some(hwnd(window)), CHANGED, WPARAM(0), LPARAM(0));
        };
        let watch = place::folders().iter().filter_map(|f| disk::Watch::new(f, to).ok()).collect();
        GROUND.set(Some(Ground {
            window,
            tiles: vec![],
            chosen: None,
            under: 0,
            pressed: None,
            busy: false,
            news: Default::default(),
            unused: 0,
            known: vec![],
            helped: None,
            monitors: util::monitors(),
            explorer: RegisterWindowMessageW(w!("TaskbarCreated")),
            leaving: None,
            _watch: watch,
        }));
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        look_after(dock, window);
        touchpad::listen();
        alone::hold_minimized(h);
        SetTimer(Some(h), STRANDED, GLANCE, None);
        with(|g| g.read());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        GROUND.set(None);
        Ok(())
    }
}
fn everything() -> RECT {
    let get = |i| unsafe { GetSystemMetrics(i) };
    let (x, y) = (get(SM_XVIRTUALSCREEN), get(SM_YVIRTUALSCREEN));
    RECT { left: x, top: y, right: x + get(SM_CXVIRTUALSCREEN), bottom: y + get(SM_CYVIRTUALSCREEN) }
}
fn part(name: &str, arg: Option<&Path>) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg(name).args(arg).spawn();
    }
}

unsafe extern "system" fn ground(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                paint(dc);
                let _ = EndPaint(h, &p);
            }
            WM_WINDOWPOSCHANGING => {
                // Whatever is done to it, it stays behind all others.
                let p = &mut *(l.0 as *mut WINDOWPOS);
                if !p.flags.contains(SWP_NOZORDER) {
                    p.hwndInsertAfter = HWND_BOTTOM;
                }
            }
            WM_CLOSE => {
                let _ = DestroyWindow(h);
            }
            WM_DESTROY => PostQuitMessage(0),
            alone::READY => {
                alone::start_runtime();
                with(|g| g.unused = 0);
                SetTimer(Some(h), RUNTIME, EVERY, None);
            }
            alone::LEAVE => {
                alone::release_minimized(h);
                with(|g| g.leaving = Some(Instant::now()));
            }
            // Ctrl+Esc, which Windows hands to whoever shows the windows.
            WM_SYSCOMMAND if w.0 & 0xfff0 == SC_TASKLIST as usize => _ = util::tell_dock(Wish::Search as isize),
            CHANGED => {
                // Copying a folder reports every file.
                SetTimer(Some(h), READ, 300, None);
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                // SPI_SETDESKWALLPAPER and SPI_SETWORKAREA among others.
                if m == WM_DISPLAYCHANGE || matches!(w.0, 0x14 | 0x2f) {
                    SetTimer(Some(h), SCREENS, 300, None);
                }
            }
            WM_TIMER => match w.0 {
                READ => {
                    let _ = KillTimer(Some(h), READ);
                    with(|g| g.read());
                }
                SCREENS => {
                    let _ = KillTimer(Some(h), SCREENS);
                    let r = everything();
                    let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                    let _ = InvalidateRect(Some(h), None, false);
                    with(|g| {
                        g.monitors = util::monitors();
                        g.arrange();
                    });
                }
                RUNTIME => with(|g| g.runtime()),
                STRANDED => {
                    let mut stay = false;
                    // It should have come by then.
                    with(|g| stay = g.leaving.is_none_or(|t| t.elapsed() > Duration::from_secs(90)));
                    if stay && alone::on() {
                        alone::hold_minimized(h);
                    }
                    with(|g| g.stranded())
                }
                _ => {}
            },
            NEWS => with(|g| g.news()),
            FREE => with(|g| g.busy = false),
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(h));
                with(|g| g.choose(None));
            }
            WM_RBUTTONUP => {
                with(|g| g.choose(None));
                menu(h);
            }
            WM_KEYDOWN => with(|g| g.key(VIRTUAL_KEY(w.0 as u16))),
            WM_ENDSESSION if w.0 != 0 => PostQuitMessage(0),
            _ => {
                let mut back = false;
                with(|g| back = m == g.explorer);
                if back && !alone::on() {
                    let _ = DestroyWindow(h);
                    return LRESULT(0);
                }
                return DefWindowProcW(h, m, w, l);
            }
        }
        LRESULT(0)
    }
}
/// The wallpaper of Windows on each screen. It is read for the painting and forgotten: Windows keeps what was painted.
unsafe fn paint(dc: HDC) {
    let o = everything();
    for m in util::monitors() {
        let p = wallpaper::pixels(&wallpaper::current(m.x + m.w / 2, m.y + m.h / 2), m.w as u32, m.h as u32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.w as i32, biHeight: -(p.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        unsafe { SetDIBitsToDevice(dc, m.x - o.left, m.y - o.top, p.w, p.h, 0, 0, 0, p.h, p.bgra.as_ptr() as _, &info, DIB_RGB_COLORS) };
    }
    util::give_back();
}
/// What a click beside the icons offers.
unsafe fn menu(h: HWND) {
    const ENTRIES: [(&str, usize); 4] = [("Refresh", 1), ("Files", 2), ("Wallpaper", 3), ("Display", 4)];
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (t, i) in ENTRIES {
            let _ = AppendMenuW(m, MF_STRING, i, &HSTRING::from(tr(t)));
        }
        let (x, y) = util::cursor();
        let _ = SetForegroundWindow(h);
        let chosen = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, h, None).0;
        let _ = DestroyMenu(m);
        match chosen {
            1 => with(|g| {
                for t in &mut g.tiles {
                    t.picture = None;
                }
                g.read();
            }),
            2 => part("--files", place::folders().first().map(|p| p.as_path())),
            3 => part("--wallpaper", None),
            4 => _ = util::open("ms-settings:display"),
            _ => {}
        }
    }
}

unsafe extern "system" fn tile(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let at = || ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        match m {
            WM_MOUSEMOVE => {
                let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, ..Default::default() });
                with(|g| g.moved(id(h), at()));
            }
            WM_MOUSELEAVE => with(|g| g.over(0)),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                let _ = GetParent(h).map(|p| SetFocus(Some(p)));
                with(|g| {
                    g.choose(Some(id(h)));
                    let (x, y) = at();
                    g.pressed = (m == WM_LBUTTONDOWN).then_some((id(h), x, y));
                });
            }
            WM_LBUTTONUP => with(|g| g.pressed = None),
            WM_LBUTTONDBLCLK => with(|g| g.open()),
            WM_RBUTTONUP => with(|g| g.menu()),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

impl Ground {
    fn tell(&self) -> impl Fn() + Send + 'static {
        let to = self.window;
        move || {
            let _ = unsafe { PostMessageW(Some(hwnd(to)), NEWS, WPARAM(0), LPARAM(0)) };
        }
    }
    /// Read the folders, and the pictures that are missing.
    fn read(&mut self) {
        let have: Vec<_> = self.tiles.iter().filter(|t| t.picture.is_some()).map(|t| (t.item.path.clone(), t.item.changed)).collect();
        let (news, tell) = (self.news.clone(), self.tell());
        disk::shell_thread("icons", move || {
            let put = |f: &dyn Fn(&mut News)| {
                f(&mut news.lock().unwrap_or_else(|e| e.into_inner()));
                tell();
            };
            let items = place::items();
            put(&|n| n.items = Some(items.clone()));
            for i in items.iter().filter(|i| !have.contains(&(i.path.clone(), i.changed))) {
                if let Some(p) = icon::load(i) {
                    put(&|n| n.pictures.push((i.path.clone(), p.clone())));
                }
            }
            util::give_back();
        });
    }
    fn news(&mut self) {
        let n = std::mem::take(&mut *self.news.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(items) = n.items {
            let mut old = std::mem::take(&mut self.tiles);
            for item in items {
                let at = old.iter().position(|t| t.item.path == item.path);
                let t = at.map(|i| old.swap_remove(i));
                let (window, picture) = t.map_or((0, None), |t| (t.window, t.picture));
                self.tiles.push(Tile { window, item, picture });
            }
            for t in old {
                let _ = unsafe { DestroyWindow(hwnd(t.window)) };
            }
            self.arrange();
        }
        for (path, p) in n.pictures {
            if let Some(i) = self.tiles.iter().position(|t| t.item.path == path) {
                self.tiles[i].picture = Some(p);
                self.draw(i);
            }
        }
    }
    /// Columns from the left of the main screen, as far as the dock leaves room.
    fn arrange(&mut self) {
        let Some(m) = self.monitors.iter().find(|m| m.primary).cloned() else { return };
        let work = taskbar::work_area(m.id).unwrap_or((m.x, m.y, m.x + m.w, m.y + m.h));
        let o = everything();
        let (tw, th) = icon::size(m.scale);
        let spots = place::grid(work, (tw, th), (8.0 * m.scale) as i32);
        for (i, (x, y)) in (0..self.tiles.len()).map(|i| (i, spots(i))) {
            unsafe {
                if self.tiles[i].window == 0 {
                    let style = WS_EX_LAYERED | WS_EX_NOPARENTNOTIFY;
                    let Ok(h) = CreateWindowExW(style, ICON, &HSTRING::from(self.tiles[i].item.name.as_str()), WS_CHILD, x - o.left, y - o.top, tw, th, Some(hwnd(self.window)), None, None, None)
                    else {
                        continue;
                    };
                    self.tiles[i].window = id(h);
                }
                let _ = SetWindowPos(hwnd(self.tiles[i].window), Some(HWND_TOP), x - o.left, y - o.top, tw, th, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            self.draw(i);
        }
    }
    fn draw(&self, i: usize) {
        let Some(m) = self.monitors.iter().find(|m| m.primary) else { return };
        let t = &self.tiles[i];
        let look = Look { chosen: self.chosen.as_ref() == Some(&t.item.path), over: self.under == t.window };
        icon::paint(hwnd(t.window), &t.item.name, t.picture.as_ref(), m.scale, look);
    }
    fn redraw(&self, window: isize) {
        if let Some(i) = self.tiles.iter().position(|t| t.window == window && window != 0) {
            self.draw(i);
        }
    }
    fn over(&mut self, window: isize) {
        let old = std::mem::replace(&mut self.under, window);
        if old != window {
            self.redraw(old);
            self.redraw(window);
        }
    }
    fn choose(&mut self, window: Option<isize>) {
        let path = window.and_then(|w| self.tiles.iter().find(|t| t.window == w)).map(|t| t.item.path.clone());
        let old = std::mem::replace(&mut self.chosen, path);
        for i in 0..self.tiles.len() {
            if old.as_ref() == Some(&self.tiles[i].item.path) || self.chosen.as_ref() == Some(&self.tiles[i].item.path) {
                self.draw(i);
            }
        }
    }
    fn chosen(&self) -> Option<&Item> {
        self.tiles.iter().map(|t| &t.item).find(|i| Some(&i.path) == self.chosen.as_ref())
    }
    fn open(&mut self) {
        self.pressed = None;
        let Some(i) = self.chosen() else { return };
        match i.kind {
            Kind::Folder => part("--files", Some(&i.path)),
            Kind::Bin => {
                if !util::skewfiles(&["shell:RecycleBinFolder"]) {
                    util::run("explorer.exe", "shell:RecycleBinFolder", false);
                }
            }
            Kind::File => {
                let p = i.path.to_string_lossy().into_owned();
                // A program that is starting may keep whoever started it waiting.
                disk::shell_thread("open", move || _ = util::open(&p));
            }
        }
    }
    /// Something with a loop of its own, on a thread of its own.
    fn apart(&mut self, name: &str, f: impl FnOnce(isize) + Send + 'static) {
        if std::mem::replace(&mut self.busy, true) {
            return;
        }
        let to = self.window;
        disk::shell_thread(name, move || unsafe {
            // Menus need a window of the same thread that has the keyboard.
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None);
            if let Ok(h) = h {
                let _ = ShowWindow(h, SW_SHOWNA);
                let _ = SetForegroundWindow(h);
                f(id(h));
                let _ = DestroyWindow(h);
            }
            let _ = PostMessageW(Some(hwnd(to)), FREE, WPARAM(0), LPARAM(0));
        });
    }
    fn menu(&mut self) {
        let Some(i) = self.chosen().filter(|i| i.kind != Kind::Bin).cloned() else { return };
        let at = util::cursor();
        self.apart("menu", move |h| _ = disk::windows_menu(h, &[i.path], at));
    }
    fn moved(&mut self, window: isize, (x, y): (i32, i32)) {
        self.over(window);
        let Some((w, a, b)) = self.pressed else { return };
        if w != window || (x - a).abs().max((y - b).abs()) < 6 {
            return;
        }
        self.pressed = None;
        if let Some(i) = self.chosen().filter(|i| i.kind != Kind::Bin).cloned() {
            self.apart("drag", move |h| _ = disk::drag(h, &[i.path]));
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        let at = self.tiles.iter().position(|t| Some(&t.item.path) == self.chosen.as_ref());
        let to = match k {
            VK_RETURN => return self.open(),
            VK_F5 => return self.read(),
            VK_DOWN => at.map_or(0, |i| i + 1),
            VK_UP => at.map_or(0, |i| i.saturating_sub(1)),
            VK_ESCAPE => return self.choose(None),
            _ => return,
        };
        if let Some(w) = self.tiles.get(to).map(|t| t.window) {
            self.choose(Some(w));
        }
    }
    /// Apps of Windows that wait for the runtime in vain.
    fn stranded(&mut self) {
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
        let now = unsafe {
            let _ = GetLastInputInfo(&mut last);
            GetTickCount()
        };
        // Nobody there, nothing opened.
        if now.wrapping_sub(last.dwTime) > 60_000 {
            return;
        }
        let apps = alone::apps();
        self.known.retain(|k| apps.iter().any(|a| a.pid == *k));
        for a in apps {
            if self.known.contains(&a.pid) {
                continue;
            }
            let lost = !a.shown && (a.age >= SLOW || !alone::runtime_runs());
            if a.shown || lost {
                self.known.push(a.pid);
            }
            // Where that does not help it is not tried over and over.
            if lost && self.helped.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                self.helped = Some(Instant::now());
                util::thread("help", move || alone::help(&a));
            }
        }
    }
    /// The runtime goes once nothing has needed it for a minute.
    fn runtime(&mut self) {
        self.unused = if alone::runtime_used() { 0 } else { self.unused + 1 };
        if self.unused >= SPARE || !alone::runtime_runs() {
            let _ = unsafe { KillTimer(Some(hwnd(self.window)), RUNTIME) };
            util::thread("runtime", alone::stop_runtime);
        }
    }
}
