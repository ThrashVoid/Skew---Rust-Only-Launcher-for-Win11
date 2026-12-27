//! The viewer on its own, without the dock: `view [files]`, or `view --picture out.png video.mp4 [film] [light] [de]`.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // What the dock passes on begins after `--view`.
    let from = args.first().is_some_and(|a| a == "--view") as usize;
    skew_view::run(&args[from..]);
}
#[cfg(not(windows))]
fn main() {}
