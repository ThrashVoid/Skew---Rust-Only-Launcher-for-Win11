//! Windows of ours between the wallpaper of Windows and the icons.
//!
//! The wallpaper of Windows is never touched. If we end, however that happens, our windows are gone and it is there.
//!
//! They hang below a window of Explorer, which ties our thread to its thread. So the thread that owns them does
//! nothing else than answer, and no work of ours can ever hold up the desktop.
use skew_platform::image::Pixels;
use skew_platform::util::{hwnd, id};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SkewBehind");
/// Explorer makes room behind the icons when it is asked this.
const MAKE_ROOM: u32 = 0x052C;
const WORK: u32 = WM_APP + 1;
/// How far putting up the windows has come. For the report: Explorer can hold it up at any of them.
pub static STEP: AtomicU32 = AtomicU32::new(0);

/// The windows of one screen, from the lowest to the highest. As plain numbers, because several threads use them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sheets {
    /// A picture that stands still, and costs nothing once it is there.
    pub base: isize,
    /// What moves.
    pub live: isize,
    /// The next one while it fades in.
    pub cover: isize,
    /// Another program draws here, see `guest`.
    pub guest: isize,
}

type Ask = (Vec<RECT>, Sender<Result<Vec<Sheets>>>);
pub struct Behind {
    thread: u32,
    asks: Arc<Mutex<Vec<Ask>>>,
}
impl Behind {
    /// `lost` is called when Explorer is gone, and our windows with it.
    pub fn start(lost: impl Fn() + Send + 'static) -> Result<Behind> {
        let asks: Arc<Mutex<Vec<Ask>>> = Default::default();
        let (tx, rx) = channel();
        let theirs = asks.clone();
        std::thread::Builder::new()
            .name("behind".into())
            .spawn(move || {
                LOST.set(Some(Box::new(lost)));
                pump(theirs, tx)
            })
            .map_err(|_| Error::from(E_FAIL))?;
        Ok(Behind { thread: rx.recv().map_err(|_| Error::from(E_FAIL))?, asks })
    }
    /// Take down what is there, and put up windows for these screens. An error while Explorer has no desktop.
    pub fn arrange(&self, screens: Vec<RECT>) -> Result<Vec<Sheets>> {
        let (tx, rx): (_, Receiver<_>) = channel();
        self.asks.lock().unwrap_or_else(|e| e.into_inner()).push((screens, tx));
        unsafe { PostThreadMessageW(self.thread, WORK, WPARAM(0), LPARAM(0))? };
        rx.recv_timeout(std::time::Duration::from_secs(8)).map_err(|_| Error::from(E_FAIL))?
    }
}

type Call = Box<dyn Fn()>;
thread_local! {
    /// Whom to tell. Empty while we take our windows down ourselves.
    static LOST: std::cell::RefCell<Option<Call>> = const { std::cell::RefCell::new(None) };
}
fn pump(asks: Arc<Mutex<Vec<Ask>>>, ready: Sender<u32>) {
    unsafe {
        let me = GetModuleHandleW(None).unwrap_or_default();
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            match m {
                WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
                WM_ERASEBKGND => LRESULT(1),
                WM_DESTROY => {
                    LOST.with_borrow(|l| {
                        if let Some(l) = l {
                            l()
                        }
                    });
                    LRESULT(0)
                }
                _ => unsafe { DefWindowProcW(h, m, w, l) },
            }
        }
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: CLASS, ..Default::default() });
        let mut m = MSG::default();
        // This makes the queue that others can post to.
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
        let mut up: Vec<Sheets> = vec![];
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.hwnd.is_invalid() && m.message == WORK {
                let now = std::mem::take(&mut *asks.lock().unwrap_or_else(|e| e.into_inner()));
                let lost = LOST.take();
                for (screens, tx) in now {
                    STEP.store(1, Relaxed);
                    for s in up.drain(..) {
                        for h in [s.guest, s.cover, s.live, s.base] {
                            let _ = DestroyWindow(hwnd(h));
                        }
                    }
                    STEP.store(2, Relaxed);
                    let r = put(&screens, me.into());
                    STEP.store(0, Relaxed);
                    if let Ok(v) = &r {
                        up.clone_from(v);
                    }
                    let _ = tx.send(r);
                }
                LOST.set(lost);
                continue;
            }
            DispatchMessageW(&m);
        }
    }
}

struct Place {
    parent: HWND,
    /// Ours go directly below this one, if it is a sister of ours.
    icons: Option<HWND>,
}
fn place() -> Result<Place> {
    unsafe {
        // Without Explorer the desktop is a window of ours, and every icon on it is a window of its own.
        if let Ok(ground) = FindWindowW(skew_platform::alone::GROUND, None) {
            let (mut icons, mut at) = (None, None);
            while let Ok(h) = FindWindowExW(Some(ground), at, skew_platform::alone::ICON, None) {
                (icons, at) = (Some(h), Some(h));
            }
            return Ok(Place { parent: ground, icons });
        }
        let top = FindWindowW(w!("Progman"), None)?;
        // Where there is room already, asking for it again would only make Explorer lay its own wallpaper anew.
        let roomy = [w!("SHELLDLL_DefView"), w!("WorkerW")].iter().all(|c| FindWindowExW(Some(top), None, *c, None).is_ok());
        if !roomy {
            let _ = SendMessageTimeoutW(top, MAKE_ROOM, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 2000, None);
        }
        // Since 24H2 the icons and the wallpaper are both inside of this window, and it has no surface of its own.
        if let Ok(icons) = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None) {
            if GetWindowLongW(top, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0 || FindWindowExW(Some(top), None, w!("WorkerW"), None).is_ok() {
                return Ok(Place { parent: top, icons: Some(icons) });
            }
        }
        // Before that the icons moved to a window of their own, and the next one behind it is the free one.
        let mut free = None;
        let mut at = None;
        while let Ok(h) = FindWindowExW(None, at, None, None) {
            if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok() {
                free = FindWindowExW(None, Some(h), w!("WorkerW"), None).ok();
                break;
            }
            at = Some(h);
        }
        match free {
            Some(parent) => Ok(Place { parent, icons: None }),
            None => {
                let icons = FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None)?;
                Ok(Place { parent: top, icons: Some(icons) })
            }
        }
    }
}
fn put(screens: &[RECT], me: HINSTANCE) -> Result<Vec<Sheets>> {
    if screens.is_empty() {
        return Ok(vec![]);
    }
    let p = place()?;
    STEP.store(3, Relaxed);
    let mut out = vec![];
    unsafe {
        for r in screens {
            let mut at = [POINT { x: r.left, y: r.top }];
            MapWindowPoints(None, Some(p.parent), &mut at);
            let make = |after: Option<HWND>| -> Result<HWND> {
                let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY;
                let h = CreateWindowExW(ex, CLASS, w!(""), WS_CHILD | WS_DISABLED, at[0].x, at[0].y, r.right - r.left, r.bottom - r.top, Some(p.parent), None, Some(me), None)?;
                STEP.fetch_add(1, Relaxed);
                let _ = SetWindowPos(h, Some(after.unwrap_or(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                Ok(h)
            };
            // Each goes below the one before.
            let guest = make(p.icons)?;
            let cover = make(Some(guest))?;
            let live = make(Some(cover))?;
            let base = make(Some(live))?;
            SetLayeredWindowAttributes(live, COLORREF(0), 255, LWA_ALPHA)?;
            SetLayeredWindowAttributes(guest, COLORREF(0), 0, LWA_ALPHA)?;
            out.push(Sheets { base: id(base), live: id(live), cover: id(cover), guest: id(guest) });
        }
    }
    Ok(out)
}

impl Sheets {
    /// What there is behind the icons, from the front, for the report.
    pub fn order(&self) -> String {
        let mut s = String::new();
        unsafe {
            let mut at = GetParent(hwnd(self.base)).and_then(|p| GetWindow(p, GW_CHILD)).ok();
            while let Some(h) = at {
                let name = [(self.guest, "guest"), (self.cover, "cover"), (self.live, "live"), (self.base, "base")].iter().find(|n| n.0 == id(h)).map_or_else(|| class(h), |n| n.1.into());
                let hidden = GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE.0 == 0;
                s += &format!("{name}{} ", if hidden { " (hidden)" } else { "" });
                at = GetWindow(h, GW_HWNDNEXT).ok();
            }
        }
        s
    }
    /// Windows has laid its own wallpaper over them: put them right behind the icons again, as they are.
    /// Nobody waits for that, as Explorer may be busy. `false` where they are gone.
    pub fn mend(&self) -> bool {
        unsafe {
            if let Ok(icons) = GetParent(hwnd(self.base)).and_then(|p| FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None)) {
                for (h, after) in [(self.guest, icons), (self.cover, hwnd(self.guest)), (self.live, hwnd(self.cover)), (self.base, hwnd(self.live))] {
                    let _ = SetWindowPos(hwnd(h), Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
            }
            self.all().iter().all(|h| IsWindow(Some(hwnd(*h))).as_bool())
        }
    }
    fn all(&self) -> [isize; 4] {
        [self.base, self.live, self.cover, self.guest]
    }
    /// They are all there, and the icons are still in front of them.
    pub fn stand(&self) -> bool {
        unsafe {
            if !self.all().iter().all(|h| IsWindow(Some(hwnd(*h))).as_bool()) {
                return false;
            }
            let Ok(parent) = GetParent(hwnd(self.base)) else { return false };
            let Ok(icons) = FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), None) else { return true };
            // Counted from the front, the icons have to come first and what Windows paints itself last.
            let (mut at, mut seen) = (GetWindow(parent, GW_CHILD).ok(), 0);
            while let Some(h) = at {
                if h == icons && seen > 0 {
                    return false;
                }
                seen += (id(h) == self.guest || id(h) == self.base) as u32;
                // One that is hidden lies over nothing.
                if seen < 2 && class(h) == "WorkerW" && GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 {
                    return false;
                }
                at = GetWindow(h, GW_HWNDNEXT).ok();
            }
            true
        }
    }
}
pub fn class(h: HWND) -> String {
    let mut b = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn show(h: isize, on: bool) {
    unsafe {
        let _ = ShowWindowAsync(hwnd(h), if on { SW_SHOWNA } else { SW_HIDE });
    }
}
/// Paint a picture into a sheet, which keeps it from then on. Nobody sees it before it is whole.
pub fn lay(h: isize, p: &Pixels, alpha: u8) -> Result<()> {
    unsafe {
        let w = hwnd(h);
        if !IsWindowVisible(w).as_bool() {
            // What is painted into a hidden window is lost.
            fade(h, 0);
            let _ = ShowWindow(w, SW_SHOWNA);
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.w as i32, biHeight: -(p.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = GetDC(Some(w));
        let lines = SetDIBitsToDevice(dc, 0, 0, p.w, p.h, 0, 0, 0, p.h, p.bgra.as_ptr() as _, &info, DIB_RGB_COLORS);
        ReleaseDC(Some(w), dc);
        let _ = GdiFlush();
        fade(h, alpha);
        if lines == 0 {
            Err(E_FAIL.into())
        } else {
            Ok(())
        }
    }
}
/// Only how much of it can be seen.
pub fn fade(h: isize, alpha: u8) {
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), alpha, LWA_ALPHA);
    }
}
/// Wait until what was painted is on the screen, so that what lies over it can go.
pub fn settled() {
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
}
