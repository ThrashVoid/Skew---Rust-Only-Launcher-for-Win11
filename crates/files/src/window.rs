//! Starting the file manager, and drawing it without a window.
use crate::app::{Files, Place, Sheet, Taken};
use crate::list::Entry;
use crate::ops::{Answer, How, Plan, Problem};
use crate::undo::What;
use crate::{names, takeover};
use skew_platform::image::Pixels;
use skew_platform::{disk, util};
use skew_window::Options;
use std::path::{Path, PathBuf};

/// `--files [path]`: a folder, or a file to show in its folder.
pub fn run(args: &[String]) {
    let first = args.iter().find(|a| !a.starts_with("--")).map(|a| takeover::target(a));
    if beside(first.as_deref()) {
        return;
    }
    let home = || disk::own_folders()[0].clone().unwrap_or_else(|| PathBuf::from(r"C:\"));
    let at = match first {
        None => home(),
        Some(p) => std::path::absolute(&p).ok().filter(|p| disk::is_place(p) && !p.to_string_lossy().contains("::{")).unwrap_or(p),
    };
    // The Control Panel and the like are folders to Windows, but there are no files in them.
    if !disk::is_place(&at) {
        return explorer(&at);
    }
    let (folder, pick) = if at.is_file() { (at.parent().unwrap_or(&at).to_path_buf(), Some(names::shown(&at))) } else { (at.clone(), None) };
    let made = skew_window::run(Options { name: "Skew.Files", size: (980.0, 640.0), least: (420.0, 320.0) }, move |l| Files::new(Some(l), folder, pick));
    if made.is_err() {
        // Whoever opened a folder should see it, whatever is wrong with us.
        explorer(&at);
    }
}
/// The big file explorer (`explorer/` in the repository) lies beside us as a file of its own. Folders are opened through us and
/// not by it alone: so they still open when that file is missing or cannot start.
fn beside(at: Option<&Path>) -> bool {
    let Some(exe) = std::env::current_exe().ok().map(|e| e.with_file_name("skewfiles.exe")).filter(|e| e.is_file()) else {
        return false;
    };
    skew_platform::wins::let_forward();
    // The folder it starts in would stay locked for as long as it runs.
    let home = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    std::process::Command::new(exe).args(at).current_dir(home).spawn().is_ok()
}
fn explorer(p: &Path) {
    // Once and no further, should Explorer ever hand it back to us.
    if std::env::var_os("SKEW_HANDED_ON").is_none() {
        let _ = std::process::Command::new("explorer.exe").arg(p).env("SKEW_HANDED_ON", "1").spawn();
    }
}
/// The file manager with made-up files: `list`, `grid`, `taken`, `gone`, `wrong` or `empty`.
pub fn picture(what: &str, dark: bool) -> Result<Pixels, String> {
    let home = PathBuf::from(r"C:\Users\Ada");
    let mut f = Files::new(None, home.join(r"Documents\Trip to Norway"), None);
    let place = |name: &str, path: &str, glyph, room| Place { name: name.into(), path: PathBuf::from(path), glyph, room };
    f.places = vec![
        place("Home", r"C:\Users\Ada", '\u{E80F}', None),
        place("Desktop", r"C:\Users\Ada\Desktop", '\u{E8FC}', None),
        place("Documents", r"C:\Users\Ada\Documents", '\u{E8A5}', None),
        place("Downloads", r"C:\Users\Ada\Downloads", '\u{E896}', None),
        place("Pictures", r"C:\Users\Ada\Pictures", '\u{E8B9}', None),
        place("Music", r"C:\Users\Ada\Music", '\u{E8D6}', None),
        place("Videos", r"C:\Users\Ada\Videos", '\u{E714}', None),
        place("Windows (C:)", r"C:\", '\u{EDA2}', Some((150 << 30, 512 << 30))),
        place("Archive (D:)", r"D:\", '\u{EDA2}', Some((60 << 30, 1000 << 30))),
    ];
    let now = util::now();
    let e = |name: &str, folder, size, ago: i64| Entry { name: name.into(), folder, size, modified: now - ago * 3600, ..Default::default() };
    if what != "empty" {
        f.list.set(vec![
            e("Maps", true, 0, 30),
            e("Photos", true, 0, 2),
            e("Tickets", true, 0, 200),
            e("Bergen 1.jpg", false, 4_812_000, 26),
            e("Bergen 2.jpg", false, 5_120_000, 26),
            e("Bergen 10.jpg", false, 3_990_000, 25),
            e("Budget.xlsx", false, 48_200, 5),
            e("Fjord crossing.mp4", false, 1_840_000_000, 50),
            e("Ideas.txt", false, 2_300, 1),
            e("Itinerary.pdf", false, 912_000, 75),
            e("Packing list.docx", false, 31_000, 3),
        ]);
        f.list.pick(4);
        f.list.reach(6, false);
    }
    f.ready = true;
    f.grid = what == "grid";
    let taken = |name: &str, replace, answer| Taken { name: name.into(), mine: (4_812_000, now - 7200), theirs: (3_100_000, now - 900_000), replace, answer };
    f.sheet = match what {
        "taken" => Some(Sheet::Taken {
            plan: Plan { how: How::Copy, into: home.join("Pictures"), todo: vec![], problems: vec![], files: 0, bytes: 0, needs: 0 },
            what: What::Copy,
            cut: false,
            rows: vec![taken("Bergen 1.jpg", true, Answer::KeepBoth), taken("Bergen 2.jpg", true, Answer::Replace), taken("Maps", false, Answer::Skip)],
        }),
        "gone" => Some(Sheet::ForGood { items: vec![PathBuf::from(r"E:\Old backup"), PathBuf::from(r"E:\setup.exe")], no_bin: true }),
        "wrong" => Some(Sheet::Problems(vec![(home.join("Budget.xlsx"), Problem::InUse), (home.join("Maps"), Problem::NotAllowed)])),
        _ => None,
    };
    skew_window::snapshot(&f, (980.0, 640.0), 2.0, dark, 0.0).map_err(|e| e.message())
}
