//! Which entries of the list of apps are no apps people look for: uninstallers, manuals, links, and the tools of
//! Windows that its own Start keeps in a folder. They stay in the list with a mark, so that they can still be found.

/// Folders of Windows, as the names of apps write them: System32, SysWOW64, Windows.
const WINDOWS: [&str; 3] = ["{1ac14e77-02e7-4e5d-b744-2eb1ae5198b7}\\", "{d65231b0-b2f1-4857-a4ce-a8e7c6ea7d27}\\", "{f38bf404-1d43-42f2-9305-67de0b28fc23}\\"];
/// What is in them and still an app.
const APPS: [&str; 7] = ["notepad.exe", "mspaint.exe", "calc.exe", "snippingtool.exe", "wordpad.exe", "powershell.exe", "cmd.exe"];
const DOCUMENTS: [&str; 13] = [".url", ".chm", ".hlp", ".txt", ".md", ".pdf", ".html", ".htm", ".rtf", ".doc", ".docx", ".xps", ".ini"];
/// How entries begin that take something away, in the languages of Skew.
const REMOVE: [&str; 22] = [
    "uninstall",
    "un-install",
    "unins",
    "deinstall",
    "remove ",
    "désinstall",
    "desinstal",
    "disinstall",
    "odinstal",
    "eltávolít",
    "eltávolítás",
    "удалить",
    "удаление",
    "деинсталл",
    "kaldır",
    "gỡ cài đặt",
    "gỡ bỏ",
    "アンインストール",
    "제거",
    "卸载",
    "解除安裝",
    "解除安装",
];
/// A whole name, or its end after the name of the program: "Tool Help", "Tool - Read Me".
const PAPERS: [&str; 26] = [
    "help",
    "readme",
    "read me",
    "release notes",
    "changelog",
    "change log",
    "what's new",
    "license",
    "licence",
    "license agreement",
    "eula",
    "documentation",
    "docs",
    "manual",
    "manuals",
    "user guide",
    "user's guide",
    "getting started",
    "faq",
    "faqs",
    "website",
    "web site",
    "home page",
    "homepage",
    "on the web",
    "support",
];

fn file(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// `id`: the name Windows knows it by. `target`: the program or file behind the shortcut, if there is one.
pub fn clutter(name: &str, id: &str, target: &str) -> bool {
    let (name, id, target) = (name.trim().to_lowercase(), id.to_lowercase(), target.to_lowercase());
    // Apps from the Store are listed because they want to be.
    if id.contains('!') {
        return false;
    }
    if id.starts_with("http") || target.starts_with("http") || DOCUMENTS.iter().any(|e| target.ends_with(e) || id.ends_with(e)) {
        return true;
    }
    let program = file(&target);
    if REMOVE.iter().any(|w| name.starts_with(w)) || name.ends_with(" uninstall") || name.ends_with(" uninstaller") || program.starts_with("unins") {
        return true;
    }
    let paper = |w: &str| name == w || name.strip_suffix(w).is_some_and(|rest| rest.ends_with([' ', '-', '(', ':']));
    if PAPERS.iter().any(|w| paper(w)) {
        return true;
    }
    match WINDOWS.iter().find_map(|w| id.strip_prefix(w)) {
        Some(rest) => !APPS.contains(&file(rest)),
        None => id.ends_with(".msc") || target.ends_with(".msc"),
    }
}

/// Without a name nobody can tell what it is; some parts of Windows only give the place where one would be.
pub fn nameless(name: &str) -> bool {
    let n = name.trim();
    n.is_empty() || n.starts_with("ms-resource:") || n.starts_with("@{")
}

/// By this apps are sorted: without signs in front, and without regard to capitals and accents.
pub fn key(name: &str) -> String {
    let folded: String = name.chars().flat_map(|c| crate::search::fold(c).to_lowercase()).collect();
    let plain = folded.trim_start_matches(|c: char| !c.is_alphanumeric());
    if plain.is_empty() {
        folded
    } else {
        plain.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apps_stay() {
        for (name, id, target) in [
            ("Brave", "Brave", r"C:\Program Files\Brave\brave.exe"),
            ("Notepad", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe", r"C:\Windows\System32\notepad.exe"),
            ("Windows PowerShell", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe", ""),
            ("Get Help", "Microsoft.GetHelp_8wekyb3d8bbwe!App", ""),
            ("File Explorer", "Microsoft.Windows.Explorer", ""),
            ("Helper", "Helper", r"C:\H\helper.exe"),
            ("Whelp", "Whelp", r"C:\H\whelp.exe"),
            ("Steam", "Steam", r"C:\Steam\steam.exe"),
            ("Remover", "Remover", r"C:\R\r.exe"),
        ] {
            assert!(!clutter(name, id, target), "{name}");
        }
    }
    #[test]
    fn what_only_gets_in_the_way() {
        for (name, id, target) in [
            ("Uninstall Git", "x", r"C:\Git\unins000.exe"),
            ("Tool Uninstall", "x", r"C:\T\setup.exe"),
            ("Désinstaller VLC", "x", r"C:\VLC\u.exe"),
            ("Something", "x", r"C:\T\unins001.exe"),
            ("7-Zip Help", "x", r"C:\7\7-zip.chm"),
            ("Python 3.13 Manuals", "x", r"C:\P\python.exe"),
            ("VLC - Release Notes", "x", r"C:\V\notes.exe"),
            ("Git FAQs", "https://gitforwindows.org/faq.html", ""),
            ("Computer Management", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\compmgmt.msc", ""),
            ("iSCSI Initiator", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\iscsicpl.exe", ""),
            ("Registry Editor", r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\regedit.exe", ""),
        ] {
            assert!(clutter(name, id, target), "{name}");
        }
    }
    #[test]
    fn names_that_are_none() {
        assert!(nameless(" ") && nameless("ms-resource:AppName") && nameless("@{Some.Package?ms-resource://x}") && !nameless("X"));
    }
    #[test]
    fn signs_do_not_decide_the_order() {
        let mut v = ["µTorrent", "(Old) Zebra", "Éclair", "apple", "Dog", "7-Zip"];
        v.sort_by_key(|n| key(n));
        assert_eq!(v, ["7-Zip", "apple", "Dog", "Éclair", "(Old) Zebra", "µTorrent"]);
    }
}
