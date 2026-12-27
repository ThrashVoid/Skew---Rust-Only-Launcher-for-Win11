//! Starting the task manager, from outside and from inside.
use skew_platform::procs::{self, Ended};
use skew_platform::{taskbar, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::{h, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// Set to bring the window that is there to the front.
const SHOW: &HSTRING = h!("Local\\SkewTasks-Show");
/// Set by the window once it has done that, or has come up.
const HERE: &HSTRING = h!("Local\\SkewTasks-Here");
/// How long to wait for a sign of life before the Task Manager of Windows is started instead.
const PATIENCE: Duration = Duration::from_secs(6);

/// A named signal that falls back once somebody has seen it.
pub struct Signal(HANDLE);
unsafe impl Send for Signal {}
impl Signal {
    /// And whether it was there already.
    fn new(name: &HSTRING) -> Option<(Signal, bool)> {
        unsafe {
            let h = CreateEventW(None, false, false, name).ok()?;
            Some((Signal(h), GetLastError() == ERROR_ALREADY_EXISTS))
        }
    }
    fn there(name: &HSTRING) -> Option<Signal> {
        unsafe { OpenEventW(EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE, false, name) }.ok().map(Signal)
    }
    fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
    pub fn wait(&self, time: Option<Duration>) -> bool {
        unsafe { WaitForSingleObject(self.0, time.map_or(INFINITE, |t| t.as_millis() as u32)) == WAIT_OBJECT_0 }
    }
}
impl Drop for Signal {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The Task Manager of Windows.
pub fn other() {
    util::run(&format!(r"{}\System32\Taskmgr.exe", procs::windows_folder()), "", false);
}

/// Show the task manager. Returns at once; if nothing comes up, the one of Windows does.
pub fn open() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Relaxed) {
        return;
    }
    util::thread("tasks", || {
        if !start() {
            other();
        }
        BUSY.store(false, Relaxed);
    });
}
fn start() -> bool {
    let Some((here, _)) = Signal::new(HERE) else { return false };
    // Left over from a window that came up when nobody waited.
    here.wait(Some(Duration::ZERO));
    skew_platform::wins::let_forward();
    if let Some(show) = Signal::there(SHOW) {
        show.set();
        return here.wait(Some(PATIENCE));
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    // Ahead of whatever keeps the computer busy.
    let Ok(mut child) = Command::new(exe).arg("--tasks").creation_flags(HIGH_PRIORITY_CLASS.0).spawn() else { return false };
    let since = Instant::now();
    while since.elapsed() < PATIENCE {
        if here.wait(Some(Duration::from_millis(100))) {
            return true;
        }
        if child.try_wait().is_ok_and(|s| s.is_some()) {
            return false;
        }
    }
    // Too late now: two of them would be one too many.
    let _ = child.kill();
    false
}

/// Tell whoever started us that we are there.
pub fn arrived() {
    if let Some(s) = Signal::there(HERE) {
        s.set();
    }
}

/// `skew --tasks`, with the options after that.
/// `--end pid:born …` ends these and shows nothing; it is how one window asks for the rights of an administrator.
/// `--list file` writes what runs and what it took during three seconds, to compare with what others say.
/// `--picture file.png [light] [language]` draws the window with made-up numbers.
pub fn run(args: &[String]) {
    match args.first().map(|s| s.as_str()) {
        Some("--end") => {
            let ids = args[1..].iter().filter_map(|a| a.split_once(':')).filter_map(|(p, b)| Some(skew_core::procs::Id { pid: p.parse().ok()?, born: b.parse().ok()? }));
            let bad = ids.map(procs::end).filter(|e| !matches!(e, Ended::Done | Ended::Gone)).count();
            std::process::exit(bad.min(100) as i32);
        }
        Some("--list") => {
            let mut l = procs::Looker::default();
            l.look();
            std::thread::sleep(Duration::from_secs(3));
            let lines: String = l.look().iter().map(|p| format!("{}\t{}\t{}\t{:.5}\t{}\t{:.0}\n", p.id.pid, p.id.born, p.name, p.cpu, p.memory, p.moved)).collect();
            if std::fs::write(args.get(1).map_or("processes.txt", |s| s.as_str()), lines).is_err() {
                std::process::exit(1);
            }
        }
        Some("--picture") => {
            if let Err(e) = crate::view::picture(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        _ => {
            let Some((show, there)) = Signal::new(SHOW) else { return other() };
            if there {
                // It answers by coming forward. If it does not, it hangs, and the way around it is the one of Windows.
                let here = Signal::new(HERE);
                skew_platform::wins::let_forward();
                show.set();
                if !here.is_some_and(|h| h.0.wait(Some(PATIENCE))) {
                    other();
                }
                return;
            }
            // However it was started.
            unsafe {
                let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
            }
            if crate::view::show(show).is_err() {
                other();
            }
        }
    }
}

/// Ask the dock to end, and see to it that the taskbar of Windows is back.
pub fn quit() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe).arg("--quit").status();
    }
    taskbar::restore();
}
