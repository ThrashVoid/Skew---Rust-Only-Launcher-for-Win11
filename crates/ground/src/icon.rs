//! One icon with its name. Each is a small window of its own, so the desktop needs no second picture as large as the screen.
use crate::place::{Item, Kind};
use skew_platform::apps;
use skew_platform::image::Pixels;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const PICTURE: f32 = 48.0;
/// Large enough for the picture on most screens.
const LOADED: i32 = 96;

#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub chosen: bool,
    pub over: bool,
}
pub fn size(scale: f32) -> (i32, i32) {
    ((92.0 * scale) as i32, (100.0 * scale) as i32)
}
pub fn load(i: &Item) -> Option<Pixels> {
    let path = i.path.to_string_lossy();
    match i.kind {
        Kind::File => apps::preview(&path, LOADED),
        Kind::Folder => apps::icon(&path, LOADED),
        Kind::Bin => apps::icon("::{645FF040-5081-101B-9F08-00AA002F954E}", LOADED),
    }
}

/// How much of each point the name covers, 0–255.
fn name(text: &str, w: i32, h: i32, scale: f32) -> Vec<u8> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return vec![0; (w * h) as usize];
        };
        let old = SelectObject(dc, b.into());
        let size = -(12.0 * scale).round() as i32;
        let font = CreateFontW(size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
        let before = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xffffff));
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        let mut t: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL | DT_END_ELLIPSIS);
        let _ = GdiFlush();
        let out = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).as_chunks::<4>().0.iter().map(|p| p[1]).collect();
        SelectObject(dc, before);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(b.into());
        let _ = DeleteDC(dc);
        out
    }
}
/// Lay a premultiplied colour over a point.
fn over(to: &mut [u8], c: [u8; 4]) {
    let rest = 255 - c[3] as u32;
    for (t, c) in to.iter_mut().zip(c) {
        *t = (c as u32 + *t as u32 * rest / 255).min(255) as u8;
    }
}
fn white(a: f32) -> [u8; 4] {
    [(a * 255.0) as u8; 4]
}
/// The plate below a chosen icon: how much of a point lies in a round rectangle.
fn plate(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - w / 2.0).abs() - w / 2.0 + r, (y - h / 2.0).abs() - h / 2.0 + r);
    let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
    (0.5 - d).clamp(0.0, 1.0)
}

fn compose(text: &str, picture: Option<&Pixels>, scale: f32, look: Look) -> Pixels {
    let (w, h) = size(scale);
    let mut out = Pixels { w: w as u32, h: h as u32, bgra: vec![0; (w * h * 4) as usize] };
    let at = |x: i32, y: i32| ((y * w + x) * 4) as usize;
    // Never quite nothing, or clicks between picture and name would fall through.
    let strength = if look.chosen {
        0.28
    } else if look.over {
        0.14
    } else {
        0.005
    };
    for y in 0..h {
        for x in 0..w {
            let a = plate(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, 12.0 * scale) * strength;
            out.bgra[at(x, y)..][..4].copy_from_slice(&white(a));
        }
    }
    if let Some(p) = picture {
        let k = (PICTURE * scale / p.w.max(p.h) as f32).min(1.0);
        let p = p.shrink(((p.w as f32 * k) as u32).max(1), ((p.h as f32 * k) as u32).max(1));
        let (left, top) = ((w - p.w as i32) / 2, (8.0 * scale) as i32 + ((PICTURE * scale) as i32 - p.h as i32) / 2);
        for y in 0..p.h as i32 {
            for x in 0..p.w as i32 {
                let c = &p.bgra[((y * p.w as i32 + x) * 4) as usize..][..4];
                over(&mut out.bgra[at(left + x, top + y)..][..4], [c[0], c[1], c[2], c[3]]);
            }
        }
    }
    let (left, top) = ((4.0 * scale) as i32, ((8.0 + PICTURE + 5.0) * scale) as i32);
    // Two lines.
    let (tw, th) = (w - 2 * left, ((34.0 * scale) as i32).min(h - top));
    let n = name(text, tw, th, scale);
    let mut shade = Pixels { w: w as u32, h: h as u32, bgra: vec![0; (w * h * 4) as usize] };
    for y in 0..th {
        for x in 0..tw {
            shade.bgra[at(left + x, top + y) + 3] = n[(y * tw + x) as usize];
        }
    }
    shade.blur((1.5 * scale).round().max(1.0) as usize);
    for y in 0..h {
        for x in 0..w {
            // Stronger than the blur leaves it: names have to be read on white as well.
            let a = (shade.bgra[at(x, y) + 3] as u32 * 5 / 2).min(215) as u8;
            over(&mut out.bgra[at(x, y)..][..4], [0, 0, 0, a]);
        }
    }
    for y in 0..th {
        for x in 0..tw {
            over(&mut out.bgra[at(left + x, top + y)..][..4], [n[(y * tw + x) as usize]; 4]);
        }
    }
    out
}

pub fn paint(h: HWND, text: &str, picture: Option<&Pixels>, scale: f32, look: Look) {
    let p = compose(text, picture, scale, look);
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.w as i32, biHeight: -(p.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(b) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            std::ptr::copy_nonoverlapping(p.bgra.as_ptr(), bits as *mut u8, p.bgra.len());
            let old = SelectObject(dc, b.into());
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let size = SIZE { cx: p.w as i32, cy: p.h as i32 };
            let _ = UpdateLayeredWindow(h, None, None, Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_is_round_and_colours_add_up() {
        assert_eq!(plate(50.0, 50.0, 100.0, 100.0, 12.0), 1.0);
        assert_eq!(plate(0.5, 0.5, 100.0, 100.0, 12.0), 0.0);
        let mut c = [100, 100, 100, 255];
        over(&mut c, [0, 0, 0, 255]);
        assert_eq!(c, [0, 0, 0, 255]);
        over(&mut c, [0; 4]);
        assert_eq!(c, [0, 0, 0, 255]);
    }
    #[test]
    fn a_name_is_drawn_and_leaves_room_to_click() {
        let look = Look { chosen: false, over: false };
        let p = compose("Recycle Bin", None, 1.0, look);
        assert!(p.bgra.chunks(4).any(|c| c == [255; 4]), "white letters");
        assert!(p.bgra[(((p.h / 2) * p.w + p.w / 2) * 4 + 3) as usize] > 0);
    }
}
