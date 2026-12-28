//! skewfiles ↔ SkewLook iletileri (tek örnek borusu üzerinden, satır başına bir ileti).

use std::path::PathBuf;

use super::ShowOpts;

/// SkewLook'un tek örnek adı (boru ve kilit).
pub const APP: &str = "skewlook";

/// The single-instance name. `SKEWFILES_LOOK_INSTANCE=<x>` gives a test copy its own
/// ("skewlook-<x>"), so it never talks to the user's running SkewLook.
pub fn app_name() -> String {
    match std::env::var("SKEWFILES_LOOK_INSTANCE") {
        Ok(x) if !x.is_empty() => format!("{APP}-{x}"),
        _ => APP.to_string(),
    }
}
/// `--parent <pid>`: the skewfiles process that started SkewLook.
pub const PARENT_ARG: &str = "--parent";
const PREFIX: &str = "\u{1}dl:";
const TO_APP_PREFIX: &str = "\u{1}skewlook:";
/// Between the two paths of [`Msg::Compare`].
const PAIR: char = '\u{1F}';

/// SkewLook'a giden ileti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// Göster (komut satırı `--look`).
    Show(PathBuf, ShowOpts),
    /// Açıksa kapat, değilse göster (skewfiles'ta Boşluk).
    Toggle(PathBuf),
    /// Seçim değişti: açıksa bu dosyaya geç, değilse bir şey yapma.
    Follow(PathBuf),
    /// Two files side by side (Space on two selected files): left, right.
    Compare(PathBuf, PathBuf),
    Close,
    /// Ayar dosyası değişti.
    Reload,
    Quit,
    /// Yalnız çalışsın (arka planda başlatma).
    Wake,
    /// The icon in the notification area is to be looked at again (skewfiles' own came or went; see `app::sync_tray`).
    TrayAgain,
    /// The skewfiles that started SkewLook has ended (see `app::watch_parent`).
    ParentGone,
    /// The shown file was deleted with Delete in SkewLook (`ToApp::Delete`): show this one, the next file of the list, with the
    /// keyboard (the list's window may have taken it for its question); `None`, no file is left, closes the preview.
    AfterDelete(Option<PathBuf>),
}

impl Msg {
    /// Messages that may open or raise a preview window in the SkewLook process and need Windows
    /// foreground permission when "Focus the window when it opens" is on (issue 4445).
    pub fn grants_foreground(&self) -> bool {
        matches!(self, Msg::Show(..) | Msg::Toggle(..) | Msg::Compare(..))
    }

    pub fn encode(&self) -> String {
        let opts = |o: &ShowOpts| [(o.topmost, "top"), (o.pin, "pin")].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect::<Vec<_>>().join(",");
        match self {
            Msg::Show(p, o) => format!("{PREFIX}show|{}|{}", opts(o), p.display()),
            Msg::Toggle(p) => format!("{PREFIX}toggle|{}", p.display()),
            Msg::Follow(p) => format!("{PREFIX}follow|{}", p.display()),
            // (U+001F, which no Windows path holds, parts the two)
            Msg::Compare(a, b) => format!("{PREFIX}compare|{}{PAIR}{}", a.display(), b.display()),
            Msg::Close => format!("{PREFIX}close"),
            Msg::Reload => format!("{PREFIX}reload"),
            Msg::Quit => format!("{PREFIX}quit"),
            Msg::Wake => String::new(),
            Msg::TrayAgain => format!("{PREFIX}tray"),
            Msg::ParentGone => format!("{PREFIX}parent-gone"),
            Msg::AfterDelete(p) => format!("{PREFIX}after-delete|{}", p.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
        }
    }

    pub fn decode(s: &str) -> Option<Msg> {
        if s.trim().is_empty() {
            return Some(Msg::Wake);
        }
        let rest = s.strip_prefix(PREFIX)?;
        let (verb, arg) = rest.split_once('|').unwrap_or((rest, ""));
        Some(match verb {
            "show" => {
                let (opts, path) = arg.split_once('|')?;
                let mut o = ShowOpts::default();
                for w in opts.split(',') {
                    match w {
                        "top" => o.topmost = true,
                        "pin" => o.pin = true,
                        _ => {}
                    }
                }
                Msg::Show(PathBuf::from(path), o)
            }
            "toggle" => Msg::Toggle(PathBuf::from(arg)),
            "follow" => Msg::Follow(PathBuf::from(arg)),
            "compare" => {
                let (a, b) = arg.split_once(PAIR)?;
                Msg::Compare(PathBuf::from(a), PathBuf::from(b))
            }
            "close" => Msg::Close,
            "reload" => Msg::Reload,
            "quit" => Msg::Quit,
            "tray" => Msg::TrayAgain,
            "parent-gone" => Msg::ParentGone,
            "after-delete" => Msg::AfterDelete((!arg.is_empty()).then(|| PathBuf::from(arg))),
            _ => return None,
        })
    }
}

/// SkewLook'tan skewfiles'a giden ileti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToApp {
    /// Önizleme penceresi kapandı (skewfiles "açık" bilgisini bırakır).
    LookClosed,
    /// Ayarlar → SkewLook sayfasını aç.
    OpenSettings,
    /// An arrow key in SkewLook: the list's selection moves to the next (true) or the previous item, and SkewLook shows that.
    Step(bool),
    /// Delete in SkewLook (Shift+Delete: `true`, for good): the shown file is deleted from the list it was opened from, the way
    /// Delete deletes it there (the same question, the Recycle Bin), and SkewLook goes on to the next file (`Msg::AfterDelete`).
    Delete(PathBuf, bool),
}

impl ToApp {
    pub fn encode(&self) -> String {
        match self {
            ToApp::LookClosed => format!("{TO_APP_PREFIX}closed"),
            ToApp::OpenSettings => format!("{TO_APP_PREFIX}settings"),
            ToApp::Step(true) => format!("{TO_APP_PREFIX}next"),
            ToApp::Step(false) => format!("{TO_APP_PREFIX}prev"),
            ToApp::Delete(p, false) => format!("{TO_APP_PREFIX}delete|{}", p.display()),
            ToApp::Delete(p, true) => format!("{TO_APP_PREFIX}delete-permanently|{}", p.display()),
        }
    }

    pub fn decode(s: &str) -> Option<ToApp> {
        let rest = s.strip_prefix(TO_APP_PREFIX)?;
        if let Some((verb, path)) = rest.split_once('|') {
            // (a message without a path deletes nothing)
            return match verb {
                _ if path.is_empty() => None,
                "delete" => Some(ToApp::Delete(PathBuf::from(path), false)),
                "delete-permanently" => Some(ToApp::Delete(PathBuf::from(path), true)),
                _ => None,
            };
        }
        match rest {
            "closed" => Some(ToApp::LookClosed),
            "settings" => Some(ToApp::OpenSettings),
            "next" => Some(ToApp::Step(true)),
            "prev" => Some(ToApp::Step(false)),
            _ => None,
        }
    }
}

/// The program SkewLook runs in: skewfiles itself, with `--skewlook` first (`app::DISPATCH_ARG`). Started directly, not through
/// rf-launcher's skewlook.exe stub, so a preview waits for no extra process. (On Linux the program is plain "skewfiles", issue 2.)
pub fn exe() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let p = me.with_file_name(format!("skewfiles{}", std::env::consts::EXE_SUFFIX));
    Some(if p.exists() { p } else { me })
}

/// What the "Start with Windows" entry of SkewLook starts: rf-launcher's skewlook.exe stub next to the program when it is
/// there (Task Manager's startup list then says "Skew Look", not a second "skewfiles", and older entries already point at it),
/// else the program itself with `--skewlook` (Linux, a build without the stub).
pub fn start_with_windows_command() -> Option<(PathBuf, Vec<&'static str>)> {
    let me = std::env::current_exe().ok()?;
    let stub = me.with_file_name(format!("skewlook{}", std::env::consts::EXE_SUFFIX));
    if cfg!(windows) && stub.exists() {
        return Some((stub, vec!["--background"]));
    }
    Some((exe()?, vec![super::app::DISPATCH_ARG, "--background"]))
}

/// İletiyi SkewLook'a gönderir; çalışmıyorsa (ve `start` ise) onu bu iletiyle başlatır.
/// Hiç beklemez: arka planda yapılır.
pub fn send(msg: Msg, start: bool) {
    if msg.grants_foreground() {
        // Grant foreground permission synchronously while skewfiles still holds the foreground
        // lock so SkewLook can activate its window after a previous auto-close (issue 4445).
        rf_win::look::win::allow_any_foreground();
    }
    std::thread::spawn(move || {
        let text = msg.encode();
        if rf_win::single_instance::send_to(&app_name(), &text) {
            return;
        }
        if !start {
            return;
        }
        let Some(exe) = exe() else {
            log::warn!("Skew Look: the program could not be found");
            return;
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.arg(super::app::DISPATCH_ARG);
        if text.is_empty() {
            cmd.arg("--background");
        } else {
            cmd.args(["--msg", &text]);
        }
        // (SkewLook leaves with this process when nothing else needs it, a crash included: see `app::watch_parent`)
        cmd.args([PARENT_ARG, &std::process::id().to_string()]);
        match cmd.spawn() {
            // On Linux a child that ends stays a zombie until its parent waits for it, so a SkewLook that left (Quit from
            // Settings, a crash) stayed in the process list for as long as skewfiles ran. This thread exists only for the start,
            // so it is the one that waits. (Windows keeps no such entry: dropping the handle is enough there.)
            #[cfg(unix)]
            Ok(mut child) => {
                let _ = child.wait();
            }
            #[cfg(not(unix))]
            Ok(_) => {}
            Err(e) => log::warn!("skewlook başlatılamadı: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Msg, ToApp};
    use crate::look::ShowOpts;

    #[test]
    fn messages_round_trip() {
        let p = PathBuf::from(r"C:\a b\ş|x.mp4");
        for m in [
            Msg::Show(p.clone(), ShowOpts { topmost: true, pin: false }),
            Msg::Toggle(p.clone()),
            Msg::Follow(p.clone()),
            Msg::Compare(p.clone(), PathBuf::from(r"D:\yedek\ş|x.mp4")),
            Msg::Close,
            Msg::Reload,
            Msg::Quit,
            Msg::Wake,
            Msg::TrayAgain,
            Msg::ParentGone,
            Msg::AfterDelete(Some(p.clone())),
            Msg::AfterDelete(None),
        ] {
            assert_eq!(Msg::decode(&m.encode()), Some(m.clone()), "{m:?}");
        }
        assert_eq!(Msg::decode(r"C:\klasör"), None);
        // a pair without its second path is no message
        assert_eq!(Msg::decode("\u{1}dl:compare|C:\\a.txt"), None);
        assert_eq!(Msg::decode(""), Some(Msg::Wake));
    }

    #[test]
    fn messages_to_skewfiles() {
        let p = PathBuf::from(r"C:\a b\ş|x.jpg");
        for m in [ToApp::LookClosed, ToApp::OpenSettings, ToApp::Step(true), ToApp::Step(false), ToApp::Delete(p.clone(), false), ToApp::Delete(p, true)] {
            assert_eq!(ToApp::decode(&m.encode()), Some(m.clone()));
        }
        assert_eq!(ToApp::decode(r"C:\Windows"), None);
        assert_eq!(ToApp::decode("\u{1}skewlook:delete|"), None, "no path, nothing to delete");
    }

    #[test]
    fn only_open_messages_grant_foreground() {
        let p = PathBuf::from(r"C:\a.jpg");
        assert!(Msg::Show(p.clone(), ShowOpts::default()).grants_foreground());
        assert!(Msg::Toggle(p.clone()).grants_foreground());
        assert!(Msg::Compare(p.clone(), p.clone()).grants_foreground());
        for m in [Msg::Follow(p), Msg::Close, Msg::Reload, Msg::Quit, Msg::Wake, Msg::TrayAgain, Msg::ParentGone] {
            assert!(!m.grants_foreground(), "{m:?} must not grant foreground");
        }
    }
}
