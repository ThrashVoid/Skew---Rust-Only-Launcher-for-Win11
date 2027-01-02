//! Skew's themes. The files are those of `crates/shapes` and `crates/compose/fonts`, so there is one table for all of Skew. They are
//! taken in here and not depended on: a dependency would put Skew's version into this workspace's lock file, which then would be out
//! of date with every release.
#![allow(dead_code)]
#[path = "../../../../crates/shapes/src/color.rs"]
pub mod color;
#[path = "../../../../crates/shapes/src/design.rs"]
pub mod design;
#[path = "../../../../crates/shapes/src/geom.rs"]
mod geom;
#[path = "../../../../crates/shapes/src/pixel.rs"]
mod pixel;

use geom::{rect, Rect};

macro_rules! face {
    ($name:literal) => {
        [
            include_bytes!(concat!("../../../../crates/compose/fonts/", $name, "-Regular.ttf")).as_slice(),
            include_bytes!(concat!("../../../../crates/compose/fonts/", $name, "-Semibold.ttf")).as_slice(),
        ]
    };
}

/// The two weights of a typeface that a theme names.
pub fn letters(family: &str) -> Option<[&'static [u8]; 2]> {
    Some(match family {
        "Geist" => face!("Geist"),
        "Instrument Sans" => face!("InstrumentSans"),
        "Hanken Grotesk" => face!("HankenGrotesk"),
        "Onest" => face!("Onest"),
        "Gabarito" => face!("Gabarito"),
        _ => return None,
    })
}

#[cfg(test)]
mod letters_tests {
    #[test]
    fn every_theme_has_its_letters() {
        for d in super::design::Design::ALL {
            if let Some((text, head)) = d.kit().letters {
                assert!(super::letters(text).is_some() && super::letters(head).is_some(), "{}", d.name());
            }
        }
    }
}
