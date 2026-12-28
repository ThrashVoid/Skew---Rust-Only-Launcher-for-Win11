#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod acts;
mod alone;
mod app;
mod clips;
mod disk;
mod drop;
mod explorer;
mod guard;
mod icons;
mod input;
mod install;
mod jobs;
mod layout;
mod market;
mod measure;
mod overlay;
mod pick;
mod render;
mod search;
mod state;
mod surface;
mod take;
mod ui;
mod uia;
mod update;
mod views;
mod win;

use skew_platform::{saving, taskbar, util};
use std::panic::AssertUnwindSafe;
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "skew [option]
  (nothing)     start, or open the settings of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --measure     like --try, for half a minute: writes how fast Skew is here, and what it costs, to a file
  --tasks       the task manager
  --files       the file manager, at a folder if one is named
  --video       the video editor, with the videos that are named
  --view        shows pictures and plays videos: the ones that are named, or the whole folder around one
  --debloat     turn off what is annoying in Windows, and take it back; with --undo all without the window
  --wallpaper   choose moving wallpapers and widgets
  --desktop     what shows them behind the icons; Skew starts it by itself; with --quit it ends
  --ground      the desktop while Windows runs without Explorer; Skew starts it by itself
  --apps        what Start knows, one app a line, to a file if one is named: how it is listed, whether it has an icon
  --quit        end the running copy
  --restore     bring the Windows taskbar back, and let Explorer open folders again
  --install     copy to your programs, with a shortcut
  --uninstall   remove that copy; with --quiet without questions, with --quiet --purge the settings too
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if matches!(first, "--render" | "--tasks" | "--files" | "--video" | "--view" | "--debloat" | "--wallpaper" | "--desktop" | "--ground" | "--apps" | "--help" | "-h" | "/?" | "--version") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    skew_core::i18n::set_language(util::system_look().language);
    match first {
        // Before anything that may have to wait: this is what people open when nothing else answers.
        "--tasks" => skew_tasks::run(&args[1..]),
        "--files" => skew_files::run(&args[1..]),
        "--video" => skew_video::run(&args[1..]),
        "--view" => skew_view::run(&args[1..]),
        "--debloat" => skew_debloat::run(&args[1..]),
        "--wallpaper" => skew_desktop::choose(&args[1..]),
        "--desktop" => skew_desktop::run(&args[1..]),
        "--ground" => skew_ground::run(&args[1..]),
        "--apps" => jobs::list_apps(args.get(1).cloned()),
        "" | "--try" => run(first == "--try", None),
        "--measure" => run(true, Some(measure::Measure::new(args.get(1).map(Into::into)))),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => {
            skew_files::takeover::give_back();
            saving::restore();
            skew_platform::alone::back();
            taskbar::restore()
        }
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
        }
        "--install" => end(install::install()),
        "--uninstall" => end(install::uninstall(&args[1..])),
        // For installer/skew.nsi, before and after it copies the file.
        "--make-room" if arg(2) == "--quiet" => std::process::exit(install::make_room(std::path::Path::new(arg(1))).is_err() as i32),
        "--make-room" => end(install::make_room(std::path::Path::new(arg(1)))),
        "--set-up" => end(install::set_up()),
        "--claude-statusline" => install::claude_line(),
        "--version" => println!("{} {}", skew_core::APP, env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
    if matches!(first, "--video" | "--view" | "--wallpaper" | "--desktop") {
        util::end();
    }
}

fn run(trial: bool, measure: Option<measure::Measure>) {
    if let Some(pid) = update::older_runs().filter(|_| !trial) {
        win::call(win::Call::Quit);
        guard::ended(pid, Duration::from_secs(10));
    }
    let since = Instant::now();
    while !guard::alone() {
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(pid) if !guard::ended(pid, Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    skew_platform::ahead::read();
    let var = |k: &str| std::env::var(k).ok();
    let screens = var("SKEW_SCREEN").map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, hands_off: measure.is_some() || var("SKEW_TEST").is_some(), screens };
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden, and Windows saving energy.
        saving::restore();
        skew_platform::alone::look();
        taskbar::give_back(PATIENCE);
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", skew_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    match std::panic::catch_unwind(AssertUnwindSafe(|| app::start(how, measure))) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            saving::finish();
            skew_platform::alone::back();
            taskbar::give_back(PATIENCE);
            install::failed(&e);
            std::process::exit(1);
        }
        Err(_) => {
            saving::finish();
            taskbar::give_back(PATIENCE);
            std::process::exit(guard::PANIC as i32);
        }
    }
}
