//! The controls. A view is a function that draws itself and says what can be clicked;
//! anything that has to move is declared here and carried out by the compositor.
use crate::state::*;
use skew_compose::{Align, Bitmap, Painter, TextStyle};
use skew_core::color::{rgb, Color, Palette};
use skew_core::design::Design;
use skew_core::kinds::Kind as Apps;
use skew_core::{rect, Rect};
use std::rc::Rc;

pub mod g {
    //! Glyphs of Segoe Fluent Icons.
    pub const SETTINGS: char = '\u{E713}';
    pub const SEARCH: char = '\u{E721}';
    pub const REFRESH: char = '\u{E72C}';
    pub const WIFI: [char; 5] = ['\u{EB5E}', '\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'];
    pub const ETHERNET: char = '\u{E839}';
    pub const OFFLINE: char = '\u{F384}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const VOLUME: [char; 4] = ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'];
    pub const MUTE: char = '\u{E74F}';
    pub const POWER: char = '\u{E7E8}';
    pub const LOCK: char = '\u{E72E}';
    pub const MOON: char = '\u{E708}';
    pub const RESTART: char = '\u{E777}';
    pub const SIGN_OUT: char = '\u{F3B1}';
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{F8AE}';
    pub const NEXT: char = '\u{F8AD}';
    pub const PREV: char = '\u{F8AC}';
    pub const MUSIC: char = '\u{EC4F}';
    pub const BELL: char = '\u{EA8F}';
    pub const CALENDAR: char = '\u{E787}';
    pub const ADD: char = '\u{E710}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const DELETE: char = '\u{E74D}';
    pub const PIN: char = '\u{E718}';
    pub const UNPIN: char = '\u{E77A}';
    pub const CLOSE: char = '\u{E711}';
    pub const CHECK: char = '\u{E73E}';
    pub const RIGHT: char = '\u{E76C}';
    pub const LEFT: char = '\u{E76B}';
    pub const DOWN: char = '\u{E70D}';
    pub const UP: char = '\u{E70E}';
    pub const BACK: char = '\u{E72B}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const CUT: char = '\u{E8C6}';
    pub const BROOM: char = '\u{EA99}';
    pub const FILE: char = '\u{E8A5}';
    pub const GLOBE: char = '\u{E774}';
    pub const CALC: char = '\u{E8EF}';
    pub const COPY: char = '\u{E8C8}';
    pub const PASTE: char = '\u{E77F}';
    pub const CAMERA: char = '\u{E722}';
    pub const MIC: char = '\u{E720}';
    pub const SUN: char = '\u{E706}';
    pub const NIGHT: char = '\u{F08C}';
    pub const TIMER: char = '\u{E916}';
    pub const CLOCK: char = '\u{E823}';
    pub const CPU: char = '\u{E950}';
    pub const MEMORY: char = '\u{EEA0}';
    pub const DISK: char = '\u{EDA2}';
    pub const NETWORK: char = '\u{E968}';
    pub const HEADPHONES: char = '\u{E7F6}';
    pub const SPEAKER: char = '\u{E7F5}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const PERSON: char = '\u{E77B}';
    pub const BRUSH: char = '\u{E771}';
    pub const APPS: char = '\u{E71D}';
    pub const INFO: char = '\u{E946}';
    pub const LINK: char = '\u{E71B}';
    pub const SHIELD: char = '\u{EA18}';
    pub const PICTURE: char = '\u{E8B9}';
    pub const TEXT: char = '\u{E8D2}';
    pub const MORE: char = '\u{E712}';
    pub const LEAF: char = '\u{EC0A}';
    pub const SPEED: char = '\u{EC4A}';
    pub const CODE: char = '\u{E943}';
    pub const HOME: char = '\u{E80F}';
    pub const EYE: char = '\u{E890}';
    pub const HIDE: char = '\u{ED1A}';
    pub const WINDOW: char = '\u{E8A7}';
    pub const FOCUS: char = '\u{F272}';
    pub const TODO: char = '\u{E9D5}';
    pub const STASH: char = '\u{F0E3}';
    pub const BOLT: char = '\u{E945}';
    pub const SCREEN: char = '\u{E7F4}';
    pub const PLACE: char = '\u{E707}';
    pub const CAST: char = '\u{EC15}';
    pub const PICKER: char = '\u{EF3C}';
    pub const ACCESS: char = '\u{E776}';
    pub const EDIT: char = '\u{E70F}';
    pub const KEY: char = '\u{E8D7}';
    pub const TOUCHPAD: char = '\u{EFA5}';
    pub const STORE: char = '\u{E719}';
    pub const WARN: char = '\u{E7BA}';
    pub const STOP: char = '\u{E71A}';
    pub const BATTERY: [char; 11] = ['\u{E850}', '\u{E851}', '\u{E852}', '\u{E853}', '\u{E854}', '\u{E855}', '\u{E856}', '\u{E857}', '\u{E858}', '\u{E859}', '\u{E83F}'];
    pub const CHARGING: [char; 11] = ['\u{E85A}', '\u{E85B}', '\u{E85C}', '\u{E85D}', '\u{E85E}', '\u{E85F}', '\u{E860}', '\u{E861}', '\u{E862}', '\u{E83E}', '\u{EA93}'];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Toggle(bool),
    Radio(bool),
    Slider,
    Field,
}

#[derive(Clone)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    /// Right click.
    pub alt: Act,
    /// For screen readers.
    pub label: String,
    /// What it shows at the moment, also for them; may change while the button is held.
    pub detail: String,
    pub role: Role,
    /// Corner radius of the hover highlight; `None`: no highlight.
    pub glow: Option<f32>,
    /// A slider's value.
    pub value: f32,
    /// Shown in a bubble while hovering.
    pub tip: Option<String>,
    /// Can be dragged along the bar.
    pub drag: Option<String>,
    /// Something of the stash that can be dragged into other programs.
    pub take: Option<u64>,
    /// The sprite that gives way when this is pressed.
    pub pic: Option<String>,
}

/// A picture that keeps its identity between redraws, so it can glide to its new place.
#[derive(Clone)]
pub struct Sprite {
    pub key: String,
    pub r: Rect,
    pub draw: Drawn,
    /// Grows when the pointer comes near.
    pub magnify: bool,
}
#[derive(Clone)]
pub enum Drawn {
    Icon(Rc<Bitmap>, f32),
    /// Name to take a letter from while there is no icon.
    Letter(String),
    Dot(Color),
    /// The place of a live picture: how round it is, and how thick its outline; 0 for a filled one.
    Plate(Color, f32, f32),
    /// An app in a theme that gives all of them the same make.
    Tile(Tile),
    /// One line of text, as high as it.
    Words(String, Color),
    /// The mark of Start.
    Mark,
}
impl PartialEq for Drawn {
    fn eq(&self, o: &Self) -> bool {
        match (self, o) {
            (Drawn::Icon(a, x), Drawn::Icon(b, y)) => Rc::ptr_eq(a, b) && x == y,
            (Drawn::Letter(a), Drawn::Letter(b)) => a == b,
            (Drawn::Dot(a), Drawn::Dot(b)) => a == b,
            (Drawn::Plate(a, x, l), Drawn::Plate(b, y, m)) => a == b && x == y && l == m,
            (Drawn::Tile(a), Drawn::Tile(b)) => a == b,
            (Drawn::Words(a, c), Drawn::Words(b, d)) => a == b && c == d,
            (Drawn::Mark, Drawn::Mark) => true,
            _ => false,
        }
    }
}

/// What an app looks like in the themes: a sign, and a plate under it or none.
#[derive(Clone)]
pub struct Tile {
    pub sign: Sign,
    pub plate: Plate,
    pub ink: Color,
}
#[derive(Clone)]
pub enum Sign {
    Kind(char),
    /// The app's own picture, in colour or made into a sign. How strong it is drawn.
    Picture(Rc<Bitmap>, f32),
    Letter(String),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Plate {
    None,
    /// Clear glass with light on its edge.
    Glass,
    /// From the upper colour to the lower one.
    Two(Color, Color),
}
impl PartialEq for Tile {
    fn eq(&self, o: &Self) -> bool {
        self.plate == o.plate
            && self.ink == o.ink
            && match (&self.sign, &o.sign) {
                (Sign::Kind(a), Sign::Kind(b)) => a == b,
                (Sign::Picture(a, x), Sign::Picture(b, y)) => Rc::ptr_eq(a, b) && x == y,
                (Sign::Letter(a), Sign::Letter(b)) => a == b,
                _ => false,
            }
    }
}
/// How an app stands out among others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// In a list of many.
    Plain,
    /// In the dock: the app in front, one that runs, and one that does not.
    Front,
    Open,
    Shut,
}
/// How an app is drawn in this theme. `None` in Classic, where every app has its own picture.
pub fn tile(st: &State, id: &str, tone: Tone) -> Option<Tile> {
    let c = &st.pal;
    let design = c.design;
    if design.classic() {
        return None;
    }
    // A picture the person chose is drawn as it is.
    let chosen = st.cfg.bar.icons.get(id);
    let name = st.app_name(id);
    let kind = Apps::of(id, &name).filter(|_| chosen.is_none());
    let own = || st.icon(chosen.map_or(id, |s| s.as_str()));
    let letter = || Sign::Letter(name.chars().next().unwrap_or('?').to_uppercase().collect());
    let signed = |dark: bool, strong: f32| match kind {
        Some(k) => Sign::Kind(k.sign()),
        None if chosen.is_some() => own().map_or_else(letter, |b| Sign::Picture(b, strong)),
        None => st.shape(id, dark).map_or_else(letter, |b| Sign::Picture(b, strong)),
    };
    Some(match design {
        Design::Graphite => {
            let (ink, strong) = match tone {
                Tone::Front => (c.on_accent, 1.0),
                Tone::Open => (c.text, 1.0),
                Tone::Shut => (c.faint, 0.48),
                Tone::Plain => (c.text, 0.95),
            };
            Tile { sign: signed(tone == Tone::Front, strong), plate: if tone == Tone::Plain { Plate::Two(c.track, c.card) } else { Plate::None }, ink }
        }
        Design::Clear if tone == Tone::Front => Tile { sign: signed(true, 1.0), plate: Plate::Two(Color::WHITE, rgb(0xdbe6ff)), ink: c.on_accent },
        Design::Clear => Tile { sign: signed(false, 1.0), plate: Plate::Glass, ink: Color::WHITE },
        _ => match kind {
            Some(k) if design == Design::Daylight => {
                let (top, low) = k.colours();
                Tile { sign: Sign::Kind(k.sign()), plate: Plate::Two(rgb(top), rgb(low)), ink: Color::WHITE }
            }
            Some(k) => kind_tile(c, k),
            _ => Tile { sign: own().map_or_else(letter, |b| Sign::Picture(b, 1.0)), plate: Plate::Two(c.raised, c.well), ink: c.text },
        },
    })
}
/// One of Skew's own parts, which are no apps of their own.
pub fn kind_tile(c: &Palette, k: Apps) -> Tile {
    let (plate, ink) = match c.design {
        Design::Clear => (Plate::Glass, Color::WHITE),
        Design::Daylight => (Plate::Two(rgb(k.colours().0), rgb(k.colours().1)), Color::WHITE),
        Design::Cove => {
            let flat = rgb(k.colours().0).mix(rgb(k.colours().1), 0.6);
            (Plate::Two(flat, flat), Color::WHITE)
        }
        _ => (Plate::Two(c.track, c.card), c.text),
    };
    Tile { sign: Sign::Kind(k.sign()), plate, ink }
}
pub fn draw_tile(p: &Painter, t: &Tile, r: Rect) {
    let r = p.crisp(r);
    let share = match t.plate {
        Plate::None => 1.0,
        Plate::Glass => {
            let w = Color::WHITE;
            p.plate(r, &[(0.0, w.alpha(0.34)), (1.0, w.alpha(0.10))]);
            p.plate_line(r, 1.0, &[(0.0, w.alpha(0.46)), (0.5, w.alpha(0.08)), (1.0, w.alpha(0.16))]);
            0.52
        }
        Plate::Two(a, b) => {
            p.plate(r, &[(0.0, a), (1.0, b)]);
            if a.contrast(b) > 1.3 && b.luminance() > 0.01 {
                p.plate_line(r, 1.0, &[(0.0, Color::WHITE.alpha(0.42)), (0.4, Color::WHITE.alpha(0.0)), (1.0, Color::BLACK.alpha(0.06))]);
            }
            0.54
        }
    };
    match &t.sign {
        Sign::Kind(g) => p.icon(*g, r, r.h * share, t.ink),
        Sign::Picture(b, strong) => {
            let s = r.h * if share < 1.0 { share + 0.08 } else { 1.0 };
            p.image_fit(b, r.center(s, s), *strong)
        }
        Sign::Letter(l) => p.text(l, r, Ui::style(r.h * if share < 1.0 { 0.5 } else { 0.8 }, 600, t.ink, Align::Center)),
    }
}

/// Everything a view declares besides what it paints.
#[derive(Default, Clone)]
pub struct Out {
    pub spots: Vec<Spot>,
    /// Where the scrolled part goes and how tall it is.
    pub body: Option<(Rect, f32)>,
    pub caret: Option<Rect>,
    /// The selection frame; it glides between places.
    pub ring: Option<(Rect, f32)>,
    pub sprites: Vec<Sprite>,
    pub wave: Option<(Rect, Color)>,
    pub ripple: Option<skew_compose::Rippled>,
    pub thumbs: Vec<(isize, Rect)>,
    /// They fill their places, whose corners are this round.
    pub round: Option<f32>,
    /// Text too long for its place: it scrolls by.
    pub marquee: Option<(Rect, String, TextStyle)>,
    /// The picture of the touchpad that fingers show on.
    pub pad: Option<Rect>,
    /// Text fields: where the text starts, how wide it is, its size.
    pub edits: Vec<(Field, Rect, f32)>,
}

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub st: &'a State,
    pub c: Palette,
    pub out: Out,
    pub ctx: Ctx,
}

/// What depends on the screen the view is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ctx {
    /// How many app buttons fit in the bar.
    pub apps: usize,
    pub monitor: isize,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Normal,
    Quiet,
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, st: &'a State, ctx: Ctx) -> Self {
        Ui { p, st, c: st.pal, out: Out::default(), ctx }
    }
    pub fn style(size: f32, weight: u16, color: Color, align: Align) -> TextStyle {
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
    /// Wrapped text. Returns its height.
    pub fn para(&self, s: &str, r: Rect, size: f32, color: Color) -> f32 {
        let h = self.p.shared().measure(s, size, 400, Some(r.w)).1;
        self.p.text(s, rect(r.x, r.y, r.w, h.min(r.h) + 1.0), TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
        h
    }
    pub fn card(&self, r: Rect) {
        self.p.fill(r, if self.c.design.classic() { 16.0 } else { self.c.design.kit().card }, self.c.card);
    }
    /// Make an area clickable.
    pub fn spot(&mut self, r: Rect, label: &str, glow: f32, act: Act) -> &mut Spot {
        self.out.spots.push(Spot {
            r,
            act,
            alt: Act::None,
            label: label.into(),
            detail: String::new(),
            role: Role::Button,
            glow: Some(glow),
            value: 0.0,
            tip: None,
            drag: None,
            take: None,
            pic: None,
        });
        self.out.spots.last_mut().unwrap()
    }
    pub fn icon_button(&mut self, r: Rect, glyph: char, label: &str, act: Act) -> &mut Spot {
        self.p.icon(glyph, r, 15.0, self.c.dim);
        self.spot(r, label, r.h / 2.0, act)
    }
    pub fn button(&mut self, r: Rect, glyph: Option<char>, label: &str, kind: Kind, act: Act) -> &mut Spot {
        let (bg, fg) = match kind {
            Kind::Primary => (self.c.accent, self.c.on_accent),
            Kind::Normal => (self.c.track, self.c.text),
            Kind::Quiet => (Color::BLACK.alpha(0.0), self.c.dim),
        };
        let q = if self.c.design.classic() { (r.h / 2.0).min(14.0) } else { r.h / 2.0 };
        self.p.fill(r, q, bg);
        match glyph {
            Some(gl) if label.is_empty() => self.p.icon(gl, r, 14.0, fg),
            Some(gl) => {
                let w = self.p.measure(label, 13.0, 600) + 22.0;
                let mut row = r.center(w.min(r.w - 12.0), r.h);
                self.p.icon(gl, row.cut_left(16.0), 14.0, fg);
                row.cut_left(6.0);
                self.text(label, row, 13.0, 600, fg);
            }
            None => self.center(label, r.inset(8.0, 0.0), 13.0, 600, fg),
        }
        self.spot(r, label, q, act)
    }
    /// The whole row is interactive. Padding positions only the switch itself.
    pub fn toggle(&mut self, r: Rect, pad: f32, radius: f32, on: bool, label: &str, act: Act) {
        self.draw_toggle(r, pad, on);
        self.spot(r, label, radius, act).role = Role::Toggle(on);
    }
    fn draw_toggle(&self, r: Rect, pad: f32, on: bool) {
        let t = self.p.crisp(rect(r.right() - pad - 42.0, r.cy() - 12.0, 42.0, 24.0));
        self.p.fill(t, 12.0, if on { self.c.accent } else { self.c.track });
        let x = if on { t.right() - 12.0 } else { t.x + 12.0 };
        self.p.circle(x, t.cy(), 8.5, if on { self.c.on_accent } else { self.c.dim });
    }
    /// A thick slider with an icon inside.
    pub fn slider(&mut self, r: Rect, value: f32, glyph: Option<char>, label: &str, slide: Slide) {
        let v = value.clamp(0.0, 1.0);
        let q = r.h / 2.0;
        self.p.fill(r, q, self.c.track);
        let fill = rect(r.x, r.y, (r.h + (r.w - r.h) * v).max(r.h), r.h);
        self.p.fill(fill, q, self.c.accent);
        if let Some(gl) = glyph {
            self.p.icon(gl, rect(r.x, r.y, r.h, r.h), (r.h * 0.44).min(if self.c.design.classic() { 17.0 } else { 20.0 }), self.c.on_accent);
        }
        if !self.c.design.classic() && r.h > 30.0 && r.w > 160.0 {
            // The number lies on the filled part as soon as that reaches it.
            let ink = if fill.right() > r.right() - 24.0 { self.c.on_accent } else { self.c.dim };
            self.right(&format!("{:.0}", v * 100.0), r.inset(16.0, 0.0), 13.0, 500, ink);
        }
        let s = self.spot(r, label, q, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
    pub fn segments(&mut self, r: Rect, items: &[(String, bool, Act)]) {
        // Round at the ends in the themes, and in the theme's strongest colour.
        let themed = !self.c.design.classic();
        let (out, q) = if themed { (r.h / 2.0, r.h / 2.0 - 3.0) } else { (12.0, 9.5) };
        let (front, ink) = if themed { (self.c.accent, self.c.on_accent) } else { (self.c.raised, self.c.text) };
        self.p.fill(r, out, self.c.well);
        let cells = r.inset(3.0, 3.0).columns(items.len(), 3.0);
        for ((label, on, act), cell) in items.iter().zip(cells) {
            if *on {
                self.p.fill(cell, q, front);
            }
            self.center(label, cell.inset(4.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { ink } else { self.c.dim });
            let s = self.spot(cell, label, q, act.clone());
            s.role = Role::Radio(*on);
        }
    }
    pub fn field(&mut self, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        let on = self.st.field == Some(f);
        self.p.fill(r, (r.h / 2.0).min(24.0), if on { self.c.raised } else { self.c.well });
        self.inside(r.inset(14.0, 0.0), r, f, placeholder, glyph, size);
    }
    fn inside(&mut self, mut a: Rect, r: Rect, f: Field, placeholder: &str, glyph: Option<char>, size: f32) {
        if let Some(gl) = glyph {
            self.p.icon(gl, a.cut_left(18.0), 15.0, self.c.dim);
            a.cut_left(8.0);
        }
        let s = self.spot(r, placeholder, 14.0, Act::Field(f));
        s.role = Role::Field;
        s.glow = None;
        self.edit(a, f, placeholder, size);
    }
    /// The text of a field, its selection, inline IME composition and caret.
    pub fn edit(&mut self, a: Rect, f: Field, placeholder: &str, size: f32) {
        let empty = Default::default();
        let t = self.st.drafts.get(&f).unwrap_or(&empty);
        let on = self.st.field == Some(f);
        let secret = f == Field::WifiPassword;
        let mask = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = mask(if on { t.display_text() } else { t.text.clone() });
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.faint);
        }
        let x = |at: usize| {
            let prefix: String = shown.chars().take(at).collect();
            self.p.measure(&prefix, size, 400)
        };
        let caret = x(if on { t.display_caret() } else { t.caret });
        let preedit = on.then(|| t.preedit_range()).flatten().map(|(l, r)| (x(l), x(r)));
        let marked = if preedit.is_some() {
            None
        } else {
            let m = t.selection();
            (m.0 != m.1).then(|| (x(m.0), x(m.1)))
        };
        // Keep the caret in view.
        let shift = (caret - a.w + 4.0).max(0.0);
        self.out.edits.push((f, rect(a.x - shift, a.y, a.w + shift, a.h), size));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked.filter(|_| on) {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.75, r - l, size * 1.5), 4.0, self.c.accent.alpha(0.35));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 1000.0, a.h), size, 400, self.c.text);
        }
        if let Some((l, r)) = preedit {
            let y = a.cy() + size * 0.65;
            self.p.fill(rect(a.x + l - shift, y, (r - l).max(2.0), 1.5), 0.75, self.c.accent.alpha(0.85));
        }
        self.p.unclip();
        if on {
            self.out.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.6, size * 1.4));
        }
    }
    /// Draw an app or file picture, or its first letter until it arrives.
    pub fn picture(&self, i: &IconRef, r: Rect) {
        // Out of sight there is no need to load anything either.
        if !self.p.sees(r) {
            return;
        }
        match i {
            IconRef::Glyph(gl) => self.p.icon(*gl, r, r.h * 0.56, self.c.text),
            IconRef::App(k) if !self.c.design.classic() => {
                if let Some(t) = tile(self.st, k, Tone::Plain) {
                    draw_tile(self.p, &t, r);
                }
            }
            IconRef::App(k) | IconRef::File(k) => match self.st.icon(k) {
                Some(b) => self.p.image_fit(&b, r, 1.0),
                None => letter(self.p, &self.c, &self.st.app_name(k), r),
            },
        }
    }
    /// Who a notification is from: their picture with the app in the corner, or just the app.
    pub fn sender(&self, n: &skew_platform::notify::Note, r: Rect) {
        let app = if n.aumid.is_empty() { IconRef::Glyph(g::BELL) } else { IconRef::App(self.st.sender(n)) };
        match n.face.as_ref().filter(|_| self.p.sees(r)).and_then(|f| Some((self.st.icon(&format!("{}{}", crate::icons::FACE, f.path))?, f.round))) {
            Some((b, round)) => {
                self.p.image(&b, r, if round { r.h / 2.0 } else { r.h * 0.26 }, 1.0);
                if !n.aumid.is_empty() {
                    let s = (r.h * 0.5).round();
                    self.picture(&app, rect(r.right() - s + 3.0, r.bottom() - s + 3.0, s, s));
                }
            }
            None => self.picture(&app, r),
        }
    }
    /// The picture of the profile, or the first letter of the name.
    pub fn me(&self, r: Rect) {
        let q = r.h * if self.c.design == Design::Cove { 0.5 } else { 0.3 };
        match self.st.picture() {
            Some(b) => self.p.image(&b, r, q, 1.0),
            None => {
                self.p.fill(r, q, self.c.accent);
                let initial: String = self.st.name().chars().next().unwrap_or('S').to_uppercase().collect();
                self.center(&initial, r, r.h * 0.45, 600, self.c.on_accent);
            }
        }
    }
    pub fn empty(&self, r: Rect, glyph: char, title: &str, sub: &str) {
        let a = r.center(r.w - 40.0, 78.0);
        self.p.icon(glyph, rect(a.x, a.y, a.w, 26.0), 22.0, self.c.faint);
        self.center(title, rect(a.x, a.y + 32.0, a.w, 20.0), 13.0, 600, self.c.dim);
        self.center(sub, rect(a.x, a.y + 52.0, a.w, 18.0), 12.0, 400, self.c.faint);
    }
}

pub fn letter(p: &Painter, c: &Palette, name: &str, r: Rect) {
    p.fill(r, r.h * 0.26, c.track);
    let l: String = name.chars().next().unwrap_or('?').to_uppercase().collect();
    p.text(&l, r, Ui::style(r.h * 0.5, 600, c.dim, Align::Center));
}

pub fn draw_sprite(p: &Painter, c: &Palette, d: &Drawn, r: Rect) {
    match d {
        Drawn::Icon(b, o) => p.image_fit(b, r, *o),
        Drawn::Letter(n) => letter(p, c, n, r),
        Drawn::Dot(col) => p.fill(r, r.h / 2.0, *col),
        Drawn::Plate(col, q, line) if *line > 0.0 => p.stroke(r.inset(line / 2.0, line / 2.0), q - line / 2.0, *line, *col),
        Drawn::Plate(col, q, _) => p.fill(r, *q, *col),
        Drawn::Tile(t) => draw_tile(p, t, r),
        Drawn::Words(s, col) => p.text(s, r, Ui::style(13.5, 600, *col, Align::Left)),
        Drawn::Mark if !c.design.classic() => theme_mark(p, c, r),
        Drawn::Mark => mark(p, c, r.center(r.h * 0.94, r.h * 0.94)),
    }
}

/// What opens Start in the themes.
fn theme_mark(p: &Painter, c: &Palette, r: Rect) {
    let (x, y, k) = (r.cx(), r.cy(), r.h);
    match c.design {
        // Three drops and a paler one.
        Design::Clear => {
            for (dx, dy, q, a) in [(-0.17, -0.15, 0.23, 1.0), (0.25, -0.21, 0.16, 1.0), (-0.21, 0.27, 0.14, 1.0), (0.20, 0.22, 0.21, 0.55)] {
                p.circle(x + dx * k, y + dy * k, q * k, Color::WHITE.alpha(a));
            }
        }
        Design::Daylight => {
            p.circle(x, y, k / 2.0, c.accent);
            p.circle(x, y, k / 6.0, c.on_accent);
        }
        Design::Cove => {
            p.circle(x, y, k / 2.0, c.accent);
            p.circle(x, y, k * 0.2, c.on_accent);
        }
        _ => p.circle(x, y, k / 2.0, c.text),
    }
}

/// What the mark of a theme turns into under the pointer. Most of them are round, so nobody would see them turn.
pub fn lively_mark(p: &Painter, c: &Palette, r: Rect) {
    match c.design {
        Design::Classic | Design::Clear => draw_sprite(p, c, &Drawn::Mark, r),
        Design::Graphite => p.swirl(r, c.text, c.text),
        _ => {
            p.circle(r.cx(), r.cy(), r.h / 2.0, c.accent);
            p.swirl(r.center(r.h * 0.66, r.h * 0.66), c.on_accent, c.on_accent);
        }
    }
}

/// The mark of Skew: three blades around the middle.
pub fn mark(p: &Painter, c: &Palette, r: Rect) {
    p.swirl(r, c.accent, c.text);
}

/// `1,5 GB` style, short.
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, u) = match n {
        n if n >= 1e12 => (n / 1099511627776.0, "TB"),
        n if n >= 1e9 => (n / 1073741824.0, "GB"),
        n if n >= 1e6 => (n / 1048576.0, "MB"),
        _ => (n / 1024.0, "KB"),
    };
    let s = if v >= 100.0 || u == "KB" { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{} {}", if skew_core::i18n::decimal_comma() { s.replace('.', ",") } else { s }, skew_core::i18n::tr(u))
}
