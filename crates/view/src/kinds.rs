//! Skew under *Open with* and in *Default apps* of Windows, for this user only.
//!
//! It is only offered there. Which program opens a file is for the person to say, and Windows sees to that itself.
use skew_core::media::{FILMS, PICTURES};
use std::path::Path;

const PICTURE: &str = "Skew.Picture";
const FILM: &str = "Skew.Film";
const CLASSES: &str = r"Software\Classes";
const OURS: &str = r"Software\Skew\Viewer";
const APPS: &str = r"Software\RegisteredApplications";

/// One value in the user's part of the registry. The empty name is the default value of a key.
#[derive(Debug, PartialEq)]
pub struct Value {
    pub key: String,
    pub name: String,
    pub value: String,
}

/// Everything that is written, for the program at `exe`.
pub fn wanted(exe: &Path) -> Vec<Value> {
    let exe = exe.display();
    let mut v = vec![];
    let mut add = |key: String, name: &str, value: String| v.push(Value { key, name: name.into(), value });
    for (id, label) in [(PICTURE, "Picture"), (FILM, "Video")] {
        add(format!(r"{CLASSES}\{id}"), "", label.into());
        add(format!(r"{CLASSES}\{id}\Application"), "ApplicationName", "Skew".into());
        add(format!(r"{CLASSES}\{id}\DefaultIcon"), "", format!("\"{exe}\",0"));
        add(format!(r"{CLASSES}\{id}\shell\open\command"), "", format!("\"{exe}\" --view \"%1\""));
    }
    let all = format!(r"{OURS}\Capabilities");
    add(all.clone(), "ApplicationName", "Skew".into());
    add(all.clone(), "ApplicationDescription", "Pictures and videos".into());
    for (list, id) in [(&PICTURES[..], PICTURE), (&FILMS[..], FILM)] {
        for e in list {
            add(format!(r"{CLASSES}\.{e}\OpenWithProgids"), id, String::new());
            add(format!(r"{all}\FileAssociations"), &format!(".{e}"), id.into());
        }
    }
    // Only now, when everything it leads to is there.
    add(APPS.into(), "Skew", all);
    v
}

#[cfg(windows)]
mod real {
    use super::*;
    use skew_platform::{disk, util};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

    fn missing(v: &Value) -> bool {
        util::reg_text(USER, &v.key, &v.name).as_ref() != Some(&v.value)
    }
    /// Write what is not there yet, for the copy at `exe`. Costs next to nothing when all of it is.
    pub fn offer(exe: &Path) {
        let all: Vec<Value> = wanted(exe).into_iter().filter(missing).collect();
        for v in &all {
            if util::reg_set_text(USER, &v.key, &v.name, &v.value).is_err() {
                return;
            }
        }
        if !all.is_empty() {
            disk::kinds_changed();
        }
    }
    /// Take all of it away again, and nothing of anybody else.
    pub fn withdraw() {
        util::reg_delete(USER, APPS, "Skew");
        util::reg_delete_tree(USER, OURS);
        util::reg_delete_empty(USER, r"Software\Skew");
        for v in wanted(Path::new("")).iter().filter(|v| v.key.ends_with(r"\OpenWithProgids")) {
            util::reg_delete(USER, &v.key, &v.name);
            util::reg_delete_empty(USER, &v.key);
            util::reg_delete_empty(USER, v.key.trim_end_matches(r"\OpenWithProgids"));
        }
        for id in [PICTURE, FILM] {
            util::reg_delete_tree(USER, &format!(r"{CLASSES}\{id}"));
        }
        disk::kinds_changed();
    }
    /// The page of Windows where somebody can choose Skew.
    pub fn choose() {
        util::open("ms-settings:defaultapps?registeredAppUser=Skew");
    }
}
#[cfg(windows)]
pub use real::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_offers_itself() {
        let v = wanted(Path::new(r"C:\Apps\skew.exe"));
        // Nothing that Windows would take for a choice: neither the default of an ending nor UserChoice.
        for e in v.iter().filter(|v| v.key.starts_with(r"Software\Classes\.")) {
            assert!(e.key.ends_with(r"\OpenWithProgids") && !e.name.is_empty() && e.value.is_empty(), "{e:?}");
        }
        assert!(!v.iter().any(|v| v.key.contains("UserChoice")));
        assert!(v.iter().any(|v| v.value == r#""C:\Apps\skew.exe" --view "%1""#));
        assert_eq!(v.iter().filter(|v| v.key.ends_with("FileAssociations")).count(), PICTURES.len() + FILMS.len());
    }
}
