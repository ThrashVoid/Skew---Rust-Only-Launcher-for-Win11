//! How each widget looks. Nothing here moves by itself: a widget is painted when what it shows has changed.
use skew_compose::{Align, Bitmap, Painter, TextStyle};
use skew_core::color::{Color, Palette};
use skew_core::date::{clock, minutes, Date};
use skew_core::desktop::Kind;
use skew_core::feeds::{Sky, Weather};
use skew_core::i18n::{self, tr};
use skew_core::store::Todo;
use skew_core::{rect, Rect};
use skew_platform::media::Track;
use skew_platform::power::Battery;
use skew_platform::stats::Stats;
use std::rc::Rc;

/// How far a plate leans, as a share of its height; the dock leans as well.
const LEAN: f32 = 0.05;

/// All that a widget can know.
#[derive(Default)]
pub struct Facts {
    /// Seconds on the clock of the user.
    pub now: i64,
    pub h24: bool,
    pub monday: bool,
    pub fahrenheit: bool,
    pub town: String,
    pub weather: Option<Weather>,
    pub track: Option<Track>,
    pub cover: Option<Rc<Bitmap>>,
    pub todos: Vec<Todo>,
    pub battery: Option<Battery>,
    pub stats: Stats,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tap {
    Previous,
    Toggle,
    Next,
}

struct Pen<'a, 'p> {
    p: &'a mut Painter<'p>,
    c: Palette,
    /// It lies on the bare wallpaper, where letters need a shadow to stand out.
    bare: bool,
}
impl Pen<'_, '_> {
    fn put(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        let t = |color| TextStyle { size, weight, align, color, wrap: false };
        if self.bare {
            let k = if self.c.dark { Color::BLACK } else { Color::WHITE };
            for (d, a) in [(size * 0.045 + 0.8, 0.13), (size * 0.02 + 0.5, 0.20)] {
                self.p.text(s, r.offset(0.0, d), t(k.alpha(a)));
            }
        }
        self.p.text(s, r, t(color));
    }
    fn left(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.put(s, r, size, weight, color, Align::Left);
    }
    fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.put(s, r, size, weight, color, Align::Center);
    }
    fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.put(s, r, size, weight, color, Align::Right);
    }
    /// A leaning mark in the accent colour.
    fn mark(&self, x: f32, cy: f32, h: f32) {
        self.p.slant(rect(x, cy - h / 2.0, h * 0.34 + 4.0, h), 0.34, 1.5, self.c.accent);
    }
    /// A leaning bar that is filled up to a share.
    fn bar(&self, r: Rect, share: f32, col: Color) {
        self.p.slant(r, 0.5, 2.0, self.c.track);
        let w = (r.w * share.clamp(0.0, 1.0)).max(r.h);
        self.p.slant(rect(r.x, r.y, w, r.h), 0.5, 2.0, col);
    }
}

/// Draw one, and say what in it can be clicked.
pub fn draw(p: &mut Painter, kind: Kind, plate: bool, c: Palette, f: &Facts) -> Vec<(Rect, Tap)> {
    let whole = p.area();
    if plate {
        p.slant(whole.inset(0.5, 0.5), LEAN, 20.0, c.tint.0);
        p.slant_line(whole.inset(0.5, 0.5), LEAN, 20.0, 1.0, c.rim.alpha(c.rim.a * 0.6));
    }
    let a = if plate { whole.inset(20.0 + whole.h * LEAN, 18.0) } else { whole.inset(8.0, 6.0) };
    let pen = Pen { p, c, bare: !plate };
    match kind {
        Kind::Clock => time(&pen, a, f),
        Kind::Dial => dial(&pen, a, f),
        Kind::Dots => dots(&pen, a, f),
        Kind::Calendar => calendar(&pen, a, f),
        Kind::Weather => weather(&pen, a, f),
        Kind::Music => return music(&pen, a, f),
        Kind::Todo => todo(&pen, a, f),
        Kind::Year => year(&pen, a, f),
        Kind::Battery => battery(&pen, a, f),
        Kind::System => system(&pen, a, f),
    }
    vec![]
}

fn time(p: &Pen, mut a: Rect, f: &Facts) {
    let foot = a.cut_bottom(34.0);
    let t = clock(minutes(f.now), f.h24);
    // Morning and afternoon stay small.
    let (big, small) = t.split_once(' ').unwrap_or((&t, ""));
    let w = p.p.measure(big, 108.0, 600);
    let sw = if small.is_empty() { 0.0 } else { p.p.measure(small, 22.0, 600) + 10.0 };
    let x = a.cx() - (w + sw) / 2.0;
    p.left(big, rect(x, a.y, w + 4.0, a.h), 108.0, 600, p.c.text);
    if sw > 0.0 {
        p.left(small, rect(x + w + 10.0, a.bottom() - 48.0, sw, 28.0), 22.0, 600, p.c.dim);
    }
    let d = i18n::capital(&i18n::long_date(Date::of(f.now)));
    let dw = p.p.measure(&d, 18.0, 500);
    p.mark(foot.cx() - dw / 2.0 - 20.0, foot.cy(), 15.0);
    p.center(&d, foot, 18.0, 500, p.c.text);
}

/// The minutes run around the outside and the hours inside, each with a bright head.
fn dial(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0 - 8.0);
    let head = |share: f32, r: f32, size: f32, col: Color| {
        let (s, c) = (share * std::f32::consts::TAU).sin_cos();
        p.p.circle(x + r * s, y - r * c, size, col);
    };
    p.p.circle(x, y, r + 7.0, if p.c.dark { Color::BLACK.alpha(0.26) } else { Color::WHITE.alpha(0.42) });
    for i in 0..60 {
        head(i as f32 / 60.0, r - 1.0, if i % 5 == 0 { 1.9 } else { 0.9 }, if i % 5 == 0 { p.c.dim } else { p.c.faint });
    }
    let (minute, hour) = ((m % 60) as f32 / 60.0, (m % 720) as f32 / 720.0);
    p.p.arc(x, y, r - 1.0, 4.0, 0.0, minute, p.c.text);
    head(minute, r - 1.0, 5.5, p.c.text);
    p.p.arc(x, y, r - 17.0, 9.0, 0.0, 1.0, p.c.track);
    p.p.arc(x, y, r - 17.0, 9.0, 0.0, hour, p.c.accent);
    head(hour, r - 17.0, 2.6, p.c.on_accent);
    let d = Date::of(f.now);
    p.center(&d.d.to_string(), rect(x - 50.0, y - 31.0, 100.0, 50.0), 42.0, 600, p.c.text);
    p.center(&i18n::capital(i18n::weekday_short(d.weekday())), rect(x - 50.0, y + 14.0, 100.0, 20.0), 14.0, 500, p.c.dim);
}

/// Our own digits, five dots wide and seven high; one row to a number, the left dot in the highest bit.
const DIGITS: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 6, 8, 16, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [18, 18, 18, 31, 2, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [14, 16, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 4, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 1, 14],
];
fn dots(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let h = if f.h24 { m / 60 } else { (m / 60 + 11) % 12 + 1 };
    let digits = [h / 10, h % 10, m % 60 / 10, m % 10];
    // Four digits, a gap after each, and the two dots in the middle.
    let step = (a.w / 26.0).min(a.h / 7.0);
    let (x0, y0) = (a.cx() - step * 12.5, a.cy() - step * 3.0);
    for (i, d) in digits.iter().enumerate() {
        let left = [0.0, 6.0, 14.0, 20.0][i];
        for (r, row) in DIGITS[*d as usize].iter().enumerate() {
            for c in 0..5 {
                let on = row >> (4 - c) & 1 == 1 && !(i == 0 && *d == 0 && !f.h24);
                let (x, y) = (x0 + (left + c as f32) * step, y0 + r as f32 * step);
                p.p.circle(x, y, step * if on { 0.40 } else { 0.16 }, if on { p.c.text } else { p.c.faint });
            }
        }
    }
    for r in [2.0, 4.0] {
        p.p.circle(x0 + 12.0 * step, y0 + r * step, step * 0.40, p.c.accent);
    }
}

fn calendar(p: &Pen, mut a: Rect, f: &Facts) {
    let today = Date::of(f.now);
    let mut top = a.cut_top(28.0);
    p.mark(top.x, top.cy(), 14.0);
    top.cut_left(18.0);
    p.left(&i18n::capital(&i18n::month_year(today)), top, 16.0, 600, p.c.text);
    let names = a.cut_top(26.0).columns(7, 0.0);
    let first = Date::new(today.y, today.m, 1).week_start(f.monday);
    for (i, r) in names.iter().enumerate() {
        p.center(i18n::weekday_short(first.add(i as i64).weekday()), *r, 11.5, 500, p.c.faint);
    }
    let last = Date::new(today.y, today.m, today.month_len());
    let weeks = (last.week_start(f.monday).days() - first.days()) / 7 + 1;
    let h = a.h / weeks as f32;
    for w in 0..weeks {
        for (i, r) in rect(a.x, a.y + w as f32 * h, a.w, h).columns(7, 0.0).into_iter().enumerate() {
            let d = first.add(w * 7 + i as i64);
            if d.m != today.m {
                continue;
            }
            let on = d == today;
            if on {
                p.p.slant(r.center(32.0, 24.0), 0.24, 6.0, p.c.accent);
            }
            let ink = if on {
                p.c.on_accent
            } else if d.weekday() >= 5 {
                p.c.dim
            } else {
                p.c.text
            };
            p.center(&d.d.to_string(), r, 13.0, if on { 700 } else { 500 }, ink);
        }
    }
}

fn sky(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
fn weather(p: &Pen, mut a: Rect, f: &Facts) {
    let Some(w) = &f.weather else {
        let t = if f.town.is_empty() { tr("Choose a town in the settings of Skew") } else { tr("No weather right now") };
        p.p.text(t, a, TextStyle { size: 14.0, weight: 500, align: Align::Center, color: p.c.dim, wrap: true });
        return;
    };
    let deg = |t: f32| format!("{:.0}°", if f.fahrenheit { t * 1.8 + 32.0 } else { t });
    let foot = a.cut_bottom(62.0);
    let icon = a.cut_right(64.0);
    p.center(sky(w.sky, w.day), icon, 44.0, 400, p.c.text);
    let line = a.cut_bottom(20.0);
    p.left(&f.town, line, 13.5, 500, p.c.dim);
    p.left(&deg(w.temp), a, 46.0, 600, p.c.text);
    for (r, d) in foot.inset(0.0, 4.0).columns(5, 6.0).into_iter().zip(w.days.iter().skip(1)) {
        let mut r = r;
        p.center(i18n::weekday_short(d.0.weekday()), r.cut_top(16.0), 11.0, 500, p.c.faint);
        p.center(sky(d.3, true), r.cut_top(20.0), 14.0, 400, p.c.text);
        p.center(&deg(d.2), r, 12.0, 600, p.c.text);
    }
}

fn music(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let art = a.cut_left(a.h);
    a.cut_left(18.0);
    let Some(t) = &f.track else {
        p.p.fill(art, 12.0, p.c.track);
        p.p.icon('\u{E8D6}', art, 26.0, p.c.faint);
        p.left(tr("Nothing is playing"), a, 14.0, 500, p.c.dim);
        return vec![];
    };
    match &f.cover {
        Some(b) => p.p.image(b, art, 12.0, 1.0),
        None => {
            p.p.fill(art, 12.0, p.c.track);
            p.p.icon('\u{E8D6}', art, 26.0, p.c.dim);
        }
    }
    let mut keys = a.cut_bottom(36.0);
    let artist = a.cut_bottom(22.0);
    p.left(&t.title, rect(a.x, a.bottom() - 26.0, a.w, 26.0), 16.0, 600, p.c.text);
    p.left(&t.artist, artist, 13.0, 500, p.c.dim);
    let mut out = vec![];
    for (glyph, tap, on) in [('\u{E892}', Tap::Previous, t.can_prev), (if t.playing { '\u{E769}' } else { '\u{E768}' }, Tap::Toggle, true), ('\u{E893}', Tap::Next, t.can_next)] {
        let r = keys.cut_left(34.0);
        keys.cut_left(6.0);
        p.p.icon(glyph, r, 15.0, if on { p.c.text } else { p.c.faint });
        if on {
            out.push((r, tap));
        }
    }
    out
}

fn todo(p: &Pen, mut a: Rect, f: &Facts) {
    let today = Date::of(f.now);
    let list: Vec<_> = f.todos.iter().filter(|t| !t.done || t.day == today).collect();
    let mut top = a.cut_top(28.0);
    p.mark(top.x, top.cy(), 14.0);
    top.cut_left(18.0);
    let left = list.iter().filter(|t| !t.done).count();
    p.right(&left.to_string(), top, 14.0, 600, p.c.dim);
    p.left(tr("To-do"), top, 16.0, 600, p.c.text);
    a.cut_top(4.0);
    if list.is_empty() {
        p.center(tr("Nothing here yet"), a, 13.5, 500, p.c.dim);
    }
    // What is still to be done comes first.
    for t in list.iter().filter(|t| !t.done).chain(list.iter().filter(|t| t.done)).take((a.h / 27.0) as usize) {
        let mut r = a.cut_top(27.0);
        let b = r.cut_left(18.0).center(15.0, 13.0);
        if t.done {
            p.p.slant(b, 0.24, 3.0, p.c.accent.alpha(0.55));
            p.p.icon('\u{E73E}', b, 9.0, p.c.on_accent);
        } else {
            p.p.slant_line(b, 0.24, 3.0, 1.4, p.c.dim);
        }
        r.cut_left(10.0);
        p.left(&t.text, r, 13.5, 500, if t.done { p.c.faint } else { p.c.text });
    }
}

/// Every day of the year is a dot.
fn year(p: &Pen, mut a: Rect, f: &Facts) {
    let today = Date::of(f.now);
    let first = Date::new(today.y, 1, 1).days();
    let (days, gone) = (Date::new(today.y + 1, 1, 1).days() - first, today.days() - first);
    let mut top = a.cut_top(26.0);
    p.mark(top.x, top.cy(), 14.0);
    top.cut_left(18.0);
    p.right(&i18n::percent(gone * 100 / days), top, 14.0, 600, p.c.dim);
    p.left(&today.y.to_string(), top, 16.0, 600, p.c.text);
    a.cut_top(6.0);
    let (cols, step) = (days.div_euclid(7) + 1, (a.w / 53.0).min(a.h / 7.0));
    let x0 = a.x + (a.w - step * cols as f32) / 2.0 + step / 2.0;
    for d in 0..days {
        let (x, y) = (x0 + (d / 7) as f32 * step, a.y + step / 2.0 + (d % 7) as f32 * step);
        let (r, col) = match d.cmp(&gone) {
            std::cmp::Ordering::Less => (0.32, p.c.text),
            std::cmp::Ordering::Equal => (0.52, p.c.accent),
            std::cmp::Ordering::Greater => (0.24, p.c.faint),
        };
        p.p.circle(x, y, step * r, col);
    }
}

fn battery(p: &Pen, a: Rect, f: &Facts) {
    let Some(b) = f.battery else {
        p.center(tr("No battery"), a, 13.5, 500, p.c.dim);
        return;
    };
    let mut a = a.center(a.w, 46.0);
    let col = if b.percent <= 15 && !b.plugged {
        p.c.bad
    } else if b.plugged {
        p.c.good
    } else {
        p.c.accent
    };
    p.bar(a.cut_bottom(12.0), b.percent as f32 / 100.0, col);
    a.cut_bottom(6.0);
    p.left(&i18n::percent(b.percent), a, 20.0, 600, p.c.text);
    if b.plugged {
        p.p.icon('\u{E945}', a.cut_right(20.0), 15.0, p.c.good);
    } else if let Some(m) = b.minutes {
        p.right(&i18n::span(m as i64 * 60), a, 13.0, 500, p.c.dim);
    }
}

fn system(p: &Pen, a: Rect, f: &Facts) {
    let s = &f.stats;
    let part = |used: u64, total: u64| if total == 0 { 0.0 } else { used as f32 / total as f32 };
    let disk = s.disks.first().map_or(0.0, |d| part(d.total - d.free.min(d.total), d.total));
    let rows = [(tr("Processor"), s.cpu), (tr("Memory"), part(s.mem_used, s.mem_total)), (tr("Disk"), disk)];
    let h = a.h / rows.len() as f32;
    for (i, (name, v)) in rows.into_iter().enumerate() {
        let mut r = rect(a.x, a.y + i as f32 * h, a.w, h);
        p.right(&i18n::percent((v * 100.0).round()), r.cut_right(46.0), 13.0, 600, p.c.text);
        p.left(name, r.cut_left(96.0), 13.0, 500, p.c.dim);
        p.bar(r.center(r.w, 8.0), v, if v > 0.9 { p.c.warn } else { p.c.accent });
    }
}
