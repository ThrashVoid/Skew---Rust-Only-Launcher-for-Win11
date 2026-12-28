//! What Skew leaves out of the explorer, as empty stand-ins, so that the code around them stays as it is: the dock, the stand-in for
//! Windows' own shell, the screen snip, the pointer's motion blur and the updater. Skew has its own of these, or does without.
#![allow(dead_code, unused_variables, unused_imports)]

pub mod dock {
    pub use rf_win::dock::{layout, magnify, monitors, panel, preview, spring, startrecent, startuser, status_order};

    pub mod cc_model {
        pub const PARTS: &[&str] = &[];
    }
    pub mod parts {
        use crate::settings::Settings;
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum Part { Desktop, Taskbar, WinKey, Switcher, TrayHost }
        impl Part {
            pub const ALL: [Part; 5] = [Part::Desktop, Part::Taskbar, Part::WinKey, Part::Switcher, Part::TrayHost];
            pub fn field(self) -> &'static str {
                match self {
                    Part::Desktop => "shell_desktop_cover",
                    Part::Taskbar => "shell_hide_taskbar",
                    Part::WinKey => "shell_win_key",
                    Part::Switcher => "shell_own_switcher",
                    Part::TrayHost => "shell_tray_host",
                }
            }
            pub fn from_field(name: &str) -> Option<Part> {
                Self::ALL.into_iter().find(|p| p.field() == name)
            }
            pub fn own_value(self, _s: &Settings) -> bool { false }
            pub fn set_own_value(self, _s: &mut Settings, _on: bool) {}
            pub fn label(self) -> &'static str { "" }
        }
        pub fn hold_on_as_shell(_s: &mut Settings) {}
    }
    pub mod parts_status {
        pub fn poll(_cx: &mut gpui::App) {}
    }
    pub mod actions {
        use std::path::Path;
        pub(crate) fn show_in_folder_args(_path: &Path) -> Vec<String> { Vec::new() }
        pub(crate) fn run_skewfiles(_args: Vec<String>) {}
    }
    pub mod side_card {
        use gpui::*;
        pub(crate) fn card(_p: &crate::theme::Palette, _s: &crate::settings::Settings, _cx: &mut App) -> AnyElement {
            div().into_any_element()
        }
    }
    pub mod size_pref {
        pub use rf_settings::size_pref::*;
    }
    pub mod size_slider {
        use gpui::*;
        pub fn control(_p: &crate::theme::Palette, _s: &crate::settings::Settings, _cx: &mut App) -> AnyElement {
            div().into_any_element()
        }
    }
    pub mod weather_card {
        pub fn cards() -> Vec<String> { Vec::new() }
    }
    pub mod control {
        pub const APP: &str = "skewfiles-dock";
        #[derive(Debug, Clone, PartialEq, Eq, Default)]
        pub struct MenuSettings;
        impl MenuSettings {
            pub fn decode(_msg: &str) -> Option<Self> { None }
            pub fn of(_s: &crate::settings::Settings) -> Self { Self }
            pub fn apply(&self, _s: &mut crate::settings::Settings) {}
        }
        pub fn start_early(_s: &crate::settings::Settings) -> bool { false }
        pub fn start_if_wanted(_s: &crate::settings::Settings) {}
        pub fn stop_for_update() {}
        pub fn stop_now() -> bool { false }
        pub fn sync_process(_s: &crate::settings::Settings) {}
    }

    pub fn acquire() -> Option<(rf_win::single_instance::InstanceGuard, futures::channel::mpsc::UnboundedReceiver<String>)> {
        None
    }
    pub fn run(_rx: Option<futures::channel::mpsc::UnboundedReceiver<String>>, cx: &mut gpui::App) {
        cx.quit();
    }
    pub fn restart_requested() -> bool { false }
}

pub mod shell {
    pub mod desktop {
        pub mod args {
            use std::path::PathBuf;
            pub const ARG: &str = "--desktop-preview";
            pub const ENV_DIR: &str = "SKEWFILES_DESKTOP_DIR";
            #[derive(Debug, Clone, Default)]
            pub struct PreviewArgs {
                pub folder: Option<PathBuf>,
                pub writable: bool,
                pub monitor: Option<usize>,
                pub ignored: Vec<String>,
            }
            pub fn parse(_args: &[String], _dir: Option<&str>) -> PreviewArgs { PreviewArgs::default() }
        }
        pub mod open {
            pub fn mark(_msg: &str) {}
        }
        pub use crate::desktop_typeahead as typeahead;
        pub fn open_preview(_args: args::PreviewArgs, cx: &mut gpui::App) { cx.quit(); }
        pub fn window_open(_cx: &gpui::App) -> bool { false }
    }
    pub mod switcher {
        pub const ARG: &str = "--switcher-preview";
        pub fn open_preview(_cx: &mut gpui::App) -> bool { false }
    }
    pub mod probe {
        pub const ARG: &str = "--shell-probe";
        pub fn run() -> i32 { 0 }
    }
    pub mod keylayer {
        pub fn watch_main(_cx: &mut gpui::App) {}
    }
    pub mod exits {
        #[derive(Debug, Clone, Copy)]
        pub enum Exit { AnotherHost, Normal }
        pub fn log_exit(_why: Exit, _detail: &str) {}
        pub fn on_panic(_info: &std::panic::PanicHookInfo<'_>) {}
        pub fn after_run() {}
    }
    pub mod cover {
        pub fn window_ids(_cx: &gpui::App) -> Vec<gpui::WindowId> { Vec::new() }
        pub fn recover_explorer_icons() {}
    }
    pub mod timing {
        pub fn mark(_label: &str) {}
    }
    pub mod lost_guard {
        pub fn restart_if_lost() {}
        // (no shell guard on Linux: no start looks for one)
        pub fn looks_at_start(_first_arg: Option<&str>) -> bool { false }
    }
    pub fn is_host_arg(_arg: Option<&str>) -> bool { false }
    pub fn note_host_start(_args: &[String]) {}
}

pub mod snip {
    use gpui::*;
    pub fn active(_cx: &App) -> bool { false }
    pub fn going_on(_cx: &App) -> bool { false }
    pub fn start(_cx: &mut App) {}
    pub fn is_arg(_arg: Option<&str>) -> bool { false }
    pub fn hand_over() -> bool { false }
    pub fn run_standalone(cx: &mut App) { cx.quit(); }
    pub fn settings_cards(_p: &crate::theme::Palette, _s: &crate::settings::Settings) -> Vec<AnyElement> { Vec::new() }
}

pub mod desktop_page {
    use gpui::*;
    #[allow(dead_code)]
    pub(crate) enum Control {
        Switch(()),
    }
    #[allow(dead_code)]
    pub(crate) struct Entry {
        pub field: &'static str,
        pub title: &'static str,
        pub desc: &'static str,
        pub control: Control,
    }
    pub(crate) fn entries() -> Vec<Entry> { Vec::new() }
    pub(crate) fn switch_of(_s: &crate::settings::Settings, _field: &str) -> Option<(bool, fn(&mut crate::settings::Settings, bool))> { None }
    pub fn page(_p: &crate::theme::Palette, _s: &crate::settings::Settings) -> Vec<AnyElement> { Vec::new() }
}

pub mod dock_page {
    use gpui::*;
    use crate::settings::Settings;
    #[allow(dead_code)]
    pub(crate) enum Section {
        Dock,
    }
    impl Section {
        pub(crate) fn sub(&self) -> crate::settings_nav::Sub { crate::settings_nav::Sub::DockGeneral }
    }
    #[allow(dead_code)]
    pub(crate) enum Control {
        Switch(()),
        Magnify(()),
    }
    #[allow(dead_code)]
    pub(crate) struct Entry {
        pub field: &'static str,
        pub section: Section,
        pub title: &'static str,
        pub desc: Option<&'static str>,
        pub control: Control,
    }
    pub(crate) fn entries() -> Vec<Entry> { Vec::new() }
    pub(crate) fn changed_rows(_s: &Settings) -> Vec<(&'static str, Option<String>, Option<String>, Vec<&'static str>)> { Vec::new() }
    pub(crate) fn reset_field(_s: &Settings, _field: &str) -> Option<Settings> { None }
    pub(crate) fn words_of(_field: &str, _s: &Settings) -> Option<Option<String>> { None }
    pub(crate) fn merged_row_of(_field: &str) -> Option<(&'static str, Vec<&'static str>)> { None }
    pub(crate) fn mirror(_p: &crate::theme::Palette, _s: &Settings, _field: &str) -> Option<(AnyElement, Option<String>)> { None }
    pub(crate) fn switch_of(_s: &Settings, _field: &str) -> Option<(bool, bool, fn(&mut Settings, bool))> { None }
    pub fn while_turkish(_body: impl Fn()) {}
    pub fn switch_on_for_shell(_cx: &mut App) {}
    pub(crate) fn as_the_dock_is(s: &Settings) -> std::borrow::Cow<'_, Settings> { std::borrow::Cow::Borrowed(s) }
    pub(crate) fn draws_glass(_s: &crate::settings::Settings) -> bool { false }
    pub(crate) fn opacity_slider(_p: &crate::theme::Palette, _s: &crate::settings::Settings, _cx: &mut App) -> AnyElement {
        div().into_any_element()
    }
    pub fn page(
        _p: &crate::theme::Palette,
        _s: &crate::settings::Settings,
        _size_slider: Option<AnyElement>,
        _side_card: Option<AnyElement>,
        _opacity_slider: Option<AnyElement>,
    ) -> Vec<AnyElement> {
        Vec::new()
    }
}

pub mod taskbar_preview {
    pub fn open(cx: &mut gpui::App) { cx.quit(); }
}

pub mod update_splash {
    pub const ARG: &str = "--update-splash";
    pub fn run() {}
}

pub mod installer {
    use gpui::*;
    pub const APP_ID: &str = "com.skewfiles.linux";
    pub const REPO: &str = "https://github.com/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11";
    pub const DONATE: &str = "https://www.buymeacoffee.com/ozerguzel";
    pub const IMPORTANT_MARK: &str = "<!-- skewfiles: important -->";
    pub fn window_app_id() -> &'static str { APP_ID }

    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub enum State {
        #[default]
        NotInstalled,
        Store,
        StoreUpdate,
        Idle,
        Checking,
        UpToDate,
        Available(String),
        Downloading(String, u8),
        Preparing(String),
        Ready(String),
        Failed(String),
    }

    pub fn startup() {}
    pub fn version() -> String { env!("CARGO_PKG_VERSION").to_string() }
    pub fn version_full() -> String { format!("{}-linux", env!("CARGO_PKG_VERSION")) }
    pub fn state() -> State { State::NotInstalled }
    pub fn set_update_channel(_channel: crate::settings::UpdateChannel) {}
    pub fn is_beta(_version: &str) -> bool { false }
    pub fn is_important(_version: &str) -> bool { false }
    pub fn ready_since() -> Option<std::time::Instant> { None }
    pub fn busy() -> bool { false }
    pub async fn redraw_while_busy(_cx: &mut AsyncApp) {}
    pub fn spawn_checks(_cx: &mut App, _on_change: impl Fn(&mut App) + 'static) {}
    pub fn check(_download: bool) {}
    pub fn download_available() {}
    pub fn restart_to_update() {}
    pub fn restart_to_update_saving(_cx: &mut App) {}
    pub fn count_start(_cx: &mut App) {}
    pub fn count_window_from_none(_cx: &mut App) {}
    pub fn ask_first_start(_cx: &mut App) {}
    pub fn donate_due(_s: &crate::settings::Settings) -> bool { false }
    pub fn star_due(_s: &crate::settings::Settings) -> bool { false }
    pub fn donate_answered(_s: &mut crate::settings::Settings, _donated: bool) {}
}

pub mod cursor_blur {
    use std::sync::atomic::AtomicBool;
    pub use rf_win::cursor_blur::ARG;
    pub static MAIN_OWNER: AtomicBool = AtomicBool::new(false);
    pub fn is_arg(_first: Option<&str>) -> bool { false }
    pub fn run() -> i32 { 0 }
    pub fn params(_s: &crate::settings::Settings) -> rf_win::cursor_blur::Params {
        rf_win::cursor_blur::Params::default()
    }
    pub fn sync(_s: &crate::settings::Settings) {}
}
