//! The video editor on its own, without the dock: `video [files]`, or `video --picture out.png video.mp4 [light] [de]`.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // What the dock passes on begins after `--video`.
    let from = args.first().is_some_and(|a| a == "--video") as usize;
    skew_video::run(&args[from..]);
}
#[cfg(not(windows))]
fn main() {}
