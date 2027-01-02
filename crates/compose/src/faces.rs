//! The typefaces and signs of the themes. They are part of the program: nothing is installed and no file is written.
//! Where they come from and how they were cut down is in `fonts/make`.
use skew_shapes::design::Design;
use windows::core::*;
use windows::Win32::Graphics::DirectWrite::*;

/// Two weights each: what is called 400 and 600 here is as heavy as it looks best in the theme.
static FONTS: [&[u8]; 11] = [
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Semibold.ttf"),
    include_bytes!("../fonts/InstrumentSans-Regular.ttf"),
    include_bytes!("../fonts/InstrumentSans-Semibold.ttf"),
    include_bytes!("../fonts/HankenGrotesk-Regular.ttf"),
    include_bytes!("../fonts/HankenGrotesk-Semibold.ttf"),
    include_bytes!("../fonts/Onest-Regular.ttf"),
    include_bytes!("../fonts/Onest-Semibold.ttf"),
    include_bytes!("../fonts/Gabarito-Regular.ttf"),
    include_bytes!("../fonts/Gabarito-Semibold.ttf"),
    include_bytes!("../fonts/SkewIcons.ttf"),
];
/// The signs of Phosphor Icons, each where the icon font of Windows has the one that means the same.
pub const SIGNS: &str = "Skew Icons";

pub fn load(dwrite: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    unsafe {
        let f: IDWriteFactory5 = dwrite.cast()?;
        let loader = f.CreateInMemoryFontFileLoader()?;
        f.RegisterFontFileLoader(&loader)?;
        let set = f.CreateFontSetBuilder()?;
        for font in FONTS {
            // They live as long as the program, so Windows need not copy them.
            let file = loader.CreateInMemoryFontFileReference(&f, font.as_ptr() as _, font.len() as u32, None)?;
            set.AddFontFile(&file)?;
        }
        f.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
    }
}

/// The family for a text of this size, if the theme has one of its own.
pub fn family(d: Design, size: f32) -> Option<&'static str> {
    d.kit().letters.map(|(text, head)| if size >= 18.0 { head } else { text })
}
/// There are two weights, and nothing in between.
pub fn weight(w: u16) -> u16 {
    if w < 500 {
        400
    } else {
        600
    }
}

/// Which signs there are. Anything else is drawn with the font of Windows.
const HAS: &[(u32, u32)] = &[
    (0xE000, 0xE01F),
    (0xE0F0, 0xE0F1),
    (0xE701, 0xE702),
    (0xE706, 0xE708),
    (0xE70D, 0xE713),
    (0xE718, 0xE71B),
    (0xE71D, 0xE71D),
    (0xE71F, 0xE722),
    (0xE72A, 0xE72C),
    (0xE72E, 0xE72E),
    (0xE737, 0xE737),
    (0xE73E, 0xE740),
    (0xE74D, 0xE74F),
    (0xE765, 0xE765),
    (0xE767, 0xE769),
    (0xE76B, 0xE76C),
    (0xE770, 0xE771),
    (0xE774, 0xE774),
    (0xE776, 0xE777),
    (0xE77A, 0xE77B),
    (0xE77F, 0xE77F),
    (0xE783, 0xE783),
    (0xE786, 0xE787),
    (0xE7A6, 0xE7A7),
    (0xE7AC, 0xE7AD),
    (0xE7BA, 0xE7BA),
    (0xE7E8, 0xE7E8),
    (0xE7F0, 0xE7F0),
    (0xE7F4, 0xE7F6),
    (0xE80F, 0xE80F),
    (0xE823, 0xE823),
    (0xE839, 0xE839),
    (0xE83E, 0xE83F),
    (0xE850, 0xE862),
    (0xE872, 0xE874),
    (0xE890, 0xE890),
    (0xE892, 0xE893),
    (0xE896, 0xE896),
    (0xE8A3, 0xE8A3),
    (0xE8A5, 0xE8A5),
    (0xE8A7, 0xE8A7),
    (0xE8B2, 0xE8B2),
    (0xE8B7, 0xE8B7),
    (0xE8B9, 0xE8B9),
    (0xE8BB, 0xE8BB),
    (0xE8C6, 0xE8C6),
    (0xE8C8, 0xE8C8),
    (0xE8D2, 0xE8D2),
    (0xE8D6, 0xE8D7),
    (0xE8E5, 0xE8E5),
    (0xE8EE, 0xE8EF),
    (0xE916, 0xE916),
    (0xE921, 0xE923),
    (0xE943, 0xE943),
    (0xE945, 0xE946),
    (0xE950, 0xE950),
    (0xE964, 0xE964),
    (0xE968, 0xE968),
    (0xE992, 0xE995),
    (0xE9D5, 0xE9D5),
    (0xEA18, 0xEA18),
    (0xEA8F, 0xEA8F),
    (0xEA93, 0xEA93),
    (0xEA99, 0xEA99),
    (0xEB5E, 0xEB5E),
    (0xEC0A, 0xEC0A),
    (0xEC15, 0xEC15),
    (0xEC4A, 0xEC4A),
    (0xEC4F, 0xEC4F),
    (0xED1A, 0xED1A),
    (0xED3C, 0xED3D),
    (0xEDA2, 0xEDA2),
    (0xEEA0, 0xEEA0),
    (0xEF3C, 0xEF3C),
    (0xEFA5, 0xEFA5),
    (0xF08C, 0xF08C),
    (0xF0E3, 0xF0E3),
    (0xF272, 0xF272),
    (0xF384, 0xF384),
    (0xF3B1, 0xF3B1),
    (0xF5B0, 0xF5B0),
    (0xF8AC, 0xF8AE),
];
pub fn has(sign: char) -> bool {
    let c = sign as u32;
    HAS.binary_search_by(|r| {
        if r.1 < c {
            std::cmp::Ordering::Less
        } else if r.0 > c {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    })
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_theme_finds_its_letters() {
        let f: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap() };
        let all = load(&f).unwrap();
        let find = |name: &str| unsafe {
            let (mut i, mut ok) = (0, BOOL(0));
            all.FindFamilyName(&HSTRING::from(name), &mut i, &mut ok).unwrap();
            ok.as_bool().then(|| all.GetFontFamily(i).unwrap())
        };
        for d in Design::ALL.into_iter().filter(|d| !d.classic()) {
            for size in [13.0, 30.0] {
                let name = family(d, size).unwrap();
                let fam = find(name).unwrap_or_else(|| panic!("{name}"));
                for w in [400, 600] {
                    let font = unsafe { fam.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(w), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).unwrap() };
                    assert_eq!(unsafe { font.GetWeight().0 }, w, "{name}");
                    assert!(unsafe { font.HasCharacter('ğ' as u32).unwrap().as_bool() }, "{name}");
                }
            }
        }
        let signs = unsafe { find(SIGNS).unwrap().GetFont(0).unwrap() };
        for (from, to) in HAS {
            for c in *from..=*to {
                assert!(unsafe { signs.HasCharacter(c).unwrap().as_bool() }, "{c:x}");
            }
        }
    }
    #[test]
    fn signs_are_found_in_the_list() {
        assert!(HAS.windows(2).all(|p| p[0].1 < p[1].0));
        assert!(has('\u{E713}') && has('\u{E000}') && !has('A') && !has('\u{E700}'));
    }
}
