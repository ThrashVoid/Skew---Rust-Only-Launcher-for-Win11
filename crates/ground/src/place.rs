//! What lies on the desktop, and where.
use skew_core::i18n::tr;
use skew_platform::disk;
use skew_platform::util::reg_u32;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::time::SystemTime;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bin,
    Folder,
    File,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
    pub changed: Option<SystemTime>,
}

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer";
/// Hidden and system files.
const UNSEEN: u32 = 0x2 | 0x4;

/// The user's own desktop, and the one for everybody.
pub fn folders() -> Vec<PathBuf> {
    [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].into_iter().filter_map(disk::known).collect()
}
/// As Explorer is set to show them: none at all, or without the bin.
pub fn items() -> Vec<Item> {
    if reg_u32(HKEY_CURRENT_USER, &format!(r"{EXPLORER}\Advanced"), "HideIcons") == Some(1) {
        return vec![];
    }
    let endings = reg_u32(HKEY_CURRENT_USER, &format!(r"{EXPLORER}\Advanced"), "HideFileExt") == Some(0);
    let mut v: Vec<Item> = folders()
        .iter()
        .filter_map(|f| std::fs::read_dir(f).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let kind = if m.is_dir() { Kind::Folder } else { Kind::File };
            (m.file_attributes() & UNSEEN == 0).then(|| Item { name: shown(&e.file_name().to_string_lossy(), kind, endings), path: e.path(), kind, changed: m.modified().ok() })
        })
        .collect();
    v.sort_by_cached_key(|i| (i.kind != Kind::Folder, i.name.to_lowercase()));
    let bin = r"HideDesktopIcons\NewStartPanel";
    if reg_u32(HKEY_CURRENT_USER, &format!(r"{EXPLORER}\{bin}"), "{645FF040-5081-101B-9F08-00AA002F954E}") != Some(1) {
        v.insert(0, Item { path: "shell:RecycleBinFolder".into(), name: tr("Recycle Bin").into(), kind: Kind::Bin, changed: None });
    }
    v
}
/// Shortcuts never show what they are, other files only if Windows is set to.
fn shown(name: &str, kind: Kind, endings: bool) -> String {
    let shortcut = [".lnk", ".url"].iter().any(|e| name.to_lowercase().ends_with(e));
    match name.rsplit_once('.') {
        Some((stem, _)) if kind == Kind::File && !stem.is_empty() && (shortcut || !endings) => stem.to_string(),
        _ => name.to_string(),
    }
}
/// Where the icons go: down the first column, then the next. What finds no room lands on the last column.
pub fn grid(area: (i32, i32, i32, i32), (w, h): (i32, i32), edge: i32) -> impl Fn(usize) -> (i32, i32) {
    let rows = ((area.3 - area.1 - 2 * edge) / h).max(1) as usize;
    let columns = ((area.2 - area.0 - 2 * edge) / w).max(1) as usize;
    move |i| (area.0 + edge + (i / rows).min(columns - 1) as i32 * w, area.1 + edge + (i % rows) as i32 * h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fill_columns_and_stay_on_the_screen() {
        let at = grid((-1920, 100, 0, 1100), (100, 110), 10);
        assert_eq!(at(0), (-1910, 110));
        assert_eq!(at(7), (-1910, 880));
        assert_eq!(at(8), (-1810, 110));
        assert_eq!(at(5000).0, -1910 + 18 * 100);
        // A screen smaller than one icon.
        assert_eq!(grid((0, 0, 50, 50), (100, 110), 10)(3), (10, 10));
    }
    #[test]
    fn endings_are_shown_as_windows_does() {
        assert_eq!(shown("Skew.LNK", Kind::File, true), "Skew");
        assert_eq!(shown("notes.txt", Kind::File, true), "notes.txt");
        assert_eq!(shown("notes.txt", Kind::File, false), "notes");
        assert_eq!(shown(".profile", Kind::File, false), ".profile");
        assert_eq!(shown("a.lnk", Kind::Folder, false), "a.lnk");
    }
}
