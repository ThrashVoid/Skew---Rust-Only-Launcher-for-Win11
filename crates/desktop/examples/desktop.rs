//! The desktop on its own, without the dock: `desktop`, or what comes after `--desktop` and `--wallpaper` of Skew.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    use windows::Win32::UI::HiDpi::*;
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let from = args.first().is_some_and(|a| a == "--desktop") as usize;
    skew_desktop::run(&args[from..]);
}
#[cfg(not(windows))]
fn main() {}
