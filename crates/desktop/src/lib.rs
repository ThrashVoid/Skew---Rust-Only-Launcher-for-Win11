#![cfg(windows)]
//! What lies behind the icons: the living wallpaper and the widgets.
//!
//! A process of its own, `skew --desktop`, so that it can never slow down the dock, and turning it off gives back all
//! that it took. The wallpaper of Windows is not touched: ours lies over it, and is gone when we are.
pub mod behind;
pub mod faces;
pub mod gpu;
pub mod host;
pub mod media;
pub mod shots;
pub mod studio;
pub mod wall;

use skew_core::store::Todo;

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
/// `--reload`, `--report`, `--quit` for the one that runs.
pub fn run(args: &[String]) {
    let first = args.first().map_or("", |s| s.as_str());
    match first {
        "--reload" => drop(host::tell(host::RELOAD)),
        "--report" => drop(host::tell(host::REPORT)),
        "--quit" => drop(host::tell(host::QUIT)),
        _ => {
            if let Err(e) = host::run(first.parse().ok()) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
}
