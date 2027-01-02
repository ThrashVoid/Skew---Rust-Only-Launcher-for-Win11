//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use skew_platform::image::Pixels;
use skew_platform::{apps, image, wins};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// The picture of the profile.
pub const ME: &str = "me:";

/// Pictures of the apps in the store: `store:zed` is the icon, `store:zed-1` the first screenshot. They are part of the program, so that
/// nobody learns from a download what is looked at. Where they come from is in docs/STORE-PICTURES.md.
pub const STORE: &str = "store:";
static PICTURES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/store.rs"));

/// How many screenshots there are of an app of the store.
pub fn shots(app: &str) -> usize {
    PICTURES.iter().filter(|p| p.0.strip_prefix(app).is_some_and(|r| r.starts_with('-'))).count()
}

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(STORE) {
        let shot = p.rsplit_once('-').is_some_and(|e| e.1.parse::<u8>().is_ok());
        let p = PICTURES.iter().find(|x| x.0 == p).and_then(|x| image::decode(x.1, 0).ok());
        return if shot { p } else { p.map(image::dressed) };
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if let Some(p) = key.strip_prefix(ME) {
        return image::load(p, skew_core::profile::PICTURE).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok().map(image::dressed);
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe" && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| apps::icon(key, SIZE.load(Relaxed))).or_else(|| apps::sender_icon(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_of_the_store() {
        skew_platform::util::hold_com();
        let apps = skew_core::market::apps();
        for a in apps {
            let icon = load(&format!("{STORE}{}", a.id), None).unwrap_or_else(|| panic!("no icon of {}", a.name));
            // Sharp at the size of a card, also on a screen at 200 %.
            assert!(icon.w.max(icon.h) >= 128, "{}: {} x {}", a.name, icon.w, icon.h);
            for n in 1..=shots(&a.id) {
                assert!(load(&format!("{STORE}{}-{n}", a.id), None).is_some(), "{} {n}", a.name);
            }
        }
        // None is left over from an app that is gone.
        for (name, _) in PICTURES {
            assert!(apps.iter().any(|a| name.strip_prefix(a.id.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('-'))), "{name}");
        }
    }
}
