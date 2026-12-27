//! The task manager on its own, without the dock: `tasks`, or `tasks --picture out.png [light] [open|warn] [de]`.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // What the dock passes on begins after `--tasks`.
    let from = args.first().is_some_and(|a| a == "--tasks") as usize;
    match args.first().map(|a| a.as_str()) {
        Some("--key") => {
            skew_tasks::open();
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        _ => skew_tasks::run(&args[from..]),
    }
}
#[cfg(not(windows))]
fn main() {}
