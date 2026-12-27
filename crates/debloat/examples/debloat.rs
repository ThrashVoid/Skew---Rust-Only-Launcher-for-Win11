//! The debloat tools on their own, without the dock: `debloat`, or `debloat --picture out.png [light] [apps|undo|review]`.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // What the dock passes on begins after `--debloat`.
    let from = args.first().is_some_and(|a| a == "--debloat") as usize;
    skew_debloat::run(&args[from..]);
}
#[cfg(not(windows))]
fn main() {}
