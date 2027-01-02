//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use skew_shapes::{rect, Rect};
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}

impl Tree {
    fn new(win: HWND) -> Option<Tree> {
        unsafe {
            (|| -> Result<Tree> {
                let dev: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
                let _target = dev.CreateTargetForHwnd(win, true)?;
                let host = dev.CreateVisual()?;
                _target.SetRoot(&host)?;
                Ok(Tree { dev, host, _target })
            })()
            .ok()
        }
    }
    fn valid(&self) -> bool {
        unsafe {
            match self.dev.cast::<IDCompositionDevice>() {
                Ok(d) => d.CheckDeviceState().is_ok_and(|ok| ok.as_bool()),
                Err(_) => true,
            }
        }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// The last lists applied on the current tree, including windows DWM refused to register.
    wanted: [Wanted; 2],
}

/// Who shows pictures. Each keeps its own list, and both can show the same window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    Panel,
    Dock,
}

#[derive(Clone, Default)]
struct Wanted {
    list: Vec<(isize, Rect)>,
    radius: f32,
    fill: bool,
}

struct Pic {
    spot: Within,
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    k: f32,
    id: isize,
    /// How large the window is.
    size: (f32, f32),
    /// Only with rounded corners.
    page: Option<(IDCompositionVisual2, IDCompositionRectangleClip)>,
}

#[derive(Debug, PartialEq)]
enum Recovery {
    /// Committed cleanly, or nothing needed DirectComposition.
    Done,
    /// Device failed on first try: drop it, build a fresh one, and try rounded thumbnails again.
    Rebuild,
    /// Still failing after a rebuild: drop it and fall back to plain DWM thumbnails.
    Plain,
}

fn after_commit(ok: bool, rebuilt: bool) -> Recovery {
    if ok {
        Recovery::Done
    } else if !rebuilt {
        Recovery::Rebuild
    } else {
        Recovery::Plain
    }
}

fn settled(tree_valid: bool, wanted: &[(isize, Rect)], list: &[(isize, Rect)]) -> bool {
    tree_valid && wanted == list
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], wanted: Default::default() }
    }
    /// Whether the composition device, if created, is still valid.
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    fn tree(&mut self) -> Option<&Tree> {
        if !self.healthy() {
            self.tree = None;
        }
        if self.tree.is_none() {
            self.tree = Tree::new(self.win);
        }
        self.tree.as_ref()
    }
    /// Whether this exact list has already been applied on a healthy device.
    pub fn shows(&self, spot: Within, list: &[(isize, Rect)]) -> bool {
        settled(self.healthy(), &self.wanted[spot as usize].list, list)
    }
    /// Drop the composition device so the next preview builds a fresh one after a display or DWM reset.
    pub fn recover(&mut self) {
        self.clear(Within::Panel);
        self.clear(Within::Dock);
        self.tree = None;
    }
    /// The same windows as now, wherever they are to be.
    pub fn same(&self, spot: Within, list: &[(isize, Rect)]) -> bool {
        let wanted = &self.wanted[spot as usize].list;
        !list.is_empty() && self.healthy() && wanted.len() == list.len() && wanted.iter().zip(list).all(|(a, b)| a.0 == b.0)
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place, or `fill`s it
    /// with its upper left part. Those that have only moved take `glide` seconds for it.
    pub fn show(&mut self, spot: Within, list: &[(isize, Rect)], radius: f32, fill: bool, glide: f32) {
        if !self.healthy() {
            self.recover();
        }
        if self.wanted[spot as usize].list == list {
            return;
        }
        self.wanted[spot as usize] = Wanted { list: list.to_vec(), radius, fill };
        self.apply(spot, glide, true);
        let mut rebuilt = false;
        loop {
            let ok = self.tree.as_ref().is_none_or(|t| unsafe { t.dev.Commit() }.is_ok());
            let rounded = match after_commit(ok, rebuilt) {
                Recovery::Done => break,
                Recovery::Rebuild => true,
                Recovery::Plain => false,
            };
            rebuilt = true;
            // Everything goes with the device, so both lists have to come back.
            let wanted = self.wanted.clone();
            self.recover();
            self.wanted = wanted;
            self.apply(Within::Panel, 0.0, rounded);
            self.apply(Within::Dock, 0.0, rounded);
            if !rounded {
                break;
            }
        }
    }
    fn apply(&mut self, spot: Within, glide: f32, rounded: bool) {
        let Wanted { list, radius, fill } = self.wanted[spot as usize].clone();
        let (mut old, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shown).into_iter().partition(|p| p.spot == spot);
        self.shown = rest;
        for (source, at) in &list {
            // Starting over makes it blink, so one that has only moved is moved. Rounding to whole
            // pixels may have changed its size by one.
            let same = |p: &Pic| p.source == *source && (fill || (p.at.w - at.w).abs() < 1.5 && (p.at.h - at.h).abs() < 1.5);
            let pic = match old.iter().position(same) {
                Some(i) if old[i].at == *at => Some(old.remove(i)),
                Some(i) => {
                    let p = old.remove(i);
                    let by = (p.at.x - at.x, p.at.y - at.y);
                    let p = if fill { p.filling(*at, radius) } else { p.moved(*at) };
                    if let (Some(t), Some((v, _))) = (&self.tree, &p.page) {
                        let _ = travel(t, v, by, glide);
                    }
                    Some(p)
                }
                None => self.add(spot, *source, *at, radius, fill, rounded),
            };
            self.shown.extend(pic);
        }
        for p in old {
            self.drop_pic(p);
        }
    }
    /// Whether any of these windows is on show.
    pub fn any(&self, spot: Within, list: &[(isize, Rect)]) -> bool {
        self.shown.iter().any(|p| p.spot == spot && list.iter().any(|l| l.0 == p.source))
    }
    /// What the last list had in it.
    pub fn sources(&self, spot: Within) -> Vec<isize> {
        self.wanted[spot as usize].list.iter().map(|w| w.0).collect()
    }
    pub fn clear(&mut self, spot: Within) {
        self.wanted[spot as usize].list.clear();
        if !self.shown.iter().any(|p| p.spot == spot) {
            if !self.healthy() {
                self.tree = None;
            }
            return;
        }
        let (go, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut self.shown).into_iter().partition(|p| p.spot == spot);
        self.shown = stay;
        for p in go {
            self.drop_pic(p);
        }
        if let Some(t) = &self.tree {
            if !t.valid() || unsafe { t.dev.Commit() }.is_err() {
                self.tree = None;
            }
        }
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some((v, _)), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, spot: Within, src: isize, at: Rect, radius: f32, fill: bool, rounded: bool) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let (k, q) = fits((w, h), at, fill);
            let whole = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
            if rounded {
                if let (Some(f), Some(t)) = (shared(), self.tree()) {
                    const ENABLE_3D: u32 = 0x400_0000;
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                        rcDestination: whole,
                        rcSource: whole,
                        opacity: 255,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                    if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                        let v = IUnknown::from_raw(v);
                        if let Ok(page) = place(t, &v, q, k, radius) {
                            let _ = DwmUnregisterThumbnail(plain);
                            return Some(Pic { spot, source: src, at, fills: q, k, id, size: (w, h), page: Some(page) });
                        }
                        let _ = DwmUnregisterThumbnail(id);
                    }
                }
            }
            let p = Pic { spot, source: src, at, fills: q, k, id: plain, size: (w, h), page: None };
            p.put();
            Some(p)
        }
    }
}

/// How much smaller a window of this size is drawn, and the part of its place it takes.
fn fits((w, h): (f32, f32), at: Rect, fill: bool) -> (f32, Rect) {
    let (x, y) = (at.w / w, at.h / h);
    // Never larger than it is, that would only make it blurred.
    let k = if fill { x.max(y) } else { x.min(y) }.min(1.0);
    let q = at.center((w * k).min(at.w).round(), (h * k).min(at.h).round());
    (k, rect(q.x.round(), q.y.round(), q.w, q.h))
}

impl Pic {
    /// Take another place, larger or smaller, without starting over.
    fn filling(mut self, at: Rect, radius: f32) -> Pic {
        (self.k, self.fills) = fits(self.size, at, true);
        self.at = at;
        if let Some((_, clip)) = &self.page {
            let _ = cut(clip, (self.fills.w / self.k, self.fills.h / self.k), radius / self.k);
        }
        self.put();
        self
    }
    fn moved(mut self, at: Rect) -> Pic {
        self.fills = self.fills.offset(at.x - self.at.x, at.y - self.at.y);
        self.at = at;
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some((v, _)) => v.SetTransform2(&Matrix3x2 { M11: self.k, M12: 0.0, M21: 0.0, M22: self.k, M31: q.x, M32: q.y }),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let part = RECT { left: 0, top: 0, right: (q.w / self.k).round() as i32, bottom: (q.h / self.k).round() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE,
                        rcDestination: to,
                        rcSource: part,
                        fVisible: true.into(),
                        ..Default::default()
                    };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

/// Come from `by` pixels away, quickly at first. Nothing of ours has to run for it.
fn travel(t: &Tree, v: &IDCompositionVisual2, by: (f32, f32), time: f32) -> Result<()> {
    unsafe {
        if time <= 0.0 {
            v.SetOffsetX2(0.0)?;
            return v.SetOffsetY2(0.0);
        }
        // by * (1 - t / time)^3
        let way = |by: f32| -> Result<IDCompositionAnimation> {
            let a = t.dev.CreateAnimation()?;
            a.AddCubic(0.0, by, -3.0 * by / time, 3.0 * by / time.powi(2), -by / time.powi(3))?;
            a.End(time as f64, 0.0)?;
            Ok(a)
        };
        v.SetOffsetX(&way(by.0)?)?;
        v.SetOffsetY(&way(by.1)?)
    }
}

/// Show this much of a window from its upper left corner, all in its own points.
fn cut(clip: &IDCompositionRectangleClip, size: (f32, f32), q: f32) -> Result<()> {
    unsafe {
        clip.SetLeft2(0.0)?;
        clip.SetTop2(0.0)?;
        clip.SetRight2(size.0)?;
        clip.SetBottom2(size.1)?;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)
    }
}
fn place(t: &Tree, v: &IUnknown, at: Rect, k: f32, radius: f32) -> Result<(IDCompositionVisual2, IDCompositionRectangleClip)> {
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let clip = t.dev.CreateRectangleClip()?;
        cut(&clip, (at.w / k, at.h / k), radius / k)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x, M32: at.y })?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        t.host.AddVisual(&page, false, None)?;
        Ok((page, clip))
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear(Within::Panel);
        self.clear(Within::Dock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_failure_rebuilds_once_then_falls_back_to_plain() {
        assert_eq!(after_commit(true, false), Recovery::Done);
        assert_eq!(after_commit(true, true), Recovery::Done);
        assert_eq!(after_commit(false, false), Recovery::Rebuild);
        assert_eq!(after_commit(false, true), Recovery::Plain);
    }

    #[test]
    fn a_window_fits_or_fills_its_place() {
        let at = rect(10.0, 20.0, 300.0, 400.0);
        assert_eq!(fits((1600.0, 800.0), at, false), (0.1875, rect(10.0, 145.0, 300.0, 150.0)));
        assert_eq!(fits((1600.0, 800.0), at, true), (0.5, at));
        // A small one keeps its size, in the middle.
        assert_eq!(fits((100.0, 50.0), at, true), (1.0, rect(110.0, 195.0, 100.0, 50.0)));
    }
    #[test]
    fn settled_list_requires_a_healthy_device_and_matching_targets() {
        let a = [(1, rect(0.0, 0.0, 100.0, 60.0))];
        let b = [(2, rect(0.0, 0.0, 100.0, 60.0))];
        assert!(settled(true, &a, &a));
        assert!(!settled(false, &a, &a), "a lost device must rebuild even for the same list");
        assert!(!settled(true, &a, &b));
        assert!(!settled(true, &[], &a));
    }
}
