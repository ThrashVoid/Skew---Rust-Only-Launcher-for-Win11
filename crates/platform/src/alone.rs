//! Skew without Explorer. The taskbar, Start and search of Windows leave the memory, and Skew is the whole desktop.
//!
//! Nothing is written into Windows for it. Signing in starts Explorer as ever, and Skew asks it to leave once everything that
//! starts with Windows has had its turn, the way “Exit Explorer” in its own menu does. So whatever becomes of Skew, the next
//! sign-in is that of a plain Windows. Until then the guard and the process that paints the desktop (`skew --ground`) both
//! bring Explorer back when the dock ends.
//!
//! Apps such as Settings and Calculator cannot open without a part of the desktop of Windows. `ShellAppRuntime.exe`, which
//! comes with Windows 11, is that part alone. But it brings Start and search along, so it runs only while such an app is open.
use crate::procs::windows_folder;
use crate::taskbar::explorer_bars;
use crate::util::{self, data_dir, hwnd};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The window that paints the desktop, and looks after the runtime.
pub const GROUND: PCWSTR = w!("SkewGround");
/// The windows of the icons on it, one each.
pub const ICON: PCWSTR = w!("SkewIcon");
/// Asks it for the runtime.
pub const READY: u32 = WM_APP + 1;
/// Tells it that Explorer is about to come.
pub const LEAVE: u32 = WM_APP + 5;
/// Explorer starts the programs that start with Windows one after the other, and would leave the rest out. Seconds.
const SETTLED: u64 = 90;
/// What “Exit Explorer” sends to the taskbar.
const EXIT: u32 = WM_USER + 436;
const RUNTIME: &str = "ShellAppRuntime.exe";
/// They stay behind when Explorer leaves, and nobody can open them any more.
const HELPERS: [&str; 5] = ["StartMenuExperienceHost.exe", "SearchHost.exe", "ShellExperienceHost.exe", "Widgets.exe", "WidgetBoard.exe"];

/// Apps that other programs open most, and what opens them. Never in the background, so one that runs was wanted.
const WANTED: [(&str, &str); 2] = [("SystemSettings.exe", "ms-settings:"), ("CalculatorApp.exe", "calculator:")];

fn note() -> PathBuf {
    data_dir().join("alone.txt")
}
/// Explorer has left because we asked it to, and is not back.
pub fn on() -> bool {
    note().exists() && explorer_bars().is_empty()
}
/// Something is left to be put right: after `leave`, until `back` has seen a taskbar.
pub fn owed() -> bool {
    note().exists()
}
/// At the start of the dock. The note can be from before the last sign-out.
pub fn look() {
    if !explorer_bars().is_empty() {
        let _ = std::fs::remove_file(note());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum No {
    /// Windows has no runtime for its apps here, so they would not open.
    Runtime,
    /// We run as administrator, and an Explorer started by us would as well.
    Rights,
    /// Too early. Seconds to wait.
    Young(u64),
    /// Folders are open, which would close.
    Folders,
    /// There is none, or it did not go.
    Explorer,
}

fn runtime() -> PathBuf {
    PathBuf::from(windows_folder()).join("System32").join(RUNTIME)
}
/// Whether this Windows can do without Explorer, and we may see to it.
pub fn possible() -> bool {
    runtime().is_file() && !raised()
}

/// Ask Explorer to leave, and wait until it has. Takes seconds.
pub fn leave() -> std::result::Result<(), No> {
    if !runtime().is_file() {
        return Err(No::Runtime);
    }
    if raised() {
        return Err(No::Rights);
    }
    let bar = explorer_bars().into_iter().next().ok_or(No::Explorer)?;
    let pid = crate::wins::pid(bar);
    let age = age(pid).ok_or(No::Explorer)?;
    if age < SETTLED {
        return Err(No::Young(SETTLED - age));
    }
    if folders(pid) {
        return Err(No::Folders);
    }
    // First the note: from here on somebody has to bring it back.
    skew_core::store::write_atomic(&note(), b"Explorer was asked to leave. Skew brings it back.").map_err(|_| No::Explorer)?;
    let asked = unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).map_err(|_| No::Explorer);
        p.map(|p| {
            let gone = PostMessageW(Some(bar), EXIT, WPARAM(0), LPARAM(0)).is_ok() && WaitForSingleObject(p, 15_000) == WAIT_OBJECT_0;
            let _ = CloseHandle(p);
            gone
        })
    };
    if asked != Ok(true) {
        // Never by force: Windows would start it again at once.
        look();
        return Err(No::Explorer);
    }
    hide_minimized();
    end_all(&HELPERS);
    Ok(())
}

/// Bring Explorer back, with its taskbar. Safe to call at any time and from any process. `false` if none came.
pub fn back() -> bool {
    if !owed() {
        return true;
    }
    // It ends with everything else, and the next sign-in starts it.
    if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 {
        return false;
    }
    // Several look after it, and one Explorer is enough: a second one would only open a folder.
    let turn = unsafe { CreateMutexW(None, false, w!("Local\\SkewBringsExplorerBack")) }.ok();
    if let Some(t) = turn {
        unsafe { WaitForSingleObject(t, 60_000) };
    }
    let there = |secs: u64| wait(secs, || !explorer_bars().is_empty());
    let mut fine = !explorer_bars().is_empty();
    for again in [false, true, true] {
        if fine {
            break;
        }
        // While another program is the desktop, Explorer only opens a folder.
        stop_runtime();
        if let Ok(g) = unsafe { FindWindowW(GROUND, None) } {
            let _ = unsafe { SendMessageTimeoutW(g, LEAVE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, None) };
        }
        if again {
            // One that only shows folders may have taken the request.
            end_all(&["explorer.exe"]);
        }
        let dir = windows_folder();
        let _ = Command::new(format!(r"{dir}\explorer.exe")).current_dir(&dir).env_remove("SKEW_HANDED_ON").spawn();
        fine = there(15);
    }
    if fine {
        let _ = std::fs::remove_file(note());
    }
    if let Some(t) = turn {
        unsafe {
            let _ = ReleaseMutex(t);
            let _ = CloseHandle(t);
        }
    }
    fine
}

/// Does opening this need the runtime? Apps from packages by their id, and what they answer to, such as `ms-settings:`.
pub fn needs(target: &str) -> bool {
    let t = target.to_lowercase();
    if t.starts_with("shell:appsfolder\\") {
        return t.contains('!');
    }
    let Some((scheme, _)) = t.split_once(':') else { return false };
    // One letter is a drive.
    scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !["http", "https", "file", "shell", "steam", "mailto"].contains(&scheme)
}
/// Without Explorer, an Explorer that is not told what to show becomes the desktop again. Whoever opens it here wants to see folders.
pub fn would_return(target: &str) -> bool {
    let t = target.to_lowercase();
    t.rsplit('\\').next().is_some_and(|n| n == "explorer.exe" || n == "explorer" || n == "microsoft.windows.explorer")
}
/// See to it that apps of Windows can open. Returns when they can; takes a second the first time, and nothing with Explorer there.
pub fn ready() {
    if !on() || !shell_window().is_invalid() && opens_apps() {
        return;
    }
    if let Ok(g) = unsafe { FindWindowW(GROUND, None) } {
        let _ = unsafe { PostMessageW(Some(g), READY, WPARAM(0), LPARAM(0)) };
        wait(8, || !shell_window().is_invalid() && opens_apps() && !find(&HELPERS[..3]).is_empty());
    }
}
/// The window of the runtime is there before the part that opens apps is. An app opened in between stays out of sight for good.
fn opens_apps() -> bool {
    const SHELL: GUID = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);
    unsafe {
        let ours = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let there = CoCreateInstance::<_, IUnknown>(&SHELL, None, CLSCTX_LOCAL_SERVER).is_ok();
        if ours {
            CoUninitialize();
        }
        there
    }
}
fn shell_window() -> HWND {
    unsafe { GetShellWindow() }
}

/// For the process that paints the desktop: start the runtime if it does not run.
pub fn start_runtime() {
    if on() && find(&[RUNTIME]).is_empty() {
        let _ = Command::new(runtime()).current_dir(windows_folder()).spawn();
    }
}
pub fn runtime_runs() -> bool {
    !find(&[RUNTIME]).is_empty()
}
pub fn stop_runtime() {
    if runtime_runs() {
        end_all(&[RUNTIME]);
        end_all(&HELPERS);
        // Closed long ago, but still there in case they are opened again. They would wait for the runtime that is gone.
        end_all(&WANTED.map(|w| w.0));
    }
}
/// One of the apps other programs open.
pub struct App {
    which: usize,
    pub pid: u32,
    /// Seconds since it was started.
    pub age: u64,
    /// It has a window that can be seen, or that is put away.
    pub shown: bool,
}
pub fn apps() -> Vec<App> {
    let mut out: Vec<App> = vec![];
    for (which, w) in WANTED.iter().enumerate() {
        out.extend(find(&[w.0]).into_iter().filter_map(|pid| Some(App { which, pid, age: age(pid)?, shown: false })));
    }
    // The window belongs to Windows; what is in it is a window of the app.
    let mut at = None;
    while let Some(h) = (!out.is_empty()).then(|| unsafe { FindWindowExW(None, at, w!("ApplicationFrameWindow"), None) }.ok()).flatten() {
        at = Some(h);
        if unsafe { IsIconic(h).as_bool() || IsWindowVisible(h).as_bool() && !crate::wins::cloaked(h) } {
            if let Ok(inner) = unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) } {
                let pid = crate::wins::pid(inner);
                out.iter_mut().filter(|a| a.pid == pid).for_each(|a| a.shown = true);
            }
        }
    }
    out
}
/// It has been opened before Windows could, by another program or a moment too early, and would stay out of sight for good.
/// Help does not reach it any more, so it is ended and opened again.
pub fn help(a: &App) {
    let (exe, open) = WANTED[a.which];
    ready();
    if on() && !shell_window().is_invalid() {
        end_all(&[exe]);
        util::open(open);
    }
}
/// Is a window open that would be gone without the runtime?
pub fn runtime_used() -> bool {
    unsafe extern "system" fn look(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return true.into();
            }
            let framed = match crate::wins::class(h).as_str() {
                "ApplicationFrameWindow" => true,
                // The overlay for screenshots, questions of Windows, emoji.
                "XamlWindow" | "Windows.UI.Core.CoreWindow" | "Shell_SystemDialog" | "Shell_SystemDialogProxy" => false,
                _ => return true.into(),
            };
            let shown = IsIconic(h).as_bool() || !crate::wins::cloaked(h);
            if shown && (!framed || !crate::wins::title(util::id(h)).is_empty()) {
                *(l.0 as *mut bool) = true;
                return false.into();
            }
            true.into()
        }
    }
    let mut used = false;
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&mut used as *mut _ as isize)) };
    used
}

/// Say which window shows them all, or that none does. Not in the documentation, so it is looked for: a version of Windows without it
/// has to start Skew all the same.
fn set_taskman(h: HWND) -> bool {
    unsafe {
        let Ok(user) = GetModuleHandleW(w!("user32.dll")) else { return false };
        let Some(f) = GetProcAddress(user, s!("SetTaskmanWindow")) else { return false };
        let f: unsafe extern "system" fn(HWND) -> BOOL = std::mem::transmute(f);
        f(h).as_bool()
    }
}
/// Without a desktop of Windows, a window that is put away leaves a small bar above the edge of the screen. Explorer switches that off
/// for itself, which counts only as long as there is a window that says it shows them all: its taskbar, and here the one that paints
/// the desktop. To be called again and again by that, since apps of Windows bring a desktop of their own along, and take it with them.
pub fn hold_minimized(h: HWND) {
    unsafe {
        // It says no as long as there is one, this one included.
        if !set_taskman(h) {
            return;
        }
        hide_minimized();
        // Those that were put away in between.
        unsafe extern "system" fn look(h: HWND, _: LPARAM) -> BOOL {
            unsafe {
                let mut r = RECT::default();
                if IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.left > -30_000 {
                    let _ = SetWindowPos(h, None, -32_000, -32_000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
            }
            true.into()
        }
        let _ = EnumWindows(Some(look), LPARAM(0));
    }
}
/// Explorer wants the place for its taskbar.
pub fn release_minimized() {
    set_taskman(HWND::default());
}
fn hide_minimized() {
    let mut m = MINIMIZEDMETRICS { cbSize: size_of::<MINIMIZEDMETRICS>() as u32, ..Default::default() };
    unsafe {
        let p = Some(&mut m as *mut _ as *mut _);
        if SystemParametersInfoW(SPI_GETMINIMIZEDMETRICS, m.cbSize, p, Default::default()).is_ok() && m.iArrange.0 & ARW_HIDE == 0 {
            m.iArrange = MINIMIZEDMETRICS_ARRANGE(m.iArrange.0 | ARW_HIDE);
            let _ = SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS, m.cbSize, Some(&mut m as *mut _ as *mut _), Default::default());
        }
    }
}

fn wait(secs: u64, what: impl Fn() -> bool) -> bool {
    let since = Instant::now();
    loop {
        if what() {
            return true;
        }
        if since.elapsed() > Duration::from_secs(secs) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
/// Seconds since a process was started.
fn age(pid: u32) -> Option<u64> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut born, mut a, mut b, mut c) = Default::default();
        let r = GetProcessTimes(p, &mut born, &mut a, &mut b, &mut c);
        let _ = CloseHandle(p);
        r.ok()?;
        let born = ((born.dwHighDateTime as u64) << 32 | born.dwLowDateTime as u64) / 10_000_000;
        Some((util::now() as u64 + 11_644_473_600).saturating_sub(born))
    }
}
/// The half of an administrator that has the rights. Where Windows does not split them, Explorer has them too.
fn raised() -> bool {
    unsafe {
        let (mut t, mut kind, mut n) = (HANDLE::default(), TOKEN_ELEVATION_TYPE::default(), 0);
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return true;
        }
        let r = GetTokenInformation(t, TokenElevationType, Some(&mut kind as *mut _ as _), size_of::<TOKEN_ELEVATION_TYPE>() as u32, &mut n);
        let _ = CloseHandle(t);
        r.is_err() || kind == TokenElevationTypeFull
    }
}
/// Whether this Explorer shows folders.
fn folders(pid: u32) -> bool {
    let mut at = None;
    while let Ok(h) = unsafe { FindWindowExW(None, at, w!("CabinetWClass"), None) } {
        if crate::wins::pid(h) == pid {
            return true;
        }
        at = Some(h);
    }
    false
}
/// Processes of Windows with these names, of whoever is signed in here.
fn find(names: &[&str]) -> Vec<u32> {
    let mut out = vec![];
    unsafe {
        let session = |pid: u32| {
            let mut s = 0;
            ProcessIdToSessionId(pid, &mut s).ok().map(|_| s)
        };
        let ours = session(GetCurrentProcessId());
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            let name = util::text(&e.szExeFile);
            if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) && session(e.th32ProcessID) == ours {
                out.push(e.th32ProcessID);
            }
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    // Anybody can call a program like that. Widgets lie with the apps.
    let homes = [windows_folder().to_lowercase() + "\\", std::env::var("ProgramFiles").unwrap_or_default().to_lowercase() + "\\windowsapps\\"];
    out.retain(|p| util::process_path(*p).is_some_and(|p| homes.iter().any(|h| p.to_lowercase().starts_with(h))));
    out
}
/// End them, and wait until they are gone.
fn end_all(names: &[&str]) {
    for pid in find(names) {
        unsafe {
            if let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                // 1 is what Explorer ends with when it is not to come back by itself.
                let _ = TerminateProcess(p, 1);
                WaitForSingleObject(p, 3000);
                let _ = CloseHandle(p);
            }
        }
    }
}

/// Below which window one goes that is to lie on the desktop, behind all others. `None` when it is there already.
pub fn lowest(h: HWND) -> Option<HWND> {
    let Ok(ground) = (unsafe { FindWindowW(GROUND, None) }) else { return Some(HWND_BOTTOM) };
    match unsafe { GetWindow(ground, GW_HWNDPREV) } {
        Ok(above) if above == h => None,
        Ok(above) => Some(above),
        Err(_) => Some(HWND_TOP),
    }
}
/// The part of a screen that maximised windows may fill. Explorer works that out from its taskbar; without it, we say so.
pub fn work_area(r: RECT) {
    let mut r = r;
    let _ = unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as *mut _), SPIF_SENDCHANGE) };
}
static AWAY: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(vec![]);
/// All windows were put away, and still are.
pub fn desktop_shown() -> bool {
    !AWAY.lock().unwrap_or_else(|e| e.into_inner()).is_empty() && crate::wins::Lister::default().list().iter().all(|w| w.minimized)
}
/// Put all windows away, or bring back those that were.
pub fn toggle_desktop() {
    let mut away = AWAY.lock().unwrap_or_else(|e| e.into_inner());
    let open: Vec<_> = crate::wins::Lister::default().list().into_iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
    if open.is_empty() {
        // The one that was in front comes last.
        for h in away.drain(..).rev().filter(|h| crate::wins::exists(*h)) {
            let _ = unsafe { ShowWindowAsync(hwnd(h), SW_RESTORE) };
        }
    } else {
        open.iter().for_each(|h| crate::wins::minimize(*h));
        *away = open;
    }
}
/// The window that runs a command, from the part of Windows that Explorer has it from.
pub fn run_dialog() -> bool {
    Command::new(format!(r"{}\System32\rundll32.exe", windows_folder())).arg("shell32.dll,#61").spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_needs_the_runtime() {
        for yes in ["ms-settings:display", "calculator:", "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "ms-screenclip:"] {
            assert!(needs(yes), "{yes}");
        }
        for no in [
            "https://example.com",
            r"C:\Windows\notepad.exe",
            "notepad.exe",
            "explorer.exe",
            "shell:RecycleBinFolder",
            "steam://run/1",
            r"shell:AppsFolder\{6D809377-6AF0-444B-8957-A3773F02200E}\a.exe",
        ] {
            assert!(!needs(no), "{no}");
        }
    }
    #[test]
    fn knows_an_explorer_that_is_told_nothing() {
        for yes in ["explorer.exe", r"C:\Windows\Explorer.EXE", r"shell:AppsFolder\Microsoft.Windows.Explorer"] {
            assert!(would_return(yes), "{yes}");
        }
        assert!(!would_return(r"C:\Tools\iexplorer.exe"));
    }
    #[test]
    fn a_process_has_an_age_and_a_name() {
        assert!(age(std::process::id()).is_some_and(|a| a < 3600));
        assert!(find(&["no such thing.exe"]).is_empty());
    }
}
