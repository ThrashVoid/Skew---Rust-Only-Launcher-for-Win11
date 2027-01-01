//! SkewPlay's moving cover and lyrics as a wallpaper, while it plays.
//!
//! A second, small copy of SkewPlay (`/w` and the number of a window) fills one of our windows behind the icons. What was
//! chosen as wallpaper lies below it all the time, so nothing is missing before it comes and after it ends. It runs only
//! while something plays and somebody can see it.
use crate::behind::{fade, show};
use skew_core::lyrics;
use skew_platform::util::{self, hwnd};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GetWindowRect, IsWindow, SetWindowPos, GW_CHILD, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};

/// The first one that can do this.
const SINCE: [u32; 3] = [5, 4, 0];
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\SkewPlay";
/// From its window being there until something is drawn in it.
const SETTLE: Duration = Duration::from_millis(900);
const FADE: Duration = Duration::from_millis(420);
/// Unseen for so long, it gives its memory back. It takes a moment to start, so not at once.
const UNSEEN: Duration = Duration::from_secs(60);
/// Without a window after this it never gets one.
const LATE: Duration = Duration::from_secs(25);
/// One that ends sooner than this has failed, and after so many of them it is left alone until the settings are read anew.
const SHORT: Duration = Duration::from_secs(8);
const FAILS: u32 = 3;
const EACH: u32 = 1000;

/// The program, if it is there and new enough.
pub fn program() -> Option<PathBuf> {
    let version = util::reg_text(HKEY_CURRENT_USER, KEY, "DisplayVersion")?;
    let mut v = version.split('.').map(|p| p.trim().parse::<u32>().unwrap_or(0));
    if [(); 3].map(|_| v.next().unwrap_or(0)) < SINCE {
        return None;
    }
    let folder = util::reg_text(HKEY_CURRENT_USER, KEY, "InstallLocation").filter(|f| !f.is_empty())?;
    Some(PathBuf::from(folder).join("SkewPlay.exe")).filter(|p| p.is_file())
}
/// What it writes down about its song. Its folder still has the name it had before.
fn note() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"NIGTUBE-Rust\now.json"))
}
/// When it last did.
fn written() -> Option<SystemTime> {
    std::fs::metadata(note()?).ok().filter(|m| m.is_file() && m.len() < 1 << 20)?.modified().ok()
}
fn plays() -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64());
    note().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| lyrics::plays(&t, now))
}

/// Its window starts far outside of the screen, and may still be there when it comes into ours.
fn settle(h: HWND, sheet: HWND) {
    let (mut a, mut b) = (RECT::default(), RECT::default());
    unsafe {
        if GetWindowRect(h, &mut a).is_ok() && GetWindowRect(sheet, &mut b).is_ok() && (a.left, a.top) != (b.left, b.top) {
            // It may be busy, and nobody waits for it.
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

struct Run {
    child: Child,
    sheet: isize,
    begun: Instant,
    /// Since when its window lies in ours.
    up: Option<Instant>,
    alpha: u8,
    unseen: Option<Instant>,
}
#[derive(Default)]
pub struct Guest {
    run: Option<Run>,
    /// Nothing played when this was written, or the guest ended by itself since. Only news start it again.
    done: Option<SystemTime>,
    fails: u32,
    starts: u32,
    /// How the last one ended, for the report.
    end: String,
}
impl Guest {
    /// Nothing of what lies below it can be seen.
    pub fn covers(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.alpha == 255 && r.unseen.is_none())
    }
    /// The settings were read: try again.
    pub fn forgive(&mut self) {
        (self.fails, self.done) = (0, None);
    }
    pub fn stop(&mut self) {
        if let Some(mut r) = self.run.take() {
            self.done = None;
            show(r.sheet, false);
            fade(r.sheet, 0);
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }
    /// See to it. `sheet` is where it belongs, if it is wanted at all. Gives when to do so again, in milliseconds.
    pub fn turn(&mut self, sheet: Option<isize>, seen: bool) -> Option<u32> {
        let Some(sheet) = sheet else {
            self.stop();
            return None;
        };
        if !unsafe { IsWindow(Some(hwnd(sheet))) }.as_bool() {
            // Explorer went and took it along, which is no fault of the guest. There will be another sheet.
            self.stop();
            return Some(EACH);
        }
        if let Some(r) = &mut self.run {
            let ended = r.child.try_wait();
            let over = !matches!(ended, Ok(None));
            let late = r.up.is_none() && r.unseen.is_none() && r.begun.elapsed() > LATE;
            if over || late {
                self.fails = if late || r.begun.elapsed() < SHORT { self.fails + 1 } else { 0 };
                let code = ended.ok().flatten().and_then(|c| c.code());
                self.end = format!("code {code:?} up {} after {} ms", r.up.is_some(), r.begun.elapsed().as_millis());
                self.stop();
                self.done = written();
            } else if r.sheet != sheet {
                self.stop();
            }
        }
        let Some(r) = &mut self.run else {
            // Whoever can see the desktop again asks at once.
            if !seen || self.fails >= FAILS {
                return None;
            }
            let when = written();
            if when.is_some() && when != self.done {
                self.done = when;
                if plays() {
                    self.start(sheet);
                }
            }
            return Some(EACH);
        };
        if !seen {
            let since = *r.unseen.get_or_insert_with(|| {
                // It draws nothing in a window that is hidden.
                show(r.sheet, false);
                Instant::now()
            });
            let left = UNSEEN.saturating_sub(since.elapsed());
            if left.is_zero() {
                // Whoever comes back wants to see it again.
                self.stop();
                return None;
            }
            return Some(left.as_millis() as u32 + 20);
        }
        if let Some(t) = r.unseen.take() {
            r.begun += t.elapsed();
            show(r.sheet, true);
        }
        if let Ok(h) = unsafe { GetWindow(hwnd(r.sheet), GW_CHILD) } {
            r.up.get_or_insert_with(Instant::now);
            settle(h, hwnd(r.sheet));
        }
        if r.alpha == 255 {
            return Some(EACH);
        }
        let Some(t) = r.up.map(|u| u.elapsed()) else { return Some(100) };
        if t < SETTLE {
            return Some((SETTLE - t).as_millis() as u32 + 1);
        }
        let k = ((t - SETTLE).as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        // Slow at both ends.
        r.alpha = (k * k * (3.0 - 2.0 * k) * 255.0).round() as u8;
        fade(r.sheet, r.alpha);
        Some(15)
    }
    fn start(&mut self, sheet: isize) {
        let child = program().and_then(|p| Command::new(p).args(["/w", &sheet.to_string()]).spawn().ok());
        match child {
            Some(child) => {
                // It has to be there for its guest to draw, but not to be seen yet.
                fade(sheet, 0);
                show(sheet, true);
                self.starts += 1;
                self.run = Some(Run { child, sheet, begun: Instant::now(), up: None, alpha: 0, unseen: None });
            }
            None => self.fails += 1,
        }
    }
    pub fn report(&self) -> String {
        let r = self.run.as_ref();
        let state = r.map_or("none".into(), |r| format!("pid {} up {} alpha {} seen {}", r.child.id(), r.up.is_some(), r.alpha, r.unseen.is_none()));
        format!("guest {state} starts {} fails {} last {}\n", self.starts, self.fails, self.end)
    }
}
impl Drop for Guest {
    fn drop(&mut self) {
        self.stop();
    }
}
