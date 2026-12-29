//! `--files [path]`: a folder, or an archive to look into.
use crate::takeover;
use skew_platform::disk;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(args: &[String]) {
    let at = args.iter().find(|a| !a.starts_with("--")).map(|a| takeover::target(a));
    // The Control Panel and the like are folders to Windows, but there are no files in them.
    let ours = at.as_deref().is_none_or(|p| named(p) || std::path::absolute(p).is_ok_and(|p| disk::is_place(&p) && !p.to_string_lossy().contains("::{")));
    if !(ours && skewfiles(at.as_deref())) {
        explorer(at.as_deref());
    }
}
/// This PC and the Recycle Bin, as our own entries ask for them.
fn named(p: &Path) -> bool {
    p.to_str().is_some_and(|p| ["shell:MyComputerFolder", "shell:RecycleBinFolder"].iter().any(|n| n.eq_ignore_ascii_case(p)))
}
fn skewfiles(at: Option<&Path>) -> bool {
    let Some(exe) = crate::ready::exe() else { return false };
    skew_platform::wins::let_forward();
    // The folder it starts in would stay locked for as long as it runs.
    let home = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    // Seen from there, a path that is not whole would mean something else.
    let at = at.map(|p| if named(p) { p.into() } else { std::path::absolute(p).unwrap_or_else(|_| p.into()) });
    Command::new(exe).args(at).current_dir(home).spawn().is_ok()
}
/// Whoever opened a folder should see it, whatever is wrong with us.
fn explorer(at: Option<&Path>) {
    // An archive. Explorer would do with it what we are there for, and ask us again.
    if let Some(file) = at.filter(|p| p.is_file()) {
        skew_platform::util::open(&file.to_string_lossy());
        return;
    }
    // Once and no further, should Explorer ever hand it back to us.
    if std::env::var_os("SKEW_HANDED_ON").is_none() {
        let at = at.map(PathBuf::from).or_else(|| disk::own_folders()[0].clone());
        let _ = Command::new("explorer.exe").args(at).env("SKEW_HANDED_ON", "1").spawn();
    }
}
