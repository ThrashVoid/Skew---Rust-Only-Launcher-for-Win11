use crate::Id;
use skew_compose::{Align, Bitmap, Painter, TextStyle};
use skew_core::color::{rgb, Color, Palette};
use skew_core::config::Config;
use skew_core::design::{Design, Kit};
use skew_core::edit::TextBox;
use skew_core::{profile, rect, Rect};
use skew_platform::util;
use std::cell::Cell;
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

thread_local! {
    static DESIGN: Cell<Option<Design>> = const { Cell::new(None) };
}
/// The theme of the windows of this thread.
pub fn design() -> Design {
    DESIGN.get().unwrap_or_else(|| {
        let cfg = Config::load(&profile::settings(&util::data_dir()));
        let d = asked().unwrap_or(cfg.look.design);
        DESIGN.set(Some(d));
        d
    })
}
/// For pictures, whatever is chosen on this computer.
pub(crate) fn asked() -> Option<Design> {
    // The pixel look belongs to the one from before the themes.
    if std::env::var_os("SKEW_SKIN").is_some_and(|s| s == "pixel") {
        return Some(Design::Classic);
    }
    let d = std::env::var_os("SKEW_THEME")?;
    Design::ALL.into_iter().find(|a| d.eq_ignore_ascii_case(a.name()))
}
pub(crate) fn wear(d: Design) {
    DESIGN.set(Some(d));
}
/// The height of [`Ui::top`], the same in every window, so that its buttons lie at the same place.
pub fn head() -> f32 {
    if design().classic() {
        52.0
    } else {
        design().kit().title
    }
}
/// How large a window opens that is `classic` in the look before the themes. They need more room around everything.
pub fn size(classic: (f32, f32)) -> (f32, f32) {
    if design().classic() {
        classic
    } else {
        (classic.0.max(1080.0), classic.1.max(680.0))
    }
}

impl<A: Clone + PartialEq> Ui<'_, '_, A> {
    pub fn area(&self) -> Rect {
        self.p.area()
    }
    pub fn classic(&self) -> bool {
        self.c.design.classic()
    }
    pub fn kit(&self) -> Kit {
        self.c.design.kit()
    }
    /// From the edge of the window to what is in it.
    pub fn pad(&self) -> f32 {
        if self.classic() {
            20.0
        } else {
            self.kit().inner + 6.0
        }
    }
    /// What buttons and fields are made of.
    pub fn soft(&self) -> Color {
        match self.c.design {
            Design::Graphite => rgb(0x1b1b1d),
            Design::Clear => self.c.card,
            Design::Daylight => self.c.well,
            Design::Cove | Design::Classic => self.c.track,
        }
    }
    /// The row of a list that is chosen.
    pub fn chosen(&self) -> Color {
        match self.c.design {
            Design::Graphite => rgb(0x1e1e20),
            Design::Clear => self.c.track,
            Design::Daylight => self.c.well,
            Design::Cove => self.c.track,
            Design::Classic => self.c.raised,
        }
    }
    /// The same, where the look before the themes had it quieter.
    pub fn chosen_or_track(&self) -> Color {
        if self.classic() {
            self.c.track
        } else {
            self.chosen()
        }
    }
    /// A plate that holds what belongs together.
    pub fn card(&self, r: Rect) {
        let round = self.kit().card;
        self.p.fill(r, round, self.c.card);
        if self.c.design == Design::Graphite {
            self.p.stroke(r, round, 1.0, self.c.line);
        }
    }
    /// The name of the window, at the left of its top.
    pub fn name(&self, top: &mut Rect, s: &str) {
        let (size, c) = if self.classic() { (15.0, self.c) } else { (self.kit().title_size, self.c) };
        let w = self.p.measure(s, size, 600).min(top.w);
        self.text(s, top.cut_left(w + 2.0), size, 600, c.text);
        top.cut_left(16.0_f32.min(top.w));
    }
    /// A few words of which one holds, side by side in one pill: how wide that is, and the pill itself.
    pub fn choice_width(&self, items: &[(&str, bool, A)]) -> f32 {
        items.iter().map(|i| self.p.measure(i.0, 12.5, 600) + 28.0).sum::<f32>() + 6.0
    }
    pub fn choice(&mut self, r: Rect, items: &[(&str, bool, A)]) {
        let c = self.c;
        self.p.fill(r, r.h / 2.0, self.soft());
        let mut a = r.inset(3.0, 3.0);
        for (label, on, act) in items {
            let b = a.cut_left(self.p.measure(label, 12.5, 600) + 28.0);
            if *on {
                self.p.fill(b, b.h / 2.0, c.accent);
            }
            self.center(label, b, 12.5, if *on { 600 } else { 400 }, if *on { c.on_accent } else { c.dim });
            self.spot(b, label, Some(b.h / 2.0), act.clone());
        }
    }
    /// One line of the list at the left side of a window.
    pub fn side(&mut self, r: Rect, glyph: char, label: &str, more: &str, on: bool, act: A) {
        let (c, round) = (self.c, self.kit().row);
        if on {
            self.p.fill(r, round, self.chosen());
        }
        let mut a = r.inset(12.0, 0.0);
        self.p.icon(glyph, a.cut_left(18.0), 16.0, if on { c.text } else { c.dim });
        a.cut_left(10.0);
        let w = self.p.measure(more, 12.5, 400);
        self.right(more, a.cut_right(w + 2.0), 12.5, 400, c.dim);
        self.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
        self.spot(r, label, Some(round), act);
    }
    /// The ground of that list.
    pub fn side_line(&self, r: Rect) {
        if self.c.design == Design::Graphite {
            self.p.fill(rect(r.right() - 1.0, r.y, 1.0, r.h), 0.0, self.c.line);
        }
    }
    /// A switch at the right end of `r`. `planned`: it is not there yet.
    pub fn switch(&self, r: Rect, on: bool, planned: bool) {
        let c = self.c;
        let t = self.p.crisp(rect(r.right() - 42.0, r.cy() - 12.0, 42.0, 24.0));
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        let (off, knob) = match c.design {
            Design::Clear => (c.track, Color::WHITE),
            Design::Daylight => (rgb(0xcfcac2), Color::WHITE),
            _ => (c.track, c.dim),
        };
        if planned {
            self.p.stroke(t, 12.0, 1.6, c.accent);
            self.p.circle(x, t.cy(), 8.0, c.accent);
        } else {
            self.p.fill(t, 12.0, if on { c.accent } else { off });
            self.p.circle(x, t.cy(), 9.0, if on { c.on_accent } else { knob });
        }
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
        self.p.icon(glyph, r, if self.classic() { 15.0 } else { 17.0 }, self.c.text);
        self.spot(r, label, Some(if self.classic() { 9.0 } else { r.h.min(r.w) / 2.0 }), act);
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: A) {
        let c = self.c;
        let (fill, ink) = match kind {
            Kind::Normal => (self.soft(), c.text),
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
        let (c, whole) = (self.c, r);
        // Nearer to each other and round in the themes, and away from the round corner of the window.
        let (wide, size, light) = if self.classic() {
            (44.0, 10.0, (40.0, 32.0, 9.0))
        } else {
            r.cut_right(self.kit().inner - 7.0);
            (34.0, 14.0, (30.0, 30.0, 15.0))
        };
        for (g, hit, label) in [('\u{E8BB}', Hit::Close, "Close"), (if self.most { '\u{E923}' } else { '\u{E922}' }, Hit::Most, "Maximize"), ('\u{E921}', Hit::Least, "Minimize")] {
            let b = r.cut_right(wide);
            self.p.icon(g, b, size, if self.active { c.text } else { c.faint });
            self.out.spots.push(Spot { r: b.center(light.0, light.1), act: hit, label: skew_core::i18n::tr(label).into(), glow: Some(light.2) });
        }
        if c.design == Design::Graphite {
            self.p.fill(rect(whole.x, whole.bottom() - 1.0, whole.w, 1.0), 0.0, c.line);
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
        self.p.fill(r, r.h / 2.0, if on { c.raised } else { self.soft() });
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
