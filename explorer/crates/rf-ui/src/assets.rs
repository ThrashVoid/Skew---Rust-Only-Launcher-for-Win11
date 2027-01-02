//! The file manager and SkewLook share the same static paths and SVG bytes.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use crate::icons::{ICONS, SIGNS};

pub struct IconAssets;

impl AssetSource for IconAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let table = if path.starts_with("signs/") { SIGNS } else { ICONS };
        let index = table.binary_search_by(|(key, _)| key.cmp(&path));
        Ok(index.ok().map(|i| Cow::Borrowed(table[i].1)))
    }

    fn list(&self, prefix: &str) -> gpui::Result<Vec<SharedString>> {
        // Matching paths are contiguous. Find both ends so the result allocates once.
        let first = ICONS.partition_point(|&(key, _)| key < prefix);
        let rest = &ICONS[first..];
        let count = rest.partition_point(|(key, _)| key.starts_with(prefix));
        Ok(rest[..count].iter().map(|&(key, _)| SharedString::new_static(key)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_matches_only_paths_with_the_requested_prefix_in_order() {
        for prefix in ["", "icons/", "icons/arrow", "icons/arrow-down.", "icons/x.svg", "icons/zoo", "other/"] {
            let paths = IconAssets.list(prefix).unwrap();
            let expected = ICONS.iter().map(|&(key, _)| key).filter(|key| key.starts_with(prefix));
            assert!(paths.iter().map(|path| path.as_str()).eq(expected), "{prefix}");
        }
    }

    #[test]
    fn every_icon_has_a_sign_of_skews_themes() {
        assert_eq!(ICONS.len(), SIGNS.len());
        for (icon, sign) in ICONS.iter().zip(SIGNS) {
            assert_eq!(icon.0.strip_prefix("icons/"), sign.0.strip_prefix("signs/"));
            assert!(IconAssets.load(sign.0).unwrap().is_some_and(|svg| svg.windows(4).any(|w| w == b"<svg")), "{}", sign.0);
        }
    }

    #[test]
    fn loading_requires_the_exact_path() {
        for path in ["", "icons/", "icons/x", "icons/X.svg", "x.svg", "icons/../icons/x.svg"] {
            assert!(IconAssets.load(path).unwrap().is_none(), "{path}");
        }
    }
}
