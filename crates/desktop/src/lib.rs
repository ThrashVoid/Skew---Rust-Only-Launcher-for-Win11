#![cfg(windows)]
//! What lies behind the icons: the living wallpaper and the widgets.
//!
//! A process of its own, `skew --desktop`, so that it can never slow down the dock, and turning it off gives back all
//! that it took. The wallpaper of Windows is not touched: ours lies over it, and is gone when we are.
pub mod behind;
mod cores;
pub mod faces;
pub mod far;
pub mod gpu;
pub mod host;
pub mod media;
pub mod shots;
pub mod skins;
pub mod sound;
pub mod studio;
pub mod wall;

use skew_core::color::{self, Color};
use skew_core::store::Todo;

/// What the dock hears as `SkewShellCall` when the small picture of the wallpaper is another one, or gone.
pub const STILL: isize = 3;
/// The same for somebody who wants to search.
pub const SEARCH: isize = 4;
/// `false` when there is no dock.
pub(crate) fn tell_dock(what: isize) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW, RegisterWindowMessageW};
    unsafe {
        let Ok(h) = FindWindowW(windows::core::w!("SkewShell"), None) else { return false };
        // The click was ours, so only we can let the dock come to the front.
        let mut dock = 0;
        GetWindowThreadProcessId(h, Some(&mut dock));
        let _ = AllowSetForegroundWindow(dock);
        PostMessageW(Some(h), RegisterWindowMessageW(windows::core::w!("SkewShellCall")), WPARAM(what as usize), LPARAM(0)).is_ok()
    }
}

/// The colour for everything, as somebody has chosen it or as the dock has found it in the wallpaper.
pub(crate) fn accent(look: &skew_core::config::Look, found: Option<Color>) -> Color {
    let written = || std::fs::read_to_string(skew_platform::util::data_dir().join("accent")).ok().and_then(|c| Color::parse(&c));
    let c = match look.accent.as_str() {
        "windows" => skew_platform::util::system_look().accent.map(|c| color::readable(color::rgb(c))),
        "" => found.or_else(written),
        c => Color::parse(c),
    };
    c.unwrap_or(color::PLAIN)
}

pub(crate) fn todos(text: &str) -> Option<Vec<Todo>> {
    if text.trim().is_empty() {
        return Some(vec![]);
    }
    serde_json::from_str(text).ok()
}

/// The same program again, for something else.
fn again(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
}
/// Open the window to choose wallpapers and widgets.
pub fn open_studio(args: &[&str]) {
    again(&[&["--wallpaper"], args].concat());
}
/// Start the desktop. It ends together with the dock, if there is one.
pub(crate) fn start() {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId};
    let mut dock = 0;
    unsafe {
        if let Ok(h) = FindWindowW(windows::core::w!("SkewShell"), None) {
            GetWindowThreadProcessId(h, Some(&mut dock));
        }
    }
    match dock {
        0 => again(&["--desktop"]),
        n => again(&["--desktop", &n.to_string()]),
    }
}
/// `skew --wallpaper`.
pub fn choose(args: &[String]) {
    if let Err(e) = studio::open(args) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// `skew --desktop`, with what comes after it: the number of the process to end with, or
/// `--reload`, `--report`, `--next` for the next wallpaper of those that take turns, and `--quit` for the one that runs.
pub fn run(args: &[String]) {
    let first = args.first().map_or("", |s| s.as_str());
    match first {
        "--reload" => drop(host::tell(host::RELOAD)),
        "--report" => drop(host::tell(host::REPORT)),
        "--next" => drop(host::tell(host::NEXT)),
        "--quit" => drop(host::tell(host::QUIT)),
        _ => {
            if let Err(e) = host::run(first.parse().ok()) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}
