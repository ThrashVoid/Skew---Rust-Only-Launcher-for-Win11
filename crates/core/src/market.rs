//! The store: which apps there are, which version of each has been looked at, and what is on this computer.
//!
//! Two lists. `apps.toml` says what an app is and which repository it comes from; it is part of the program and changes only with
//! it. `pins.json` says which file of which release was checked, down to its SHA-256 sum; a newer one is fetched from our repository. So
//! whoever could change the second list could still only point to releases of the makers named in the first.
use crate::removal::plain;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

const APPS: &str = include_str!("market/apps.toml");
const PINS: &str = include_str!("market/pins.json");
/// Where newer pins come from.
pub const NEWER: &str = "https://raw.githubusercontent.com/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11/main/crates/core/src/market/pins.json";
/// No installer has a reason to be bigger than this.
pub const LARGEST: u64 = 512 << 20;
/// A release is left alone for a week. What is wrong with one, by accident or on purpose, is mostly found in the first days.
pub const REST: i64 = 7 * 86400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Create,
    Office,
    Code,
    Tools,
}
impl Group {
    pub const ALL: [Group; 4] = [Group::Create, Group::Office, Group::Code, Group::Tools];
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub id: String,
    pub name: String,
    pub about: String,
    /// The program it can stand in for.
    #[serde(default)]
    pub like: String,
    /// What somebody should know before they install it.
    #[serde(default)]
    pub warn: String,
    pub group: Group,
    /// `owner/name` on GitHub.
    pub repo: String,
    pub licence: String,
    /// The installer among the files of a release, with `*` for what changes.
    pub file: String,
    /// Its name in the list of installed apps, if that is another one.
    #[serde(default)]
    entry: String,
    #[serde(default)]
    pub winget: String,
    #[serde(default)]
    pub quiet: String,
}
impl App {
    pub fn page(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }
    pub fn entry(&self) -> &str {
        if self.entry.is_empty() {
            &self.name
        } else {
            &self.entry
        }
    }
}

/// One file of one release, and what was found out about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub version: String,
    pub url: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    /// When its makers released it, in seconds.
    pub published: i64,
    pub stars: u64,
    /// Whose signature it has. Empty: it has none.
    pub signer: String,
    /// The list of Microsoft's winget has the very same file.
    pub winget: bool,
    /// GitHub vouches that it was built from the public source of this repository.
    pub built: bool,
    /// Microsoft Defender has looked at it and found nothing.
    pub scanned: bool,
}
impl Pin {
    /// The last part of the address.
    pub fn file(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or("")
    }
    /// Whether it can be what it says: a file of that app's own releases, with all that is needed to check it.
    fn fits(&self, a: &App) -> bool {
        let base = format!("https://github.com/{}/releases/download/", a.repo);
        // `tag/file`, and nothing that a server or Windows could read as something else.
        let rest = self.url.strip_prefix(&base).unwrap_or("");
        let plain = rest.split('/').count() == 2 && !rest.contains("..") && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.+/".contains(&b));
        let sum = self.sum.len() == 64 && self.sum.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        let kind = [".msi", ".exe"].iter().any(|e| self.file().ends_with(e));
        plain && kind && sum && matches(&a.file, self.file()) && (1..=LARGEST).contains(&self.size) && !numbers(&self.version).is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pins {
    /// When the list was made, in seconds.
    pub made: i64,
    pub apps: BTreeMap<String, Pin>,
}
impl Pins {
    /// Anything in it that does not fit its app is left out.
    pub fn read(json: &str, apps: &[App]) -> Option<Pins> {
        let mut p: Pins = serde_json::from_str(json).ok()?;
        p.apps.retain(|id, pin| apps.iter().any(|a| a.id == *id && pin.fits(a)));
        Some(p)
    }
    /// The ones this program came with.
    pub fn own(apps: &[App]) -> Pins {
        Pins::read(PINS, apps).unwrap_or_default()
    }
    /// The later list counts as a whole: an app that is no longer in it was taken out for a reason.
    pub fn or(self, other: Option<Pins>) -> Pins {
        other.filter(|o| o.made > self.made).unwrap_or(self)
    }
}

pub fn apps() -> &'static [App] {
    #[derive(Deserialize)]
    struct List {
        app: Vec<App>,
    }
    static ALL: LazyLock<Vec<App>> = LazyLock::new(|| toml::from_str::<List>(APPS).map(|l| l.app).unwrap_or_default());
    &ALL
}

/// Whether a name follows a pattern with at most one `*`.
pub fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((a, b)) => name.len() >= a.len() + b.len() && name.starts_with(a) && name.ends_with(b),
        None => pattern == name,
    }
}

/// The numbers a version starts with: `v0.24.6` and `artcraft-0.24.6` → 0, 24, 6.
fn numbers(v: &str) -> Vec<u64> {
    let v = &v[v.find(|c: char| c.is_ascii_digit()).unwrap_or(v.len())..];
    let end = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    v[..end].split('.').map_while(|n| n.parse().ok()).collect()
}
pub fn newer(a: &str, than: &str) -> bool {
    let (mut a, mut b) = (numbers(a), numbers(than));
    // `1.2` and `1.2.0.0` are the same.
    for v in [&mut a, &mut b] {
        while v.last() == Some(&0) {
            v.pop();
        }
    }
    a > b
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// No version of it has passed.
    Missing,
    Ready,
    Installed,
    /// Installed, but there is a newer one. This is the one that is there.
    Old(String),
}
/// `installed`: names and versions in the list of Windows.
pub fn status(a: &App, pin: Option<&Pin>, installed: &[(String, String)]) -> Status {
    let name = plain(a.entry());
    judge(installed.iter().find(|i| plain(&i.0) == name).map(|i| i.1.as_str()), pin)
}
/// The same for all of them, without going through the whole list for each.
pub fn statuses(pins: &Pins, installed: &[(String, String)]) -> BTreeMap<&'static str, Status> {
    let mut there = BTreeMap::new();
    for (name, version) in installed {
        there.entry(plain(name)).or_insert(version.as_str());
    }
    apps().iter().map(|a| (a.id.as_str(), judge(there.get(&plain(a.entry())).copied(), pins.apps.get(&a.id)))).collect()
}
fn judge(version: Option<&str>, pin: Option<&Pin>) -> Status {
    match (version, pin) {
        // Some installers do not say which version they are. Then nothing can be said about a newer one either.
        (Some(v), Some(p)) if !numbers(v).is_empty() && newer(&p.version, v) => Status::Old(v.into()),
        (Some(_), _) => Status::Installed,
        (None, Some(_)) => Status::Ready,
        (None, None) => Status::Missing,
    }
}

/// Which apps to show, the best first.
pub fn find(query: &str, group: Option<Group>) -> Vec<&'static App> {
    let q = query.trim();
    let mut v: Vec<(i32, &App)> = apps().iter().filter(|a| group.is_none_or(|g| g == a.group)).filter_map(|a| Some((if q.is_empty() { 0 } else { score(a, q)? }, a))).collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.0));
    v.into_iter().map(|e| e.1).collect()
}
/// Somebody who looks for Photoshop is shown what can stand in for it.
pub fn score(a: &'static App, query: &str) -> Option<i32> {
    use crate::search::score;
    score(query, &a.name).max(score(query, &a.like).map(|s| s - 5)).max(score(query, crate::i18n::tr(&a.about)).map(|s| s - 20))
}

/// A release that could be offered, before anything of it was fetched.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub pin: Pin,
    pub tag: String,
}
/// The newest finished release that has had its rest, from the answer of `/repos/…/releases`.
/// `time` turns GitHub's `2026-12-10T22:33:27Z` into seconds.
pub fn pick(releases: &str, a: &App, now: i64) -> Option<Found> {
    let v: Vec<Value> = serde_json::from_str(releases).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let found = v.iter().filter(|r| !["draft", "prerelease"].iter().any(|k| r.get(k).and_then(Value::as_bool).unwrap_or(true))).filter_map(|r| {
        let tag = text(r, "tag_name");
        let file = r.get("assets")?.as_array()?.iter().find(|f| matches(&a.file, &text(f, "name")))?;
        // A file can be replaced long after the release.
        let published = time(&text(r, "published_at"))?.max(time(&text(file, "updated_at"))?);
        let n = tag.find(|c: char| c.is_ascii_digit())?;
        let pin = Pin {
            version: tag[n..].into(),
            url: text(file, "browser_download_url"),
            size: file.get("size")?.as_u64()?,
            sum: text(file, "digest").strip_prefix("sha256:")?.to_lowercase(),
            published,
            ..Default::default()
        };
        (pin.fits(a) && now - published >= REST).then_some(Found { pin, tag })
    });
    found.fold(None, |best: Option<Found>, f| if best.as_ref().is_some_and(|b| !newer(&f.pin.version, &b.pin.version)) { best } else { Some(f) })
}
/// `2026-12-10T22:33:27Z` in seconds.
pub fn time(s: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let day = crate::date::Date::new(n(0..4)? as i32, n(5..7)? as u8, n(8..10)? as u8);
    Some(day.at(0) + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str) -> &'static App {
        apps().iter().find(|a| a.id == id).unwrap()
    }
    fn pin() -> Pin {
        Pin {
            version: "0.24.6".into(),
            url: "https://github.com/storytold/photocraft/releases/download/v0.24.6/photocraft-0.24.6-windows-x64.msi".into(),
            size: 171_552_768,
            sum: "9a0b652b1088ef3a6f1b3fcea9db8c91bb4d6c5fa9e8a688c9e87dcbd150653d".into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_list_is_in_order() {
        toml::from_str::<toml::Table>(APPS).unwrap();
        let all = apps();
        assert!(all.len() > 15, "the list cannot be read");
        let mut ids: Vec<_> = all.iter().map(|a| &a.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "an id is used twice");
        for a in all {
            assert!(a.repo.split('/').count() == 2 && a.repo.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b)), "{}", a.id);
            assert!(a.file.matches('*').count() < 2 && (a.file.ends_with(".msi") || a.file.ends_with(".exe") && !a.quiet.is_empty()), "{}", a.id);
            for t in [&a.about, &a.warn] {
                assert!(t.is_empty() || crate::i18n::known(t), "not translated: {t}");
            }
        }
        assert!(Group::ALL.iter().all(|g| all.iter().any(|a| a.group == *g)));
    }
    /// What the program comes with has to be right, not just what is left after leaving out the rest.
    #[test]
    fn its_own_pins_all_fit() {
        let whole: Pins = serde_json::from_str(PINS).unwrap();
        assert_eq!(Pins::own(apps()), whole);
    }
    #[test]
    fn a_pin_has_to_come_from_its_maker() {
        let a = app("photocraft");
        assert!(pin().fits(a));
        let bad = |f: &dyn Fn(&mut Pin)| {
            let mut p = pin();
            f(&mut p);
            !p.fits(a)
        };
        for u in [
            "http://github.com/storytold/photocraft/releases/download/v0.24.6/photocraft-0.24.6-windows-x64.msi",
            "https://github.com/st0rytold/photocraft/releases/download/v0.24.6/photocraft-0.24.6-windows-x64.msi",
            "https://github.com/storytold/photocraft/releases/download/../../../../evil/x/releases/download/v1/photocraft-0.24.6-windows-x64.msi",
            "https://github.com/storytold/photocraft/releases/download/v1%2F..%2F../photocraft-0.24.6-windows-x64.msi",
            "https://github.com/storytold/photocraft/releases/download/v0.24.6/photocraft-0.24.6-windows-x64.msi?x=1",
            "https://github.com/storytold/photocraft/releases/download/v0.24.6/photocraft-0.24.6-windows-arm64.msi",
            "https://github.com/storytold/photocraft/raw/main/photocraft-0.24.6-windows-x64.msi",
        ] {
            assert!(bad(&|p| p.url = u.into()), "{u}");
        }
        assert!(bad(&|p| p.sum.truncate(63)) && bad(&|p| p.sum = "Z".repeat(64)) && bad(&|p| p.size = 0) && bad(&|p| p.size = LARGEST + 1) && bad(&|p| p.version = "new".into()));
    }
    #[test]
    fn pins_from_the_network() {
        let all = apps();
        let mut other = Pins { made: 5, apps: BTreeMap::from([("photocraft".into(), pin()), ("zed".into(), pin()), ("unheard-of".into(), pin())]) };
        let read = Pins::read(&serde_json::to_string(&other).unwrap(), all).unwrap();
        assert_eq!(read.apps.keys().collect::<Vec<_>>(), ["photocraft"]);
        let own = Pins { made: 6, apps: BTreeMap::new() };
        assert_eq!(own.clone().or(Some(read.clone())), own, "an older list says nothing");
        other = Pins { made: 7, ..read };
        assert_eq!(own.clone().or(Some(other.clone())), other);
        assert_eq!(own.clone().or(None), own);
        assert_eq!(Pins::read("404: Not Found", all), None);
    }
    #[test]
    fn versions() {
        assert!(newer("0.24.6", "0.24.5") && newer("0.10", "0.9.9") && newer("1.151.0.6", "1.151.0.4"));
        for (a, b) in [("1.2", "1.2.0.0"), ("0.24.6", "v0.24.6"), ("2026.10.1", "2026.10.1"), ("1.0", "1.0.0-rc1")] {
            assert!(!newer(a, b) && !newer(b, a), "{a} {b}");
        }
    }
    #[test]
    fn what_is_installed() {
        let (a, p) = (app("photocraft"), pin());
        let there = |v: &str| vec![("Something".into(), "9".into()), ("PhotoCraft (x64)".into(), v.to_string())];
        assert_eq!(status(a, Some(&p), &[]), Status::Ready);
        assert_eq!(status(a, None, &[]), Status::Missing);
        assert_eq!(status(a, Some(&p), &there("0.24.6")), Status::Installed);
        assert_eq!(status(a, Some(&p), &there("0.25.0")), Status::Installed);
        assert_eq!(status(a, Some(&p), &there("0.23.0")), Status::Old("0.23.0".into()));
        assert_eq!(status(a, Some(&p), &there("")), Status::Installed);
        assert_eq!(status(a, None, &there("0.23.0")), Status::Installed);
        let list = [there("0.23.0"), vec![("Zed".into(), "9999".into())]].concat();
        let (pins, all) = (Pins::own(apps()), statuses(&Pins::own(apps()), &list));
        assert_eq!(all.len(), apps().len());
        assert!(apps().iter().all(|a| all[a.id.as_str()] == status(a, pins.apps.get(&a.id), &list)));
    }
    #[test]
    fn looking_for_one() {
        crate::i18n::set_language("en");
        let all = apps();
        let first = |q: &str| find(q, None).first().map(|a| a.id.clone()).unwrap_or_default();
        assert_eq!((first("photoshop"), first("premiere"), first("zed"), first("vs code")), ("photocraft".into(), "filmcraft".into(), "zed".into(), "rscode".into()));
        assert!(find("qqqq", None).is_empty());
        assert!(find("", Some(Group::Code)).iter().all(|a| a.group == Group::Code));
        assert_eq!(find("", None).len(), all.len());
    }
    #[test]
    fn a_release_to_offer() {
        let day = |d: i64| time("2026-12-01T00:00:00Z").unwrap() + d * 86400;
        let r = |tag: &str, at: &str, pre: bool, digest: bool| {
            let name = format!("photocraft-{}-windows-x64.msi", &tag[1..]);
            serde_json::json!({"tag_name": tag, "draft": false, "prerelease": pre, "published_at": at, "assets": [
                {"name": "photocraft-linux.deb", "size": 1},
                {"name": name, "size": 5, "digest": if digest { Value::from(format!("sha256:{}", "AB".repeat(32))) } else { Value::Null }, "updated_at": at,
                 "browser_download_url": format!("https://github.com/storytold/photocraft/releases/download/{tag}/{name}")}]})
        };
        let all = serde_json::json!([
            r("v0.9.0", "2026-12-01T00:00:00Z", false, true),
            r("v0.12.0", "2026-12-14T00:00:00Z", false, true),
            r("v0.11.0", "2026-12-03T00:00:00Z", false, false),
            r("v0.11.1", "2026-12-03T00:00:00Z", true, true),
            r("v0.10.0", "2026-12-02T00:00:00Z", false, true),
        ])
        .to_string();
        let a = app("photocraft");
        let v = |now| pick(&all, a, now).map(|f| f.pin.version);
        assert_eq!(v(day(14)).as_deref(), Some("0.10.0"), "neither a preview, nor one without a sum, nor one from yesterday");
        assert_eq!(v(day(20)).as_deref(), Some("0.12.0"));
        assert_eq!(v(day(5)), None);
        assert_eq!(pick(&all, a, day(20)).unwrap().pin.sum, "ab".repeat(32));
    }
}
