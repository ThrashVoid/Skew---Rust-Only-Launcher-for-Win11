//! Explorer windows that other programs open, taken over: the window is read (its folder and the selected item), closed, and the
//! same place is opened in skewfiles. An option, off by default.
//!
//! WHY (issue 37: download managers such as IDM and Mister Download Manager opened File Explorer for "Open containing folder"
//! although skewfiles is the default file manager). Such a program starts `explorer.exe /select,"<file>"` by name, so nothing
//! that decides the default is asked; the only thing skewfiles can do is notice the window that appears.
//!
//! HOW. A WinEvent hook (out of context, no code in Explorer) reports every window shown; a top-level `CabinetWClass` window not
//! seen before is looked at a moment later (its view has to be there), through the shell's list of its windows. A window whose
//! place cannot be listed here (Control Panel) is left alone, and so is every window shown while skewfiles itself
//! is opening Explorer ([`quiet_for`]).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_SHOW, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetMessageW, GetWindowLongPtrW, KillTimer, LWA_ALPHA, MSG, OBJID_WINDOW,
    PostMessageW, SW_HIDE, SW_SHOW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_CLOSE, WM_TIMER, WS_EX_LAYERED,
};

/// Where an Explorer window was: its folder, and the item selected in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caught {
    pub folder: PathBuf,
    pub selected: Option<PathBuf>,
}

static ON: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
/// Until when (milliseconds since 1970) a new Explorer window is left alone: skewfiles is opening one itself.
static QUIET_UNTIL: AtomicU64 = AtomicU64::new(0);
static HANDLER: Mutex<Option<Box<dyn Fn(Caught) + Send>>> = Mutex::new(None);

/// How often the windows that wait are looked at. There is no timer while none waits.
const LOOK_EVERY_MS: u32 = 50;
/// How long a folder's window may still name the item to select, from when its folder can be read (a busy PC takes a while until
/// then, and the item is named later still). With one it is taken over at once.
const SETTLE: Duration = Duration::from_millis(600);
/// How long a window that is not ready yet is tried again.
const GIVE_UP: Duration = Duration::from_secs(4);
/// How many consecutive `look_at_waiting` checks ([`LOOK_EVERY_MS`] apart, after [`SETTLE`]) a window must stay on Home before it is taken over,
/// so an Explorer window that briefly passes through Home on its way to a target folder is not closed before reaching that folder.
const HOME_CONFIRM_LOOKS: u8 = 8;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Leaves the Explorer windows that appear in the next `d` alone: skewfiles is opening Explorer itself (a place it hands back,
/// "Open in File Explorer"). The moment is also written where the resident process can read it. The process that hands a shell
/// place to Explorer ends at once and the window hook lives in the resident process. A signal held only in memory here never
/// reaches that hook and Control Panel is veiled and given back behind the window in front (issue 4557).
pub fn quiet_for(d: Duration) {
    let until = now_ms() + d.as_millis() as u64;
    QUIET_UNTIL.store(until, Ordering::Relaxed);
    let _ = std::fs::write(quiet_log(), until.to_string());
}

/// Where the quiet moment is shared between the short lived process and the resident process.
fn quiet_log() -> PathBuf {
    std::env::temp_dir().join("skewfiles-explorer-quiet.txt")
}

/// The quiet moment a shared note holds. Anything unreadable is no quiet at all.
fn quiet_until_in(text: &str) -> u64 {
    text.trim().parse().unwrap_or(0)
}

/// True while skewfiles itself is opening Explorer. The shared note counts beside the memory of this process.
fn quiet_now() -> bool {
    let now = now_ms();
    if now < QUIET_UNTIL.load(Ordering::Relaxed) {
        return true;
    }
    std::fs::read_to_string(quiet_log()).is_ok_and(|text| now < quiet_until_in(&text))
}

/// Switches the taking over on or off. The first switch on starts the watching thread; `found` is called (on that thread) for
/// every window taken over, after it was closed.
pub fn set(on: bool, found: impl Fn(Caught) + Send + 'static) {
    ON.store(on, Ordering::Relaxed);
    if !on {
        return;
    }
    if let Ok(mut h) = HANDLER.lock() {
        *h = Some(Box::new(found));
    }
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::Builder::new().name("explorer-catch".into()).spawn(run).ok();
}

/// Whether folders open here: the entry that Skew makes with Windows, see `skew_files::takeover`. It takes the entry away when it
/// gives the folders back to File Explorer, also while this process still runs.
pub fn opens_folders() -> bool {
    windows_registry::CURRENT_USER.open(r"Software\Classes\Directory\shell").and_then(|k| k.get_string("")).is_ok_and(|verb| verb == "skewfiles")
}

thread_local! {
    /// Windows seen (shown at least once), and those waiting to be read: (window, first seen or, once it can be read, since then, consecutive Home looks, whether
    /// it can be read).
    static SEEN: std::cell::RefCell<HashSet<isize>> = std::cell::RefCell::new(HashSet::new());
    static WAITING: std::cell::RefCell<Vec<(isize, Instant, u8, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    static TIMER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How each waiting window was put out of sight: its extended style before it was made see-through, or `None` when it had to
    /// be hidden.
    static VEILED: std::cell::RefCell<Vec<(isize, Option<isize>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, hwnd: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    if id_object != OBJID_WINDOW.0 || id_child != 0 || hwnd.is_invalid() || !ON.load(Ordering::Relaxed) {
        return;
    }
    // top-level Explorer frames only
    if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd || crate::look::target::class_of(hwnd) != "CabinetWClass" {
        return;
    }
    let key = hwnd.0 as isize;
    if !SEEN.with(|s| s.borrow_mut().insert(key)) {
        return;
    }
    // (moved away or removed while it runs: nothing could take the window's place)
    if quiet_now() || !opens_folders() || !std::env::current_exe().is_ok_and(|exe| exe.exists()) {
        return;
    }
    // Out of sight at once, while it is read (issue 781: it was seen for about 750 ms before it closed). Made fully see-through,
    // not hidden: a hidden window gives the foreground away, and one that turns out not to be ours (Control Panel) came back
    // behind the window in front, after a flash (issues 4556 and 2864). Hidden only when it cannot be made see-through.
    let veil = veil(hwnd);
    VEILED.with(|v| v.borrow_mut().push((key, veil)));
    WAITING.with(|w| w.borrow_mut().push((key, Instant::now(), 0, false)));
    if TIMER.get() == 0 {
        TIMER.set(unsafe { SetTimer(None, 0, LOOK_EVERY_MS, None) });
    }
}

/// Makes an Explorer window fully see-through (it stays shown, active and in its place); its extended style before, or `None`
/// when that did not work and it was hidden instead.
fn veil(hwnd: HWND) -> Option<isize> {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex & WS_EX_LAYERED.0 as isize == 0 {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        if SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 0, LWA_ALPHA).is_ok() {
            return Some(ex);
        }
        let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        let _ = ShowWindow(hwnd, SW_HIDE);
        None
    }
}

/// Brings back a window that was put out of sight while it was read and is not taken over.
fn give_back(key: isize) {
    let hwnd = HWND(key as *mut _);
    let how = VEILED.with(|v| {
        let mut v = v.borrow_mut();
        let at = v.iter().position(|(k, _)| *k == key);
        at.map(|i| v.remove(i).1)
    });
    unsafe {
        match how {
            Some(Some(ex)) => {
                let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
                if ex & WS_EX_LAYERED.0 as isize == 0 {
                    let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                }
            }
            _ => {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
        }
    }
}

fn run() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let hook = unsafe {
        SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)
    };
    if hook.is_invalid() {
        log::warn!("explorer catch: the window hook could not be set");
        return;
    }
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if msg.message == WM_TIMER {
            look_at_waiting();
            if WAITING.with(|w| w.borrow().is_empty()) {
                let _ = unsafe { KillTimer(None, TIMER.take()) };
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Advances the consecutive-Home confirmation count. Returns `(new_count, confirmed)`.
fn confirm_home(hits: u8) -> (u8, bool) {
    let next = hits.saturating_add(1);
    (next, next >= HOME_CONFIRM_LOOKS)
}

/// Closes a window and opens its place here.
fn take(key: isize, c: Caught) {
    VEILED.with(|v| v.borrow_mut().retain(|(k, _)| *k != key));
    let _ = unsafe { PostMessageW(Some(HWND(key as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    log::info!("explorer catch: took over {:?}", c.folder);
    if let Ok(h) = HANDLER.lock()
        && let Some(f) = h.as_ref()
    {
        f(c);
    }
}

fn look_at_waiting() {
    let due: Vec<(isize, Instant, u8, bool)> = WAITING.with(|w| w.borrow().clone());
    for (key, mut first, home_hits, readable) in due {
        if !ON.load(Ordering::Relaxed) {
            // switched off meanwhile: every window still waiting is shown again
            for (k, ..) in WAITING.with(|w| std::mem::take(&mut *w.borrow_mut())) {
                give_back(k);
            }
            return;
        }
        use crate::look::target::ExplorerPlace;
        let place = crate::look::target::explorer_place_now(key);
        if !readable && !matches!(place, ExplorerPlace::NotReady) {
            first = Instant::now();
            WAITING.with(|w| {
                if let Some(entry) = w.borrow_mut().iter_mut().find(|(k, ..)| *k == key) {
                    (entry.1, entry.3) = (first, true);
                }
            });
        }
        // (what is there at first can still change, but not once an item is selected)
        if first.elapsed() < SETTLE && !matches!(&place, ExplorerPlace::Folder(c) if c.selected.is_some()) {
            continue;
        }
        let done = match place {
            ExplorerPlace::Folder(c) => {
                take(key, c);
                true
            }
            // wait until the window stays on Home for several consecutive looks so windows passing through Home to a folder are not stolen
            ExplorerPlace::Home => {
                let (next, confirmed) = confirm_home(home_hits);
                if confirmed {
                    take(key, Caught { folder: PathBuf::from("::{f874310e-b6b7-47dc-bc84-b9e6b38f5903}"), selected: None });
                    true
                } else {
                    WAITING.with(|w| {
                        if let Some(entry) = w.borrow_mut().iter_mut().find(|(k, ..)| *k == key) {
                            entry.2 = next;
                        }
                    });
                    false
                }
            }
            // no file-system folder: This PC, the Recycle Bin and whatever else can be listed here is taken over. The Control Panel
            // and the like are left alone, and seen again at once
            ExplorerPlace::Elsewhere(name) => {
                match crate::shellfolder::browsable(&name) {
                    Some(place) => take(key, Caught { folder: PathBuf::from(place.parsing), selected: None }),
                    None => give_back(key),
                }
                true
            }
            // not ready yet: tried again for a while, then left alone (and shown)
            ExplorerPlace::NotReady => {
                if home_hits != 0 {
                    WAITING.with(|w| {
                        if let Some(entry) = w.borrow_mut().iter_mut().find(|(k, ..)| *k == key) {
                            entry.2 = 0;
                        }
                    });
                }
                let over = first.elapsed() >= GIVE_UP;
                if over {
                    give_back(key);
                }
                over
            }
        };
        if done {
            WAITING.with(|w| w.borrow_mut().retain(|(k, ..)| *k != key));
        }
    }
}

/// The command line that shows a caught place in skewfiles: the selected item in its folder, or the folder.
pub fn args_for(c: &Caught) -> Vec<std::ffi::OsString> {
    match &c.selected {
        Some(item) if item.parent() == Some(c.folder.as_path()) => {
            let mut a = std::ffi::OsString::from("/select,");
            a.push(item.as_os_str());
            vec![a]
        }
        _ => vec![c.folder.clone().into_os_string()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 4557: the quiet moment crosses from the process that ends to the resident process through the shared note.
    #[test]
    fn the_shared_quiet_note_reads_back() {
        assert_eq!(quiet_until_in("1797838378000"), 1797838378000);
        assert_eq!(quiet_until_in(" 1797838378000\n"), 1797838378000);
        assert_eq!(quiet_until_in(""), 0);
        assert_eq!(quiet_until_in("soon"), 0);
    }

    #[test]
    fn a_selected_item_of_the_folder_is_selected_and_anything_else_opens_the_folder() {
        let c = |f: &str, s: Option<&str>| Caught { folder: PathBuf::from(f), selected: s.map(PathBuf::from) };
        assert_eq!(args_for(&c(r"C:\Downloads", Some(r"C:\Downloads\a.zip"))), vec![std::ffi::OsString::from(r"/select,C:\Downloads\a.zip")]);
        assert_eq!(args_for(&c(r"C:\Downloads", None)), vec![std::ffi::OsString::from(r"C:\Downloads")]);
        // (a selection outside the folder, as a search's would be: the folder)
        assert_eq!(args_for(&c(r"C:\Downloads", Some(r"D:\x\a.zip"))), vec![std::ffi::OsString::from(r"C:\Downloads")]);
    }

    #[test]
    fn home_requires_consecutive_looks_before_takeover() {
        let mut hits = 0;
        for step in 1..HOME_CONFIRM_LOOKS {
            let (next, confirmed) = confirm_home(hits);
            assert_eq!(next, step);
            assert!(!confirmed);
            hits = next;
        }
        let (next, confirmed) = confirm_home(hits);
        assert_eq!(next, HOME_CONFIRM_LOOKS);
        assert!(confirmed);
    }
}
