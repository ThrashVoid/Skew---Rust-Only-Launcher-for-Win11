use crate::Id;
use skew_compose::{Align, Bitmap, Painter, TextStyle};
use skew_core::color::{Color, Palette};
use skew_core::edit::TextBox;
use skew_core::{rect, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Normal,
    /// The one thing this place is for.
    Main,
    Danger,
}

/// Something that can be clicked.
#[derive(Clone, Debug)]
pub struct Spot<A> {
    pub r: Rect,
    pub act: Hit<A>,
    pub label: String,
    /// Corners of the light under the pointer; none without it.
    pub glow: Option<f32>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Hit<A> {
    Act(A),
    Field(Id),
    Least,
    Most,
    Close,
}
pub(crate) struct ListAt {
    pub id: Id,
    pub area: Rect,
    pub row: f32,
    pub rows: usize,
    pub float: Option<Float>,
}
/// How a part that floats over the stages looks from outside.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Float {
    Bare,
    /// A plate of glass with corners this round.
    Plate(f32),
}
pub(crate) struct Out<A> {
    pub spots: Vec<Spot<A>>,
    pub lists: Vec<ListAt>,
    pub stages: Vec<(Id, Rect)>,
    pub edits: Vec<(Id, Rect, f32)>,
    pub caret: Option<Rect>,
    /// Where the window can be taken with the mouse.
    pub caption: Option<Rect>,
}
impl<A> Default for Out<A> {
    fn default() -> Self {
        Out { spots: vec![], lists: vec![], stages: vec![], edits: vec![], caret: None, caption: None }
    }
}

pub struct Ui<'a, 'p, A> {
    /// For everything that is not here: charts, rings, pictures.
    pub p: &'a mut Painter<'p>,
    pub c: Palette,
    /// The window has the keyboard.
    pub active: bool,
    pub(crate) most: bool,
    pub(crate) fields: &'a HashMap<Id, TextBox>,
    pub(crate) field: Option<Id>,
    pub(crate) out: &'a mut Out<A>,
}

/// The height of [`Ui::top`], the same in every window, so that its buttons lie at the same place.
pub const TOP: f32 = 52.0;

impl<A: Clone + PartialEq> Ui<'_, '_, A> {
    pub fn area(&self) -> Rect {
        self.p.area()
    }
    fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
        TextStyle { size, weight, align, color, wrap: false }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Left));
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Center));
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, Self::style(size, weight, color, Align::Right));
    }
    /// A picture, or the first letter of the name until it is there.
    pub fn picture(&self, b: Option<&Bitmap>, name: &str, r: Rect) {
        match b {
            Some(b) => self.p.image_fit(b, r, 1.0),
            None => {
                self.p.fill(r, r.h * 0.26, self.c.track);
                let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
                self.center(&l, r, r.h * 0.5, 600, self.c.dim);
            }
        }
    }
    pub fn spot(&mut self, r: Rect, label: &str, glow: Option<f32>, act: A) {
        self.out.spots.push(Spot { r, act: Hit::Act(act), label: label.into(), glow });
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: A) {
        self.p.icon(glyph, r, 15.0, self.c.text);
        self.spot(r, label, Some(9.0), act);
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: A) {
        let c = self.c;
        let (fill, ink) = match kind {
            Kind::Normal => (c.track, c.text),
            Kind::Main => (c.accent, c.on_accent),
            Kind::Danger => (c.bad.alpha(0.2), c.bad),
        };
        self.p.fill(r, r.h / 2.0, fill);
        let w = self.p.measure(label, 13.0, 600);
        let icon = if glyph.is_some() { 22.0 } else { 0.0 };
        let mut a = r.center((w + icon + 2.0).min(r.w - 16.0), r.h);
        if let Some(g) = glyph {
            self.p.icon(g, a.cut_left(16.0), 14.0, ink);
            a.cut_left(6.0);
        }
        self.text(label, a, 13.0, 600, ink);
        self.spot(r, label, Some(r.h / 2.0), act);
    }
    /// The top of the window: its own buttons, and room to take it with the mouse. Returns what is left of `r`.
    pub fn top(&mut self, mut r: Rect) -> Rect {
        self.out.caption = Some(r);
        let c = self.c;
        for (g, hit, label) in [('\u{E8BB}', Hit::Close, "Close"), (if self.most { '\u{E923}' } else { '\u{E922}' }, Hit::Most, "Maximize"), ('\u{E921}', Hit::Least, "Minimize")] {
            let b = r.cut_right(44.0);
            self.p.icon(g, b, 10.0, if self.active { c.text } else { c.faint });
            self.out.spots.push(Spot { r: b.center(40.0, 32.0), act: hit, label: skew_core::i18n::tr(label).into(), glow: Some(9.0) });
        }
        r
    }
    /// Rows of the same height that scroll. [`App::row`](crate::App::row) draws them.
    pub fn list(&mut self, id: Id, area: Rect, row: f32, rows: usize) {
        self.out.lists.push(ListAt { id, area, row, rows, float: None });
    }
    /// A small part that lies over the stages, on a plate of glass with this `radius` or on nothing. It fades in when it is
    /// announced for the first time and out when it no longer is. [`App::row`](crate::App::row) draws it, as the only row
    /// of a list, and [`Cx::only_rows`](crate::Cx::only_rows) paints it alone.
    pub fn float(&mut self, id: Id, area: Rect, radius: Option<f32>) {
        self.out.lists.push(ListAt { id, area, row: area.h, rows: 1, float: Some(radius.map_or(Float::Bare, Float::Plate)) });
    }
    /// A place for pictures that move by themselves, such as a film. [`App::staged`](crate::App::staged) fills it.
    /// It covers what is drawn there, and clicks go to the spots under it.
    pub fn stage(&mut self, id: Id, r: Rect) {
        self.out.stages.push((id, r));
    }
    pub fn field(&mut self, r: Rect, id: Id, placeholder: &str, glyph: Option<char>) {
        const SIZE: f32 = 13.5;
        let c = self.c;
        let on = self.field == Some(id);
        self.p.fill(r, r.h / 2.0, if on { c.raised } else { c.track });
        let mut a = r.inset(16.0, 0.0);
        if let Some(g) = glyph {
            self.p.icon(g, a.cut_left(18.0), 14.0, c.dim);
            a.cut_left(6.0);
        }
        self.out.spots.push(Spot { r, act: Hit::Field(id), label: placeholder.into(), glow: None });
        let empty = TextBox::default();
        let t = self.fields.get(id).unwrap_or(&empty);
        if t.text.is_empty() {
            self.text(placeholder, a, SIZE, 400, c.faint);
        }
        let x = |at: usize| self.p.measure(&t.text.chars().take(at).collect::<String>(), SIZE, 400);
        let caret = x(t.caret);
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((id, rect(a.x - shift, a.y, a.w + shift, a.h), SIZE));
        let (from, to) = t.selection();
        let marked = (on && from != to).then(|| (x(from), x(to)));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked {
            self.p.fill(rect(a.x + l - shift, a.cy() - SIZE * 0.75, r - l, SIZE * 1.5), 4.0, c.accent.alpha(0.35));
        }
        self.text(&t.text, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), SIZE, 400, c.text);
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - SIZE * 0.7, 1.6, SIZE * 1.4));
        }
    }
}
