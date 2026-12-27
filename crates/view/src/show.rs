//! A picture on screen. It is painted once; zooming, moving and changing over to the next one belong to the compositor.
use crate::photo::Shot;
use skew_compose::glass::{fade, go, tiles};
use skew_compose::parts::glide;
use skew_compose::{Bitmap, Gfx, Layer};
use skew_core::Rect;
use skew_motion::{Motion, Spring};
use skew_platform::image::Pixels;
use std::rc::Rc;
use std::time::Duration;
use windows::core::{h, Result};
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// From this scale on somebody wants to see the points themselves.
const POINTS: f32 = 3.0;
/// How far a new picture comes from the side, in units of the design.
const STEP: f32 = 44.0;

pub struct Show {
    on: ContainerVisual,
    gfx: Rc<Gfx>,
    pub motion: Motion,
    pub scale: f32,
    pub room: (f32, f32),
    /// The painting device this was made with, counted.
    pub made: u64,
    slide: Option<Slide>,
    old: Vec<ContainerVisual>,
}
struct Slide {
    holder: ContainerVisual,
    base: Layer,
    ground: Option<SpriteVisual>,
    detail: Option<Layer>,
    /// The points of the base.
    px: (u32, u32),
    size: (u32, u32),
}

impl Show {
    pub fn new(s: &skew_window::Stage) -> Show {
        Show { on: s.visual.clone(), gfx: s.gfx.clone(), motion: s.motion, scale: s.scale, room: s.size, made: s.gfx.generation(), slide: None, old: vec![] }
    }
    pub fn visual(&self) -> &ContainerVisual {
        &self.on
    }
    pub fn compositor(&self) -> &Compositor {
        &self.gfx.compositor
    }
    fn paint(&self, l: &Layer, p: &Pixels) -> Result<()> {
        // Only for a moment: what is on screen is in the surface.
        let b = Bitmap::new(p.w, p.h, p.bgra.clone());
        l.paint(p.w as f32, p.h as f32, 1.0, |q| q.image(&b, q.area(), 0.0, 1.0))
    }
    /// Show another picture. `dir`: it comes from the right (1), from the left (-1) or from nowhere.
    pub fn put(&mut self, s: &Shot, at: Rect, k: f32, dir: f32) -> Result<()> {
        let c = &self.gfx.compositor;
        let holder = c.CreateContainerVisual()?;
        let base = self.gfx.layer()?;
        self.paint(&base, &s.px)?;
        holder.Children()?.InsertAtTop(&base.visual)?;
        let size = Vector2 { X: s.px.w as f32, Y: s.px.h as f32 };
        holder.SetSize(size)?;
        let ground = if s.clear {
            let v = c.CreateSpriteVisual()?;
            let cell = |i: usize| if (i % 16 < 8) == (i / 16 < 8) { [0xC4, 0xC2, 0xC2, 255] } else { [0xE4, 0xE2, 0xE2, 255] };
            v.SetBrush(&tiles(&self.gfx, &(0..256).flat_map(cell).collect::<Vec<u8>>(), 16, self.scale.round().max(1.0))?)?;
            v.SetSize(size)?;
            holder.Children()?.InsertAtBottom(&v)?;
            Some(v)
        } else {
            None
        };
        self.on.Children()?.InsertAtTop(&holder)?;
        let t = self.motion.popover();
        if let Some(o) = self.slide.take() {
            fade(&o.holder, None, 0.0, t, Duration::ZERO)?;
            self.old.push(o.holder);
        }
        self.slide = Some(Slide { holder: holder.clone(), base, ground, detail: None, px: (s.px.w, s.px.h), size: s.size });
        self.place(at, k, None)?;
        fade(&holder, Some(0.0), 1.0, t, Duration::ZERO)?;
        if dir != 0.0 {
            go(&holder, h!("Offset.X"), Some(at.x + dir * STEP * self.scale), at.x, self.motion.retreat(), Duration::ZERO)?;
        }
        Ok(())
    }
    /// The next frame of the picture that is shown.
    pub fn frame(&mut self, p: &Pixels, at: Rect, k: f32) -> Result<()> {
        let Some(s) = &mut self.slide else { return Ok(()) };
        let new = s.px != (p.w, p.h);
        if new {
            // What was shown first had only the points the window needed.
            s.px = (p.w, p.h);
            let size = Vector2 { X: p.w as f32, Y: p.h as f32 };
            s.holder.SetSize(size)?;
            if let Some(g) = &s.ground {
                g.SetSize(size)?;
            }
        }
        if let Some(s) = &self.slide {
            self.paint(&s.base, p)?;
        }
        if new {
            self.place(at, k, None)?;
        }
        Ok(())
    }
    /// The same picture again, with another number of points.
    pub fn again(&mut self, s: &Shot, at: Rect, k: f32) -> Result<()> {
        let Some(mut o) = self.slide.take() else { return self.put(s, at, k, 0.0) };
        self.paint(&o.base, &s.px)?;
        o.px = (s.px.w, s.px.h);
        let size = Vector2 { X: s.px.w as f32, Y: s.px.h as f32 };
        o.holder.SetSize(size)?;
        if let Some(g) = &o.ground {
            g.SetSize(size)?;
        }
        if let Some(d) = o.detail.take() {
            o.holder.Children()?.Remove(&d.visual)?;
        }
        self.slide = Some(o);
        self.place(at, k, None)
    }
    /// How many points there are for one of the picture.
    pub fn fine(&self) -> f32 {
        self.slide.as_ref().map_or(1.0, |s| s.px.0 as f32 / s.size.0.max(1) as f32)
    }
    /// The whole picture goes here. Its corner and its scale are on the same spring, so whatever is under the pointer stays there.
    pub fn place(&self, at: Rect, k: f32, on: Option<Spring>) -> Result<()> {
        let Some(s) = &self.slide else { return Ok(()) };
        // Point on point if there is only a rounding between them.
        let near = |to: f32, px: u32| if (to - px as f32).abs() < 1.0 { 1.0 } else { to / px as f32 };
        let (x, y) = (near(at.w, s.px.0), near(at.h, s.px.1));
        let how = if k >= POINTS { CompositionBitmapInterpolationMode::NearestNeighbor } else { CompositionBitmapInterpolationMode::Linear };
        for l in [Some(&s.base), s.detail.as_ref()].into_iter().flatten() {
            l.brush().SetBitmapInterpolationMode(how)?;
        }
        go(&s.holder, h!("Scale.X"), None, x, on, Duration::ZERO)?;
        go(&s.holder, h!("Scale.Y"), None, y, on, Duration::ZERO)?;
        glide(&s.holder, at.x, at.y, on)
    }
    /// A part of it with all its points, over the coarse whole.
    pub fn detail(&mut self, p: &Pixels, part: [u32; 4], k: f32) -> Result<()> {
        let Some(mut s) = self.slide.take() else { return Ok(()) };
        let r = (|| {
            let l = match s.detail.take() {
                Some(l) => l,
                None => {
                    let l = self.gfx.layer()?;
                    s.holder.Children()?.InsertAtTop(&l.visual)?;
                    l
                }
            };
            self.paint(&l, p)?;
            let (x, y) = (s.px.0 as f32 / s.size.0 as f32, s.px.1 as f32 / s.size.1 as f32);
            l.visual.SetOffset(Vector3 { X: part[0] as f32 * x, Y: part[1] as f32 * y, Z: 0.0 })?;
            l.visual.SetScale(Vector3 { X: part[2] as f32 * x / p.w as f32, Y: part[3] as f32 * y / p.h as f32, Z: 1.0 })?;
            l.brush().SetBitmapInterpolationMode(if k >= POINTS { CompositionBitmapInterpolationMode::NearestNeighbor } else { CompositionBitmapInterpolationMode::Linear })?;
            s.detail = Some(l);
            Ok(())
        })();
        self.slide = Some(s);
        r
    }
    pub fn no_detail(&mut self) {
        if let Some((s, d)) = self.slide.as_mut().and_then(|s| s.detail.take().map(|d| (s, d))) {
            let _ = s.holder.Children().and_then(|c| c.Remove(&d.visual));
        }
    }
    /// Nothing is shown any more, or something else.
    pub fn clear(&mut self) {
        if let Some(s) = self.slide.take() {
            self.old.push(s.holder);
        }
        self.sweep();
    }
    /// Remove what has faded away.
    pub fn sweep(&mut self) {
        for v in self.old.drain(..) {
            let _ = self.on.Children().and_then(|c| c.Remove(&v));
        }
    }
}
