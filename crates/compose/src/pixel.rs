//! What the blocky look needs from Windows: its letters, and the signs of the icon font turned into cells.
use skew_shapes::pixel::runs;
use windows::core::*;
use windows::Win32::Foundation::{E_FAIL, RECT};
use windows::Win32::Graphics::DirectWrite::*;

/// Pixelify Sans, one weight, under the SIL Open Font License (`fonts/PixelifySans-OFL.txt`). Changed here: the figures all have
/// the same width, and they and the letters `ABCEFGLSTZft` are drawn anew, because 2, 5 and 8 or 1 and 7 looked too much alike.
static FONT: &[u8] = include_bytes!("../fonts/PixelifySans-Regular.ttf");
pub const FAMILY: &str = "Pixelify Sans";
/// Its letters are drawn on a grid of so many squares to the height of a line.
pub const EM: f32 = 1000.0 / 90.0;
/// Ground lower than this has no grass on it, because there would be room for nothing else.
pub const LOW: f32 = 40.0;

/// The nearest size in which every square of a letter gets whole points, or at least halves.
pub fn fit(size: f32) -> f32 {
    ((size * 0.87 / (EM / 2.0)).round() * EM / 2.0).max(EM)
}

/// The letters as a collection of their own. Nothing is installed and no file is written.
pub fn letters(dwrite: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    unsafe {
        let f: IDWriteFactory5 = dwrite.cast()?;
        let loader = f.CreateInMemoryFontFileLoader()?;
        f.RegisterFontFileLoader(&loader)?;
        let file = loader.CreateInMemoryFontFileReference(&f, FONT.as_ptr() as _, FONT.len() as u32, None)?;
        let set = f.CreateFontSetBuilder()?;
        set.AddFontFile(&file)?;
        f.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
    }
}

/// A sign as cells, around the middle of a square of `side` cells.
pub struct Sign {
    pub side: u32,
    pub runs: Vec<(u16, u16, u16)>,
}

/// `cells`: the size of the font. The square is larger, because some signs stick out.
pub fn sign(dwrite: &IDWriteFactory, family: &str, glyph: char, cells: u32) -> Result<Sign> {
    const FINE: usize = 4;
    unsafe {
        let mut all = None;
        dwrite.GetSystemFontCollection(&mut all, false)?;
        let all: IDWriteFontCollection = all.ok_or(E_FAIL)?;
        let (mut i, mut ok) = (0, BOOL(0));
        all.FindFamilyName(&HSTRING::from(family), &mut i, &mut ok)?;
        if !ok.as_bool() {
            return Err(E_FAIL.into());
        }
        let face = all.GetFontFamily(i)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?.CreateFontFace()?;
        let mut index = 0u16;
        face.GetGlyphIndices(&(glyph as u32), 1, &mut index)?;
        let mut font = DWRITE_FONT_METRICS::default();
        face.GetMetrics(&mut font);
        let mut m = DWRITE_GLYPH_METRICS::default();
        face.GetDesignGlyphMetrics(&index, 1, &mut m, false)?;

        let side = (cells + cells / 2 * 2) as usize;
        let wide = side * FINE;
        let em = cells as f32 * FINE as f32;
        let k = em / font.designUnitsPerEm as f32;
        let (up, down) = (font.ascent as f32 * k, font.descent as f32 * k);
        let start = (wide as f32 / 2.0 - m.advanceWidth as f32 * k / 2.0, wide as f32 / 2.0 + (up - down) / 2.0);
        let mut run = DWRITE_GLYPH_RUN { fontEmSize: em, glyphCount: 1, glyphIndices: &index, ..Default::default() };
        run.fontFace = std::mem::ManuallyDrop::new(Some(face));
        let made = dwrite.CreateGlyphRunAnalysis(&run, 1.0, None, DWRITE_RENDERING_MODE_ALIASED, DWRITE_MEASURING_MODE_NATURAL, start.0.round(), start.1.round());
        drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
        let area = RECT { left: 0, top: 0, right: wide as i32, bottom: wide as i32 };
        let mut mask = vec![0u8; wide * wide];
        made?.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &area, &mut mask)?;
        Ok(Sign { side: side as u32, runs: runs(&mask, side, FINE) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_fall_on_the_grid() {
        for s in [9.0, 11.0, 12.5, 13.0, 13.5, 15.0, 20.0, 34.0, 64.0] {
            let halves = fit(s) / (EM / 2.0);
            assert!((halves - halves.round()).abs() < 1e-3 && fit(s) >= EM, "{s}");
        }
        assert_eq!(fit(12.0), fit(13.5), "small text is all of one size");
    }
    #[test]
    fn letters_and_signs_are_there() {
        let f: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap() };
        let c = letters(&f).unwrap();
        let (mut i, mut ok) = (0, BOOL(0));
        unsafe { c.FindFamilyName(&HSTRING::from(FAMILY), &mut i, &mut ok).unwrap() };
        assert!(ok.as_bool());
        // The gear of the settings, in the older of the two icon fonts, which every Windows has.
        if let Ok(s) = sign(&f, "Segoe MDL2 Assets", '\u{E713}', 15) {
            let cells: u32 = s.runs.iter().map(|r| r.2 as u32).sum();
            assert!((20..200).contains(&cells), "{cells}");
            let (l, r) = (s.runs.iter().map(|r| r.0).min().unwrap() as u32, s.runs.iter().map(|r| r.0 + r.2).max().unwrap() as u32);
            assert!((l + r).abs_diff(s.side) <= 2, "in the middle: {l} {r} of {}", s.side);
        }
    }
}
