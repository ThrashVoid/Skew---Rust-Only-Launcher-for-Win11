//! What the explorer takes from Skew: its colour, light or dark, and its language, as long as the explorer's own settings leave
//! them open. Skew keeps its settings in a file for each profile, and the dock writes the colour it found in the wallpaper beside
//! them. The explorer only reads both, and reads again when they change.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use gpui::App;

use crate::design::{self, Design};
use crate::i18n::Lang;
use crate::settings::{Settings, SettingsExt as _, ThemePref};

/// The colour while the dock has not written one: a quiet light grey, `skew_shapes::color::PLAIN`.
const PLAIN: u32 = 0xC3C9D6;
/// What `ACCENT` holds for "Windows' own".
const WINDOWS: u32 = u32::MAX;

static ACCENT: AtomicU32 = AtomicU32::new(PLAIN);
/// 0 as Windows, 1 light, 2 dark.
static THEME: AtomicU8 = AtomicU8::new(0);
static LANGUAGE: parking_lot::RwLock<String> = parking_lot::RwLock::new(String::new());

/// `skew_platform::util::data_dir`.
pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("SKEW_HOME") {
        return p.into();
    }
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Skew")
}

#[derive(Debug, Default, PartialEq)]
struct Look {
    accent: Option<u32>,
    theme: u8,
    design: Design,
    language: String,
}

/// The settings of the profile in use, as `skew_core::profile` finds them.
fn settings_file(data: &Path) -> PathBuf {
    let named = std::fs::read_to_string(data.join("profile.txt")).unwrap_or_default();
    let named = named.trim();
    let fits = (1..=40).contains(&named.len()) && named.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let folder = |id: &str| data.join("profiles").join(id);
    if fits && folder(named).is_dir() { folder(named) } else { folder("main") }.join("config.toml")
}

fn look(data: &Path) -> Look {
    let text = std::fs::read_to_string(settings_file(data)).unwrap_or_default();
    let all: toml::Table = toml::from_str(&text).unwrap_or_default();
    let get = |part: &str, name: &str| all.get(part).and_then(|p| p.get(name)).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let wallpaper = || std::fs::read_to_string(data.join("accent")).ok().and_then(|c| rf_win::accent::parse_hex(&c)).unwrap_or(PLAIN);
    Look {
        accent: match get("look", "accent").as_str() {
            "windows" => None,
            own => Some(rf_win::accent::parse_hex(own).unwrap_or_else(wallpaper)),
        },
        theme: match get("look", "theme").as_str() {
            "light" => 1,
            "dark" => 2,
            _ => 0,
        },
        design: design::named(&get("look", "design"), &get("look", "skin")),
        language: get("general", "language"),
    }
}

/// Reads Skew's settings; whether anything is different now.
pub fn read() -> bool {
    let l = look(&data_dir());
    let accent = l.accent.unwrap_or(WINDOWS);
    let mut changed = ACCENT.swap(accent, Ordering::Relaxed) != accent;
    changed |= THEME.swap(l.theme, Ordering::Relaxed) != l.theme;
    changed |= design::set_theme(l.design, l.accent.or_else(|| rf_win::accent::system_palette().map(|p| p.base())).unwrap_or(PLAIN));
    let mut language = LANGUAGE.write();
    changed |= *language != l.language;
    *language = l.language;
    changed
}

/// The colour for `rf_win::accent::set_override`: the explorer's own where one is chosen, else that of Skew's theme, else Skew's.
/// `None` is Windows' own.
pub fn accent(own: &str) -> Option<u32> {
    rf_win::accent::parse_hex(own).or_else(design::colour).or_else(|| Some(ACCENT.load(Ordering::Relaxed)).filter(|&c| c != WINDOWS))
}

pub fn theme(own: ThemePref) -> ThemePref {
    match (own, THEME.load(Ordering::Relaxed)) {
        // (Graphite and Clear are always dark, Daylight is always light)
        (ThemePref::System, _) if let Some(dark) = design::now().dark() => if dark { ThemePref::Dark } else { ThemePref::Light },
        (ThemePref::System, 1) => ThemePref::Light,
        (ThemePref::System, 2) => ThemePref::Dark,
        _ => own,
    }
}

pub fn language(own: Lang) -> Lang {
    let skew = LANGUAGE.read();
    if own == Lang::System && !skew.is_empty() && *skew != "auto" { rf_i18n::match_tag(&skew) } else { own }
}

/// Switches off what Skew leaves out or does itself, whatever a settings file says.
pub fn leave_out(s: &mut Settings) {
    s.dock_enabled = false;
    s.desktop_only = false;
    // (both only while Skew keeps the explorer ready, see `stay`)
    s.catch_explorer_windows = STAYS.load(Ordering::Relaxed) != 0;
    s.run_in_background = s.catch_explorer_windows;
    s.hide_tray_icon = true;
    s.quick_search = false;
    s.cursor_blur = false;
    s.cursor_shake = false;
    s.hyperdrive_enabled = false;
    s.auto_update = false;
    s.addons_auto_update = false;
    s.seasonal_decor = false;
    s.show_whats_new = false;
    s.quick_setup_closed = true;
    s.tips_off = true;
    s.star_asked = true;
    s.donate_never = true;
}

/// Whether folders open here. Another program's "Show in folder" then waits for a window that takes the file to select.
#[cfg(windows)]
pub use rf_win::explorer_catch::opens_folders;
#[cfg(not(windows))]
pub fn opens_folders() -> bool {
    false
}

/// `--stay <process>`: Skew starts this when folders are to open here. The explorer then waits without a window, so that a folder
/// is there at once, and takes over the windows of File Explorer that other programs open. It lasts as long as that process, which
/// is Skew itself; 0 ends it at once. Windows that are open stay open.
pub const STAY_ARG: &str = "--stay";
/// The same for the copy that runs already, followed by the number of the process.
pub const STAY_MSG: &str = "\u{1}stay ";
/// The process it stays for, 0 for none.
static STAYS: AtomicU32 = AtomicU32::new(0);

/// The process named on the command line.
pub fn stay_arg() -> Option<u32> {
    let mut args = std::env::args().skip(1);
    (args.next().as_deref() == Some(STAY_ARG)).then(|| args.next().and_then(|p| p.parse().ok()).unwrap_or(0))
}
pub fn stay(process: u32, cx: &mut App) {
    if STAYS.swap(process, Ordering::Relaxed) == process && process != 0 {
        return;
    }
    crate::settings::update(cx, leave_out);
    if process == 0 {
        return crate::last_window::settle(cx, false);
    }
    let (tx, rx) = futures::channel::oneshot::channel::<()>();
    let _ = std::thread::Builder::new().name("skew-there".into()).spawn(move || {
        rf_win::single_instance::wait_for_process(process);
        let _ = tx.send(());
    });
    cx.spawn(async move |cx| {
        let _ = rx.await;
        cx.update(|cx| {
            // (another Skew may have come in the meantime)
            if STAYS.load(Ordering::Relaxed) == process {
                stay(0, cx);
            }
        });
    })
    .detach();
}

/// What `--quit` says to the copy that runs. Unlike an Exit it is not followed while something is being copied.
pub const LEAVE_MSG: &str = "\u{1}leave";

/// `--version` and `--quit`, for Skew's setup and updater. `--quit` ends every copy of the program that runs. The answer is 0 when
/// none is left and 1 when one stays: files are being copied, or it does not answer.
pub fn command(arg: Option<&str>) -> Option<i32> {
    match arg? {
        "--version" => println!("Skew Files {}", env!("CARGO_PKG_VERSION")),
        "--quit" => return Some(quit()),
        // (there is nobody to let go)
        #[cfg(windows)]
        STAY_ARG if stay_arg() == Some(0) && !rf_win::single_instance::runs(&rf_win::single_instance::instance_name()) => {}
        _ => return None,
    }
    Some(0)
}
#[cfg(windows)]
fn quit() -> i32 {
    use rf_win::single_instance::{instance_name, runs, same_program_runs, send_to};
    let (main, preview) = (instance_name(), crate::look::ipc::app_name());
    let mut told = false;
    for _ in 0..80 {
        // (a copy that only just started may not listen yet: it is told again)
        if !told {
            told = if runs(&main) { send_to(&main, LEAVE_MSG) } else { send_to(&preview, &crate::look::ipc::Msg::Quit.encode()) };
        }
        if !runs(&main) && !runs(&preview) && !same_program_runs() {
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    1
}
#[cfg(not(windows))]
fn quit() -> i32 {
    1
}
/// The copy that runs hears [`LEAVE_MSG`].
pub fn leave(cx: &mut App) {
    let busy = cx.try_global::<crate::status_center::OpsGlobal>().is_some_and(|g| g.0.read(cx).running() > 0);
    if busy {
        log::info!("asked to end, but files are being copied");
    } else {
        cx.defer(crate::background::quit_all);
    }
}

/// Reads again when Skew's settings or the wallpaper's colour change.
#[cfg(windows)]
pub fn follow(cx: &mut App) {
    use futures::StreamExt as _;
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
    // (a folder that is not there cannot be watched: without Skew there is nothing to follow)
    let watch = |dir: &Path| {
        let tx = tx.clone();
        rf_win::watch::watch_dir(dir, std::time::Duration::from_millis(100), move || {
            let _ = tx.unbounded_send(());
        })
        .ok()
    };
    let data = data_dir();
    let mut profile = settings_file(&data);
    let watches = (watch(&data), profile.parent().and_then(watch));
    let tx_kept = tx.clone();
    cx.spawn(async move |cx| {
        let mut watches = watches;
        while rx.next().await.is_some() {
            while rx.try_recv().is_ok() {}
            let now = settings_file(&data);
            if now != profile {
                profile = now;
                let tx = tx_kept.clone();
                watches.1 = profile.parent().and_then(|d| {
                    rf_win::watch::watch_dir(d, std::time::Duration::from_millis(100), move || {
                        let _ = tx.unbounded_send(());
                    })
                    .ok()
                });
            }
            if read() {
                let _ = cx.update(|cx| {
                    cx.global::<Settings>().clone().apply_side_effects();
                    crate::settings::apply_window_theme(cx);
                    cx.refresh_windows();
                });
            }
        }
        drop(watches);
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skews_settings_are_read_as_skew_reads_them() {
        let data = std::env::temp_dir().join(format!("skewfiles-look-{}", std::process::id()));
        let put = |name: &str, text: &str| {
            let f = data.join(name);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        assert_eq!(look(&data), Look { accent: Some(PLAIN), ..Look::default() }, "no Skew");
        put("accent", "#7aa2f7\n");
        put("profiles/main/config.toml", "[general]\nlanguage = \"de\"\n[look]\ntheme = \"dark\"\naccent = \"\"\n");
        assert_eq!(look(&data), Look { accent: Some(0x7AA2F7), theme: 2, language: "de".into(), ..Look::default() }, "the wallpaper's colour");
        put("profiles/work/config.toml", "[look]\naccent = \"windows\"\n");
        put("profile.txt", "work");
        assert_eq!(look(&data), Look::default(), "another profile, Windows' colour");
        put("profile.txt", "../main");
        assert_eq!(look(&data).language, "de", "nothing leads out of the profiles");
        put("profiles/main/config.toml", "[look]\naccent = \"#112233\"\n");
        assert_eq!((look(&data).accent, look(&data).design), (Some(0x112233), Design::Graphite));
        put("profiles/main/config.toml", "[look]\ndesign = \"cove\"\n");
        assert_eq!(look(&data).design, Design::Cove);
        std::fs::remove_dir_all(&data).unwrap();
    }
}
