//! How each widget looks. Nothing here moves by itself: a widget is painted when what it shows has changed.
use crate::far::{self, Machine};
use skew_compose::{Align, Bitmap, Painter, TextStyle};
use skew_core::color::{Color, Palette};
use skew_core::date::{clock, minutes, Date};
use skew_core::desktop::{moon, moons, sun, Kind, Widget};
use skew_core::feeds::{Rate, Sky, Weather};
use skew_core::i18n::{self, tr};
use skew_core::lyrics::{current, Line};
use skew_core::quotes;
use skew_core::store::{OwnEvent, Todo};
use skew_core::zones::cities;
use skew_core::{rect, Rect};
use skew_platform::audio::{Sound, BANDS};
use skew_platform::media::Track;
use skew_platform::power::Battery;
use skew_platform::stats::{Process, Stats};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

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
    /// Each processor core, 0 to 1.
    pub cores: Vec<f32>,
    /// Bytes per second that came in and went out, the newest last.
    pub traffic: VecDeque<(f64, f64)>,
    pub busy: Vec<Process>,
    pub sound: Sound,
    /// How much moves in the music that plays.
    pub levels: [f32; BANDS],
    /// Of the town: north and east.
    pub place: Option<(f64, f64)>,
    pub events: Vec<OwnEvent>,
    /// Programs and seconds of today.
    pub screen: Vec<(String, i64)>,
    pub habits: Habits,
    pub focus: Focus,
    pub photos: HashMap<String, Option<Rc<Bitmap>>>,
    pub github: String,
    pub code: Vec<(Date, u8, u32)>,
    /// How many seconds the clocks of a city are ahead of ours. `None` for one that nobody knows.
    pub cities: HashMap<String, Option<i64>>,
    /// The words of the song that plays.
    pub words: Vec<Line>,
    /// The newest files of a folder.
    pub folders: HashMap<String, Vec<Shown>>,
    pub machine: Machine,
    /// The hour and the minute as words.
    pub spelled: Vec<String>,
    /// What was copied, the newest first. Only kept in memory.
    pub clips: Vec<String>,
    /// Whether Wi-Fi and Bluetooth are on, if there are any.
    pub radios: (Option<bool>, Option<bool>),
    pub dark: bool,
    /// How often another quote was asked for.
    pub another: usize,
    /// Apps to start, by what the widget says.
    pub apps: HashMap<String, Vec<Launch>>,
    /// By what the widget says as well. `None` if they could not be had.
    pub rates: HashMap<String, Option<Vec<Rate>>>,
    /// What to call the user, if that is known.
    pub name: String,
    /// The colours of the wallpaper, and the one that has just been copied.
    pub swatches: Vec<Color>,
    pub taken: Option<usize>,
    pub watch: Watch,
    pub screens: Vec<Display>,
}
/// A stopwatch: what it had counted before, and since when it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Watch {
    pub before: Duration,
    pub since: Option<Instant>,
}
impl Watch {
    pub fn total(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |s| s.elapsed())
    }
}
/// A screen: its size in pixels, how often in a second it shows something new, and how large Windows draws on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub size: (i32, i32),
    pub hertz: u32,
    pub scale: f32,
}
/// The name Windows has for an app, the one people know, and its icon.
pub type Launch = (String, String, Option<Rc<Bitmap>>);
/// A file and its icon.
pub type Shown = (String, Option<Rc<Bitmap>>);
/// The days somebody has done it, as `2027-01-31`, by the name of the habit.
pub type Habits = std::collections::BTreeMap<String, std::collections::BTreeSet<String>>;
/// Work for a while, then rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    /// Seconds.
    pub left: i64,
    pub runs: bool,
    pub rest: bool,
}
impl Focus {
    pub const WORK: i64 = 25 * 60;
    pub const REST: i64 = 5 * 60;
    pub fn total(&self) -> i64 {
        if self.rest {
            Self::REST
        } else {
            Self::WORK
        }
    }
}
impl Default for Focus {
    fn default() -> Self {
        Focus { left: Self::WORK, runs: false, rest: false }
    }
}
/// The days that a habit shows: this week and the one before it.
pub const HABIT: i64 = 14;
/// Points in the picture of the traffic.
pub const TRAFFIC: usize = 40;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tap {
    Previous,
    Toggle,
    Next,
    /// All of it, or one program by its number. How far from the left it was hit is how loud.
    Volume(Option<usize>),
    Mute(Option<usize>),
    Output(usize),
    Focus,
    Again,
    /// So many days ago.
    Done(i64),
    /// A file of the folder, or the folder itself.
    Open(Option<usize>),
    /// Copy that again.
    Copy(usize),
    Switch(Switch),
    /// Another quote.
    Another,
    Launch(usize),
    Search,
    /// Copy a colour of the wallpaper.
    Swatch(usize),
    Watch,
    /// The stopwatch back to nothing.
    Zero,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Switch {
    Wifi,
    Bluetooth,
    Dark,
    Sound,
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
    /// A small mark in the accent colour.
    fn mark(&self, x: f32, cy: f32, h: f32) {
        self.p.fill(rect(x + 2.0, cy - h / 2.0, 4.0, h), 2.0, self.c.accent);
    }
    /// The first line of a card: a mark, a name, and something short at the end.
    fn title(&self, a: &mut Rect, name: &str, end: &str) {
        let mut top = a.cut_top(28.0);
        self.mark(top.x, top.cy(), 14.0);
        top.cut_left(18.0);
        if !end.is_empty() {
            let w = self.p.measure(end, 14.0, 600) + 6.0;
            self.right(end, top.cut_right(w), 14.0, 600, self.c.dim);
            top.cut_right(8.0);
        }
        self.left(name, top, 16.0, 600, self.c.text);
        a.cut_top(4.0);
    }
    /// A few words in the middle, in as many lines as they take.
    fn say(&self, s: &str, a: Rect) {
        self.p.text(s, a, TextStyle { size: 13.5, weight: 500, align: Align::Center, color: self.c.dim, wrap: true });
    }
    /// A bar that is filled up to a share.
    fn bar(&self, r: Rect, share: f32, col: Color) {
        self.p.fill(r, r.h / 2.0, self.c.track);
        let w = (r.w * share.clamp(0.0, 1.0)).max(r.h);
        self.p.fill(rect(r.x, r.y, w, r.h), r.h / 2.0, col);
    }
}

/// Draw one, and say what in it can be clicked.
pub fn draw(p: &mut Painter, w: &Widget, c: Palette, f: &Facts) -> Vec<(Rect, Tap)> {
    let whole = p.area();
    // These have a shape of their own.
    let plate = w.plate && !matches!(w.kind, Kind::Record | Kind::Photo | Kind::Search);
    if plate {
        p.fill(whole.inset(0.5, 0.5), 26.0, c.tint.0);
        p.stroke(whole.inset(0.5, 0.5), 26.0, 1.0, c.rim.alpha(c.rim.a * 0.6));
    }
    let a = if plate { whole.inset(22.0, 18.0) } else { whole.inset(8.0, 6.0) };
    let pen = Pen { p, c, bare: !plate };
    match w.kind {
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
        Kind::Hands => hands(&pen, a, f),
        Kind::Tall => tall(&pen, a, f),
        Kind::Binary => binary(&pen, a, f),
        Kind::Week => week(&pen, a, f),
        Kind::Gone => gone(&pen, a, f),
        Kind::Sky => heaven(&pen, a, f),
        Kind::Hours => hours(&pen, a, f),
        Kind::Record => return record(&pen, whole, f),
        Kind::Levels => levels(&pen, a, f),
        Kind::Volume => return volume(&pen, a, f),
        Kind::Mixer => return mixer(&pen, a, f),
        Kind::Outputs => return outputs(&pen, a, f),
        Kind::Focus => return focus(&pen, a, f),
        Kind::Until => until(&pen, a, f, w),
        Kind::Note => note(&pen, a, w),
        Kind::Habit => return habit(&pen, a, f, w),
        Kind::Rings => rings(&pen, a, f),
        Kind::Cores => cores(&pen, a, f),
        Kind::Network => network(&pen, a, f),
        Kind::Disks => disks(&pen, a, f),
        Kind::Programs => programs(&pen, a, f),
        Kind::Agenda => agenda(&pen, a, f),
        Kind::Screen => screen(&pen, a, f),
        Kind::Photo => photo(&pen, whole, f, w),
        Kind::Code => code(&pen, a, f),
        Kind::Flip => flip(&pen, a, f),
        Kind::World => world(&pen, a, f, w),
        Kind::Lyrics => words(&pen, a, f),
        Kind::Folder => return folder(&pen, a, f, w),
        Kind::Machine => machine(&pen, a, f),
        Kind::Words => spelled(&pen, a, f),
        Kind::Clips => return clips(&pen, a, f),
        Kind::Switches => return switches(&pen, a, f),
        Kind::Quote => return quote(&pen, a, f),
        Kind::Apps => return launcher(&pen, a, f, w),
        Kind::Rates => rates(&pen, a, f, w),
        Kind::Day => day(&pen, a, f),
        Kind::Search => return search(&pen, whole),
        Kind::Colours => return colours(&pen, a, f),
        Kind::Moon => night(&pen, a, f),
        Kind::Charge => charge(&pen, a, f),
        Kind::Stopwatch => return stopwatch(&pen, a, f),
        Kind::Display => display(&pen, a, f),
        Kind::Round => round(&pen, a, f),
        Kind::Date => date(&pen, a, f),
        Kind::Air => air(&pen, a, f),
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
                p.p.fill(r.center(30.0, 24.0), 12.0, p.c.accent);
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
/// `21°`
fn degrees(f: &Facts, t: f32) -> String {
    format!("{:.0}°", if f.fahrenheit { t * 1.8 + 32.0 } else { t })
}
fn weather(p: &Pen, mut a: Rect, f: &Facts) {
    let Some(w) = &f.weather else {
        let t = if f.town.is_empty() { tr("Choose a town in the settings of Skew") } else { tr("No weather right now") };
        p.p.text(t, a, TextStyle { size: 14.0, weight: 500, align: Align::Center, color: p.c.dim, wrap: true });
        return;
    };
    let deg = |t| degrees(f, t);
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
        let b = r.cut_left(18.0).center(15.0, 15.0);
        if t.done {
            p.p.fill(b, 7.5, p.c.accent.alpha(0.55));
            p.p.icon('\u{E73E}', b, 9.0, p.c.on_accent);
        } else {
            p.p.stroke(b, 7.5, 1.4, p.c.dim);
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
    // As many in a column as make the largest dots.
    let fit = |rows: i64| (a.w / ((days + rows - 1) / rows) as f32).min(a.h / rows as f32);
    let rows = (5..=20).max_by(|x, y| fit(*x).total_cmp(&fit(*y))).unwrap_or(7);
    let (cols, step) = ((days + rows - 1) / rows, fit(rows));
    let x0 = a.x + (a.w - step * cols as f32) / 2.0 + step / 2.0;
    for d in 0..days {
        let (x, y) = (x0 + (d / rows) as f32 * step, a.y + step / 2.0 + (d % rows) as f32 * step);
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

/// An hour hand, a minute hand, and twelve strokes around them.
fn hands(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now) as f32;
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0);
    p.p.circle(x, y, r, if p.c.dark { Color::BLACK.alpha(0.30) } else { Color::WHITE.alpha(0.50) });
    let hand = |share: f32, from: f32, to: f32, half: f32, col: Color| {
        let (s, c) = (share * std::f32::consts::TAU).sin_cos();
        // Dots so close to each other that they are a line with round ends.
        let n = ((to - from) / (half * 0.35)).ceil().max(1.0) as i32;
        for i in 0..=n {
            let d = from + (to - from) * i as f32 / n as f32;
            p.p.circle(x + d * s, y - d * c, half, col);
        }
    };
    for i in 0..12 {
        let main = i % 3 == 0;
        hand(i as f32 / 12.0, r - if main { 17.0 } else { 12.0 }, r - 8.0, if main { 1.8 } else { 1.1 }, if main { p.c.text } else { p.c.dim.alpha(1.0) });
    }
    hand(m / 720.0, 0.0, r * 0.48, 3.6, p.c.text);
    hand(m / 60.0, 0.0, r * 0.74, 2.4, p.c.accent);
    p.p.circle(x, y, 6.0, p.c.accent);
    p.p.circle(x, y, 2.4, p.c.on_accent);
}

/// The hours over the minutes.
fn tall(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let h = if f.h24 { m / 60 } else { (m / 60 + 11) % 12 + 1 };
    let (top, low) = (rect(a.x, a.y, a.w, a.h / 2.0), rect(a.x, a.cy(), a.w, a.h / 2.0));
    // On a plate there is less room.
    let size = (a.w * 0.76).min(116.0);
    p.center(&format!("{h:02}"), top.offset(0.0, 6.0), size, 700, p.c.text);
    p.center(&format!("{:02}", m % 60), low.offset(0.0, -6.0), size, 300, p.c.text);
}

/// Each digit is a column of dots that count 8, 4, 2 and 1.
fn binary(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let digits = [m / 600, m / 60 % 10, m % 60 / 10, m % 10];
    let foot = 20.0;
    let step = ((a.h - foot) / 4.0).min(a.w / 4.6);
    for (i, d) in digits.iter().enumerate() {
        let x = a.cx() + (i as f32 - 1.5) * step * 1.35 + if i < 2 { -5.0 } else { 5.0 };
        for b in 0..4 {
            let on = d >> (3 - b) & 1 == 1;
            // Some places are never needed.
            if [2, 4, 3, 4][i] >= 4 - b {
                p.p.circle(x, a.y + step * (b as f32 + 0.5), step * 0.34, if on { p.c.accent } else { p.c.track });
            }
        }
        p.center(&d.to_string(), rect(x - 12.0, a.bottom() - foot + 2.0, 24.0, foot), 12.5, 600, p.c.dim);
    }
}

fn week(p: &Pen, a: Rect, f: &Facts) {
    let today = Date::of(f.now);
    let first = today.week_start(f.monday);
    for (i, r) in a.columns(7, 6.0).into_iter().enumerate() {
        let d = first.add(i as i64);
        let on = d == today;
        if on {
            p.p.fill(r.inset(-2.0, -4.0), 18.0, p.c.accent);
        }
        let (dim, ink) = if on { (p.c.on_accent, p.c.on_accent) } else { (p.c.dim, if d < today { p.c.dim } else { p.c.text }) };
        p.center(i18n::weekday_short(d.weekday()), rect(r.x - 4.0, r.y + 4.0, r.w + 8.0, 18.0), 12.0, 500, dim);
        p.center(&d.d.to_string(), rect(r.x - 4.0, r.y + 24.0, r.w + 8.0, 28.0), 21.0, 600, ink);
    }
}

/// How much of the day, the week, the month and the year is over.
fn gone(p: &Pen, a: Rect, f: &Facts) {
    let today = Date::of(f.now);
    let day = minutes(f.now) as f32 / 1440.0;
    let part = |since: i64, days: i64| (since as f32 + day) / days as f32;
    let (jan, next) = (Date::new(today.y, 1, 1).days(), Date::new(today.y + 1, 1, 1).days());
    let rows = [
        (tr("Day"), day),
        (tr("Week"), part(today.days() - today.week_start(f.monday).days(), 7)),
        (tr("Month"), part(today.d as i64 - 1, today.month_len() as i64)),
        (tr("Year"), part(today.days() - jan, next - jan)),
    ];
    shares(p, a, &rows.map(|(n, v)| (n.to_string(), v, i18n::percent((v * 100.0).floor()))), 0.0);
}
/// Names, bars and what they come to.
fn shares(p: &Pen, a: Rect, rows: &[(String, f32, String)], warn: f32) {
    let h = (a.h / rows.len().max(1) as f32).min(36.0);
    let end = rows.iter().map(|r| p.p.measure(&r.2, 13.0, 600)).fold(0.0, f32::max) + 12.0;
    let name = rows.iter().map(|r| p.p.measure(&r.0, 13.0, 500)).fold(0.0, f32::max).min(a.w * 0.42) + 12.0;
    let y = a.y + (a.h - h * rows.len() as f32) / 2.0;
    for (i, (n, v, t)) in rows.iter().enumerate() {
        let mut r = rect(a.x, y + i as f32 * h, a.w, h);
        p.right(t, r.cut_right(end), 13.0, 600, p.c.text);
        p.left(n, r.cut_left(name).inset(0.0, 0.0), 13.0, 500, p.c.dim);
        p.bar(r.center(r.w, 8.0), *v, if warn > 0.0 && *v > warn { p.c.warn } else { p.c.accent });
    }
}

/// When the sun rises and sets today, in minutes on the clock of the user. `None` without a town, or where it does
/// not do so.
fn daylight(f: &Facts) -> Option<(f64, f64)> {
    let (lat, lon) = f.place?;
    let ahead = ((skew_platform::util::local_now() - skew_platform::util::now()) as f64 / 900.0).round() * 15.0;
    sun(Date::of(f.now), lat, lon).map(|(r, s)| (r + ahead, s + ahead))
}
/// The way of the sun over the day with the sun on it, and the moon as it looks tonight.
fn heaven(p: &Pen, mut a: Rect, f: &Facts) {
    let Some((lat, _)) = f.place else { return p.say(tr("Choose a town in the settings of Skew"), a) };
    let mut m = a.cut_right(86.0);
    a.cut_right(14.0);
    let foot = a.cut_bottom(20.0);
    let now = minutes(f.now) as f64;
    let ground = a.bottom() - a.h * 0.22;
    let light = daylight(f);
    let (rise, set) = light.unwrap_or((360.0, 1080.0));
    // A wave that crosses the ground when the sun does.
    let high = |t: f64| {
        let (noon, half) = ((rise + set) / 2.0, (set - rise) / 2.0);
        let at = |t: f64| ((t - noon) / 1440.0 * std::f64::consts::TAU).cos();
        ((at(t) - at(noon + half)) / (1.0 - at(noon + half)).max(0.05)) as f32
    };
    let place = |t: f64| (a.x + (t / 1440.0) as f32 * a.w, ground - high(t).max(-0.35) * a.h * 0.68);
    p.p.fill(rect(a.x, ground, a.w, 1.0), 0.0, p.c.faint);
    for i in 0..=48 {
        let t = i as f64 * 30.0;
        let (x, y) = place(t);
        p.p.circle(x, y, if t <= now { 1.9 } else { 1.3 }, if t <= now && y < ground { p.c.accent } else { p.c.faint });
    }
    let (x, y) = place(now);
    if y < ground {
        p.p.circle(x, y, 11.0, p.c.accent.alpha(0.28));
    }
    p.p.circle(x, y, 6.5, if y < ground { p.c.accent } else { p.c.dim });
    if light.is_some() {
        let t = |m: f64| clock((m.round() as i64).rem_euclid(1440), f.h24);
        p.left(&format!("↑ {}", t(rise)), foot, 13.0, 600, p.c.text);
        p.right(&format!("↓ {}", t(set)), foot, 13.0, 600, p.c.text);
    }
    let share = moon(skew_platform::util::now());
    p.center(&i18n::percent(((1.0 - (share * std::f32::consts::TAU).cos()) * 50.0).round()), m.cut_bottom(20.0), 13.0, 600, p.c.text);
    disc(p, m.cx(), m.cy(), 31.0, share, lat < 0.0);
}
/// The moon, made of the pixels of the screen so that its edge is smooth. South of the equator it is lit from the other side.
fn disc(p: &Pen, x: f32, y: f32, r: f32, share: f32, south: bool) {
    // On a light plate the dark side makes the edge of the lit one.
    p.p.circle(x, y, r, if p.c.dark { p.c.track } else { p.c.dim });
    let r = if p.c.dark { r } else { r - 1.5 };
    let col = if p.c.dark { p.c.text } else { Color::WHITE };
    let side = (r * 2.0 * p.p.scale).ceil().max(1.0) as u32;
    let size = side as f32 / p.p.scale;
    p.p.image_fit(&Bitmap::new(side, side, lit(side, share, south, col)), rect(x - size / 2.0, y - size / 2.0, size, size), 1.0);
}
/// The lit part of the moon in a square of so many pixels, looked at in 16 places each.
fn lit(side: u32, share: f32, south: bool, col: Color) -> Vec<u8> {
    let edge = (share * std::f32::consts::TAU).cos();
    let at = |i: u32| (i as f32 + 0.5) / (side * 4) as f32 * 2.0 - 1.0;
    let inside = |x: f32, y: f32| {
        let x = if south { -x } else { x };
        let w = (1.0 - y * y).max(0.0).sqrt();
        // Growing it is lit on the right from the shadow line on, waning on the left up to it.
        let (from, to) = if share < 0.5 { (edge * w, w) } else { (-w, -edge * w) };
        from < x && x < to
    };
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let n = (0..16).filter(|i| inside(at(x * 4 + i % 4), at(y * 4 + i / 4))).count();
            let a = n as f32 / 16.0 * col.a;
            out.extend([col.b * a, col.g * a, col.r * a, a].map(|v| (v * 255.0).round() as u8));
        }
    }
    out
}

fn hours(p: &Pen, mut a: Rect, f: &Facts) {
    let Some(w) = f.weather.as_ref().filter(|w| !w.hours.is_empty()) else {
        return p.say(if f.town.is_empty() { tr("Choose a town in the settings of Skew") } else { tr("No weather right now") }, a);
    };
    let deg = |t| degrees(f, t);
    // What was read a while ago begins before now.
    let hour = (minutes(f.now) / 60) as u8;
    let skip = w.hours.iter().position(|h| h.0 == hour).unwrap_or(0);
    let list: Vec<_> = w.hours.iter().skip(skip).take(9).collect();
    let names = a.cut_bottom(18.0);
    let tops = a.cut_top(20.0);
    let icons = a.cut_top(24.0);
    let (lo, hi) = list.iter().fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x.1), h.max(x.1)));
    let n = list.len();
    for (i, h) in list.iter().enumerate() {
        let cell = |r: Rect| rect(r.x + r.w / n as f32 * i as f32, r.y, r.w / n as f32, r.h);
        p.center(&deg(h.1), cell(tops), 12.5, 600, p.c.text);
        p.center(sky(h.2, (7..20).contains(&h.0)), cell(icons), 14.0, 400, p.c.text);
        let name = if f.h24 { h.0.to_string() } else { format!("{}", (h.0 + 11) % 12 + 1) };
        p.center(&name, cell(names), 11.5, 500, if i == 0 { p.c.accent } else { p.c.faint });
    }
    let line: Vec<_> = list.iter().map(|h| 0.15 + (h.1 - lo) / (hi - lo).max(3.0) * 0.8).collect();
    let half = a.w / n as f32 / 2.0;
    p.p.chart(a.inset(half, 4.0), &line, 2.2, p.c.accent, true);
}

/// A record with the cover in its middle. Whoever shows it turns it.
fn record(p: &Pen, a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0 - 2.0);
    let ink = |v: f32| Color { r: v, g: v, b: v, a: 1.0 };
    p.p.circle(x, y, r, ink(0.055));
    for i in 0..9 {
        let k = r * (0.60 + i as f32 * 0.041);
        p.p.arc(x, y, k, 0.7, 0.0, 1.0, ink(0.13 + (i % 3) as f32 * 0.02));
    }
    // Light on two sides, or nobody would see it turn.
    for (from, a) in [(0.06, 0.10), (0.56, 0.10), (0.08, 0.10), (0.58, 0.10)] {
        p.p.arc(x, y, r * 0.77, r * 0.36, from, from + 0.07 - (from % 0.5 - 0.06) * 2.0, Color::WHITE.alpha(a * 0.7));
    }
    let k = r * 0.52;
    let mid = rect(x - k, y - k, k * 2.0, k * 2.0);
    match &f.cover {
        Some(b) => p.p.image(b, mid, k, 1.0),
        None => p.p.circle(x, y, k, p.c.accent),
    }
    p.p.circle(x, y, 7.0, ink(0.055));
    p.p.circle(x, y, 2.6, ink(0.75));
    vec![(a, Tap::Toggle)]
}

fn levels(p: &Pen, a: Rect, f: &Facts) {
    // Two neighbours share the space between them, so five values become a wave.
    let n = BANDS * 4 - 3;
    let step = a.w / n as f32;
    for i in 0..n {
        let (b, k) = (i / 4, (i % 4) as f32 / 4.0);
        let k = k * k * (3.0 - 2.0 * k);
        let v = f.levels[b] * (1.0 - k) + f.levels[(b + 1).min(BANDS - 1)] * k;
        let h = (v.clamp(0.0, 1.0) * a.h).max(step * 0.56);
        p.p.fill(rect(a.x + (i as f32 + 0.22) * step, a.cy() - h / 2.0, step * 0.56, h), step * 0.28, p.c.accent.mix(p.c.text, i as f32 / n as f32 * 0.6));
    }
}

/// One line with a loudspeaker and a bar. The bar takes clicks all along its height.
fn loudness(p: &Pen, mut r: Rect, v: f32, muted: bool, which: Option<usize>, out: &mut Vec<(Rect, Tap)>) {
    let b = r.cut_left(28.0);
    p.p.icon(if muted || v <= 0.001 { '\u{E74F}' } else { '\u{E767}' }, b, 16.0, if muted { p.c.faint } else { p.c.text });
    out.push((b, Tap::Mute(which)));
    r.cut_left(8.0);
    let shown = i18n::percent((v * 100.0).round());
    p.right(&shown, r.cut_right(44.0), 13.0, 600, if muted { p.c.faint } else { p.c.text });
    p.bar(r.center(r.w, 10.0), if muted { 0.0 } else { v }, p.c.accent);
    out.push((r, Tap::Volume(which)));
}
fn volume(p: &Pen, a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let mut out = vec![];
    if f.sound.device.is_empty() {
        p.say(tr("No sound output"), a);
        return out;
    }
    loudness(p, a, f.sound.volume, f.sound.muted, None, &mut out);
    out
}
fn mixer(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let mut out = vec![];
    p.title(&mut a, tr("Volume of apps"), "");
    if f.sound.sessions.is_empty() {
        p.say(tr("Nothing is playing"), a);
        return out;
    }
    let n = (a.h / 42.0) as usize;
    for (i, s) in f.sound.sessions.iter().enumerate().take(n) {
        let mut r = a.cut_top(42.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { skew_platform::util::file_stem(&s.exe) };
        p.left(&name, r.cut_top(17.0), 12.5, 500, if s.playing { p.c.text } else { p.c.dim });
        loudness(p, rect(r.x - 4.0, r.y, r.w + 4.0, 20.0), s.volume, s.muted, Some(i), &mut out);
    }
    out
}
fn outputs(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let mut out = vec![];
    p.title(&mut a, tr("Sound output"), "");
    if f.sound.devices.is_empty() {
        p.say(tr("No sound output"), a);
    }
    for (i, d) in f.sound.devices.iter().enumerate().take((a.h / 34.0) as usize) {
        let r = a.cut_top(34.0).inset(0.0, 2.0);
        let on = d.id == f.sound.device;
        if on {
            p.p.fill(r, 15.0, p.c.accent);
        }
        let ink = if on { p.c.on_accent } else { p.c.text };
        let mut t = r.inset(12.0, 0.0);
        p.p.icon(if d.headphones { '\u{E7F6}' } else { '\u{E7F5}' }, t.cut_left(18.0), 14.0, ink);
        t.cut_left(8.0);
        p.left(&d.name, t, 13.0, if on { 600 } else { 500 }, ink);
        out.push((r, Tap::Output(i)));
    }
    out
}

fn focus(p: &Pen, a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let t = f.focus;
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0 - 8.0);
    let col = if t.rest { p.c.good } else { p.c.accent };
    p.p.ring(x, y, r, 10.0, t.left as f32 / t.total() as f32, col, p.c.track);
    p.center(if t.rest { tr("Break") } else { tr("Focus") }, rect(x - r, y - 48.0, 2.0 * r, 20.0), 13.5, 500, p.c.dim);
    p.center(&skew_core::date::countdown(t.left), rect(x - r, y - 28.0, 2.0 * r, 48.0), 40.0, 600, p.c.text);
    let b = rect(x - 38.0, y + 24.0, 36.0, 36.0);
    let c = rect(x + 2.0, y + 24.0, 36.0, 36.0);
    p.p.fill(b, 18.0, col);
    p.p.icon(if t.runs { '\u{E769}' } else { '\u{E768}' }, b, 14.0, p.c.on_accent);
    p.p.fill(c, 18.0, p.c.track);
    p.p.icon('\u{E72C}', c, 13.0, p.c.text);
    vec![(b, Tap::Focus), (c, Tap::Again)]
}

fn until(p: &Pen, mut a: Rect, f: &Facts, w: &Widget) {
    let Some(d) = Date::parse(&w.until) else { return p.say(tr("Choose a day in the window for widgets"), a) };
    let left = d.days() - Date::of(f.now).days();
    let foot = a.cut_bottom(20.0);
    let mut top = a.cut_top(22.0);
    p.mark(top.x, top.cy(), 14.0);
    top.cut_left(18.0);
    p.left(&w.text, top, 15.0, 600, p.c.text);
    let n = left.abs().to_string();
    let wide = p.p.measure(&n, 50.0, 700);
    p.left(&n, rect(a.x, a.y, wide + 6.0, a.h), 50.0, 700, if left == 0 { p.c.accent } else { p.c.text });
    let word = match left {
        0 => tr("Today"),
        ..0 => tr("days ago"),
        1 => tr("day left"),
        _ => tr("days left"),
    };
    p.left(word, rect(a.x + wide + 12.0, a.y + 9.0, a.w - wide - 12.0, a.h), 15.0, 500, p.c.dim);
    p.left(&i18n::capital(&i18n::long_date(d)), foot, 13.0, 500, p.c.dim);
}

fn note(p: &Pen, a: Rect, w: &Widget) {
    if w.text.trim().is_empty() {
        return p.say(tr("Write something in the window for widgets"), a);
    }
    p.p.fill(rect(a.x - 6.0, a.y + 2.0, 4.0, a.h - 4.0), 2.0, p.c.accent);
    let a = Rect { x: a.x + 12.0, w: a.w - 12.0, ..a };
    // As large as it can be.
    let size = [22.0, 19.0, 16.5, 14.5, 13.0].into_iter().find(|s| p.p.height(&w.text, *s, 500, a.w) <= a.h).unwrap_or(12.0);
    p.p.text(&w.text, a, TextStyle { size, weight: 500, align: Align::Left, color: p.c.text, wrap: true });
}

/// How many days in a row, up to today or yesterday.
pub fn streak(days: &std::collections::BTreeSet<String>, today: Date) -> i64 {
    let has = |n: i64| days.contains(&today.add(-n).key());
    let from = if has(0) { 0 } else { 1 };
    (from..).take_while(|n| has(*n)).count() as i64
}
fn habit(p: &Pen, mut a: Rect, f: &Facts, w: &Widget) -> Vec<(Rect, Tap)> {
    let today = Date::of(f.now);
    let none = Default::default();
    let days = f.habits.get(&w.text).unwrap_or(&none);
    let n = streak(days, today);
    p.title(&mut a, if w.text.is_empty() { tr("Habit") } else { &w.text }, &if n > 0 { format!("🔥 {n}") } else { String::new() });
    let mut out = vec![];
    for (i, r) in a.columns(HABIT as usize / 2, 4.0).into_iter().enumerate() {
        let back = HABIT / 2 - 1 - i as i64;
        let d = today.add(-back);
        let b = rect(r.cx() - 13.0, r.y, 26.0, 26.0);
        if days.contains(&d.key()) {
            p.p.fill(b, 13.0, p.c.accent);
            p.p.icon('\u{E73E}', b, 12.0, p.c.on_accent);
        } else {
            p.p.fill(b, 13.0, p.c.track);
            if back == 0 {
                p.p.stroke(b.inset(0.8, 0.8), 12.2, 1.6, p.c.accent);
            }
        }
        p.center(i18n::weekday_short(d.weekday()), rect(r.x - 4.0, b.bottom() + 3.0, r.w + 8.0, 16.0), 11.0, 500, if back == 0 { p.c.text } else { p.c.faint });
        out.push((r, Tap::Done(back)));
    }
    out
}

fn part(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        used as f32 / total as f32
    }
}
fn rings(p: &Pen, a: Rect, f: &Facts) {
    let s = &f.stats;
    let disk = s.disks.first().map_or(0.0, |d| part(d.total - d.free.min(d.total), d.total));
    for (r, (name, v)) in a.columns(3, 10.0).into_iter().zip([(tr("Processor"), s.cpu), (tr("Memory"), part(s.mem_used, s.mem_total)), (tr("Disk"), disk)]) {
        let (x, y) = (r.cx(), r.y + 34.0);
        p.p.ring(x, y, 29.0, 7.0, v, if v > 0.9 { p.c.warn } else { p.c.accent }, p.c.track);
        p.center(&i18n::percent((v * 100.0).round()), rect(x - 28.0, y - 12.0, 56.0, 24.0), 14.0, 600, p.c.text);
        p.center(name, rect(r.x - 4.0, r.bottom() - 20.0, r.w + 8.0, 18.0), 12.5, 500, p.c.dim);
    }
}

fn cores(p: &Pen, mut a: Rect, f: &Facts) {
    p.title(&mut a, tr("Processor"), &i18n::percent((f.stats.cpu * 100.0).round()));
    let n = f.cores.len().max(1);
    let rows = if n > 16 { 2 } else { 1 };
    let cols = n.div_ceil(rows);
    let (w, h) = (a.w / cols as f32, a.h / rows as f32);
    for (i, v) in f.cores.iter().enumerate() {
        let r = rect(a.x + (i % cols) as f32 * w, a.y + (i / cols) as f32 * h, w, h).inset((w * 0.16).min(4.0), 3.0);
        let round = (r.w / 2.0).min(6.0);
        p.p.fill(r, round, p.c.track);
        let full = (r.h * v.clamp(0.0, 1.0)).max(round * 2.0).min(r.h);
        p.p.fill(rect(r.x, r.bottom() - full, r.w, full), round, if *v > 0.9 { p.c.warn } else { p.c.accent });
    }
}

/// `1.2 MB`, for so many bytes, counted as Windows does: 1024 of them are a KB.
pub fn size(b: f64) -> String {
    const K: f64 = 1024.0;
    let (v, unit) = match b / K {
        v if v < 1000.0 => (v, "KB"),
        v if v < 1000.0 * K => (v / K, "MB"),
        v if v < 1000.0 * K * K => (v / K / K, "GB"),
        v => (v / K / K / K, "TB"),
    };
    let s = if v < 10.0 && unit != "KB" { format!("{v:.1}") } else { format!("{v:.0}") };
    format!("{} {unit}", if i18n::decimal_comma() { s.replace('.', ",") } else { s })
}
fn network(p: &Pen, mut a: Rect, f: &Facts) {
    let (down, up) = f.traffic.back().copied().unwrap_or_default();
    let top = a.cut_top(24.0).columns(2, 12.0);
    for (r, arrow, v, col) in [(top[0], "↓", down, p.c.accent), (top[1], "↑", up, p.c.text)] {
        let mut r = r;
        p.left(arrow, r.cut_left(18.0), 16.0, 700, col);
        p.left(&format!("{}/s", size(v)), r, 15.0, 600, p.c.text);
    }
    a.cut_top(8.0);
    // Never larger than life: a line that lies flat is one where nothing happens.
    let most = f.traffic.iter().fold(50_000.0, |m, t| t.0.max(t.1).max(m));
    let line = |of: fn(&(f64, f64)) -> f64| -> Vec<f32> {
        let mut v = vec![0.0; TRAFFIC - f.traffic.len().min(TRAFFIC)];
        v.extend(f.traffic.iter().map(|t| ((of(t) / most) as f32).sqrt() * 0.94));
        v
    };
    p.p.chart(a, &line(|t| t.1), 1.6, p.c.dim, false);
    p.p.chart(a, &line(|t| t.0), 2.2, p.c.accent, true);
}
fn disks(p: &Pen, a: Rect, f: &Facts) {
    let rows: Vec<_> = f.stats.disks.iter().take(4).map(|d| (format!("{}:", d.letter), part(d.total - d.free.min(d.total), d.total), size(d.free as f64))).collect();
    shares(p, a, &rows, 0.9);
}
fn programs(p: &Pen, mut a: Rect, f: &Facts) {
    p.title(&mut a, tr("Busiest programs"), "");
    for b in f.busy.iter().take((a.h / 27.0) as usize) {
        let mut r = a.cut_top(27.0);
        p.right(&size(b.memory as f64), r.cut_right(66.0), 13.0, 500, p.c.dim);
        p.right(&i18n::percent((b.cpu * 100.0).round()), r.cut_right(46.0), 13.0, 600, p.c.text);
        r.cut_right(8.0);
        p.left(&skew_platform::util::file_stem(&b.exe), r, 13.5, 500, p.c.text);
    }
}

fn agenda(p: &Pen, mut a: Rect, f: &Facts) {
    p.title(&mut a, tr("Next events"), "");
    let today = Date::of(f.now);
    // One without a time begins at midnight, and holds all day.
    let mut list: Vec<_> = f.events.iter().filter(|e| e.start >= f.now - 900 || e.start == today.at(0)).collect();
    list.sort_by_key(|e| e.start);
    if list.is_empty() {
        return p.say(tr("Nothing here yet"), a);
    }
    for e in list.into_iter().take((a.h / 30.0) as usize) {
        let mut r = a.cut_top(30.0);
        let (d, m) = (Date::of(e.start), minutes(e.start));
        let when = if d == today && m > 0 {
            clock(m, f.h24)
        } else if d == today {
            tr("Today").into()
        } else {
            format!("{} {}", i18n::weekday_short(d.weekday()), d.d)
        };
        p.left(&when, r.cut_left(74.0), 13.0, 600, if d == today { p.c.accent } else { p.c.dim });
        p.left(&e.title, r, 13.5, 500, p.c.text);
    }
}
fn screen(p: &Pen, mut a: Rect, f: &Facts) {
    let all: i64 = f.screen.iter().map(|s| s.1).sum();
    p.title(&mut a, tr("Screen time"), &if all > 0 { i18n::span(all) } else { String::new() });
    if all == 0 {
        return p.say(tr("Nothing here yet"), a);
    }
    let most = f.screen.iter().map(|s| s.1).max().unwrap_or(1).max(1);
    let rows: Vec<_> = f.screen.iter().take((a.h / 27.0) as usize).map(|s| (program(&s.0), s.1 as f32 / most as f32, i18n::span(s.1))).collect();
    shares(p, a, &rows, 0.0);
}
/// What people call a program, from its path or its name in Windows.
fn program(id: &str) -> String {
    match id.rsplit_once('!') {
        // `Maker.Name_code!App`
        Some((family, _)) => family.split('_').next().and_then(|n| n.rsplit('.').next()).unwrap_or(family).into(),
        None => i18n::capital(&skew_platform::util::file_stem(id)),
    }
}

fn photo(p: &Pen, a: Rect, f: &Facts, w: &Widget) {
    let a = a.inset(1.0, 1.0);
    match f.photos.get(&w.text) {
        Some(Some(b)) => {
            p.p.image(b, a, 26.0, 1.0);
            p.p.stroke(a, 26.0, 1.0, p.c.rim.alpha(p.c.rim.a * 0.6));
        }
        _ => {
            p.p.fill(a, 26.0, p.c.tint.0);
            p.p.icon('\u{E8B9}', a, 30.0, p.c.dim);
        }
    }
}
fn code(p: &Pen, mut a: Rect, f: &Facts) {
    if f.code.is_empty() {
        return p.say(if f.github.is_empty() { tr("Enter a user name in settings") } else { tr("Nothing to show yet") }, a);
    }
    let all: u32 = f.code.iter().map(|d| d.2).sum();
    p.title(&mut a, &f.github, &all.to_string());
    // As many whole weeks as there is room for, the last one ending today.
    let step = a.h / 7.0;
    let weeks = (a.w / step) as i64;
    let last = f.code[f.code.len() - 1].0;
    let first = last.week_start(f.monday).add(-7 * (weeks - 1));
    for (d, level, _) in f.code.iter().filter(|d| d.0 >= first) {
        let n = d.days() - first.days();
        let (x, y) = (a.right() - (weeks - n / 7) as f32 * step, a.y + (n % 7) as f32 * step);
        let col = if *level == 0 { p.c.track } else { p.c.accent.alpha(0.25 + *level as f32 * 0.1875) };
        p.p.fill(rect(x + 1.2, y + 1.2, step - 2.4, step - 2.4), 3.2, col);
    }
}

/// Two cards, each with a line through its middle where it would turn over.
fn flip(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let h = if f.h24 { m / 60 } else { (m / 60 + 11) % 12 + 1 };
    let card = if p.c.dark { Color::BLACK.alpha(0.46) } else { Color::WHITE.alpha(0.62) };
    let size = (a.h * 0.74).min(a.w * 0.36);
    for (i, r) in a.columns(2, 10.0).into_iter().enumerate() {
        p.p.fill(r, 22.0, card);
        p.p.stroke(r.inset(0.5, 0.5), 22.0, 1.0, p.c.rim.alpha(p.c.rim.a * 0.6));
        let n = if i == 0 { h } else { m % 60 };
        // Digits have no part below the line, so they would look too low.
        p.p.text(&format!("{n:02}"), r.offset(0.0, -size * 0.05), TextStyle { size, weight: 700, align: Align::Center, color: p.c.text, wrap: false });
        p.p.fill(rect(r.x, r.cy() - 1.0, r.w, 2.0), 0.0, if p.c.dark { Color::BLACK.alpha(0.55) } else { Color::WHITE.alpha(0.85) });
        for x in [r.x - 1.5, r.right() - 1.5] {
            p.p.fill(rect(x, r.cy() - 8.0, 3.0, 16.0), 1.5, p.c.accent);
        }
        if i == 0 && !f.h24 {
            p.p.text(if m < 720 { "AM" } else { "PM" }, rect(r.x + 14.0, r.bottom() - 28.0, 40.0, 18.0), TextStyle { size: 12.0, weight: 600, align: Align::Left, color: p.c.dim, wrap: false });
        }
    }
}
fn world(p: &Pen, mut a: Rect, f: &Facts, w: &Widget) {
    let list: Vec<_> = cities(&w.text).take(4).collect();
    if list.is_empty() {
        return p.say(tr("Write cities in the window for widgets"), a);
    }
    let h = (a.h / list.len() as f32).min(56.0);
    a = a.center(a.w, h * list.len() as f32);
    for name in list {
        let mut r = a.cut_top(h);
        let Some(Some(ahead)) = f.cities.get(name) else {
            p.right("–", r.cut_right(60.0), 24.0, 600, p.c.faint);
            p.left(name, r, 15.0, 600, p.c.dim);
            continue;
        };
        let there = f.now + ahead;
        let t = clock(minutes(there), f.h24);
        let tw = p.p.measure(&t, 25.0, 600) + 6.0;
        p.right(&t, r.cut_right(tw), 25.0, 600, p.c.text);
        r.cut_right(10.0);
        if *ahead == 0 {
            p.left(name, r, 15.0, 600, p.c.text);
            continue;
        }
        let mut r = r.center(r.w, 38.0);
        p.left(name, r.cut_top(20.0), 15.0, 600, p.c.text);
        // `+4h 30m`, and the day where it is another one.
        let far = i18n::span(ahead.abs());
        let far = if ahead % 3600 == 0 { far.split(' ').next().unwrap_or_default().to_string() } else { far };
        let (here, day) = (Date::of(f.now), Date::of(there));
        let day = if day == here { String::new() } else { format!("  {}", i18n::weekday_short(day.weekday())) };
        p.left(&format!("{}{far}{day}", if *ahead < 0 { "−" } else { "+" }), r, 12.5, 500, p.c.dim);
    }
}
/// The line that is sung, between the one before and the next one.
fn words(p: &Pen, mut a: Rect, f: &Facts) {
    let Some(t) = &f.track else { return p.center(tr("Nothing is playing"), a, 14.0, 500, p.c.dim) };
    if f.words.is_empty() {
        p.center(&t.title, a.cut_top(a.h * 0.55), 22.0, 600, p.c.text);
        return p.center(tr("No lyrics for this song"), a.cut_top(22.0), 13.5, 500, p.c.dim);
    }
    // A little early, as the eye needs a moment.
    let at = current(&f.words, t.now() + EARLY);
    let line = |i: Option<usize>| i.and_then(|i| f.words.get(i)).map_or("", |l| l.text.as_str());
    let (above, below) = (a.cut_top(28.0), a.cut_bottom(28.0));
    p.center(line(at.and_then(|i| i.checked_sub(1))), above, 15.0, 500, p.c.faint);
    p.center(line(Some(at.map_or(0, |i| i + 1))), below, 15.0, 500, p.c.dim);
    let now = if line(at).is_empty() { "♪" } else { line(at) };
    // As large as it fits, and in two lines if it is long.
    let wide = p.p.measure(now, 28.0, 700);
    if wide * 0.7 <= a.w {
        p.center(now, a, (28.0 * a.w / wide.max(1.0) * 0.98).min(28.0), 700, p.c.text);
    } else {
        let t = |color| TextStyle { size: 20.0, weight: 700, align: Align::Center, color, wrap: true };
        if p.bare {
            p.p.text(now, a.offset(0.0, 1.0), t(if p.c.dark { Color::BLACK } else { Color::WHITE }.alpha(0.3)));
        }
        p.p.text(now, a, t(p.c.text));
    }
}
/// Seconds that a line is shown before it is sung.
pub const EARLY: f64 = 0.15;
fn folder(p: &Pen, mut a: Rect, f: &Facts, w: &Widget) -> Vec<(Rect, Tap)> {
    if w.text.is_empty() {
        p.say(tr("Choose a folder in the window for widgets"), a);
        return vec![];
    }
    let mut out = vec![(rect(a.x, a.y, a.w, 28.0), Tap::Open(None))];
    p.title(&mut a, &far::name(&w.text), "");
    let Some(list) = f.folders.get(&w.text).filter(|l| !l.is_empty()) else {
        p.say(tr("This folder is empty"), a);
        return out;
    };
    let (w, h) = (a.w / 4.0, a.h / 2.0);
    for (i, (path, icon)) in list.iter().enumerate().take(far::FILES) {
        let r = rect(a.x + (i % 4) as f32 * w, a.y + (i / 4) as f32 * h, w, h);
        let pic = rect(r.cx() - 21.0, r.y + 6.0, 42.0, 42.0);
        match icon {
            Some(b) => p.p.image_fit(b, pic, 1.0),
            None => p.p.icon('\u{E8A5}', pic, 30.0, p.c.dim),
        }
        p.center(&far::name(path), rect(r.x + 3.0, r.y + 52.0, r.w - 6.0, 18.0), 11.5, 500, p.c.text);
        out.push((r, Tap::Open(Some(i))));
    }
    out
}
fn machine(p: &Pen, mut a: Rect, f: &Facts) {
    let m = &f.machine;
    p.title(&mut a, &m.name, &i18n::span(far::uptime()));
    // Memory is counted in steps of 1024, and a little of it is kept back.
    let memory = format!("{} GB", (m.memory as f64 / (1u64 << 30) as f64).ceil());
    let rows = [('\u{E770}', &m.windows), ('\u{E950}', &m.processor), ('\u{E7F4}', &m.graphics), ('\u{E964}', &memory)];
    let h = a.h / rows.len() as f32;
    for (glyph, what) in rows {
        let mut r = a.cut_top(h);
        p.p.icon(glyph, r.cut_left(20.0), 15.0, p.c.accent);
        r.cut_left(12.0);
        p.left(what, r, 13.5, 500, p.c.text);
    }
}

/// The hour over the minute, each as a word.
fn spelled(p: &Pen, mut a: Rect, f: &Facts) {
    let top = a.cut_top(a.h / 2.0);
    for (i, (word, r)) in f.spelled.iter().zip([top, a]).enumerate() {
        let (weight, col) = if i == 0 { (700, p.c.text) } else { (300, p.c.accent) };
        let wide = p.p.measure(word, 62.0, weight).max(1.0);
        p.center(word, r, (62.0 * a.w / wide * 0.97).min(62.0), weight, col);
    }
}
fn clips(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let mut out = vec![];
    p.title(&mut a, tr("Clipboard"), "");
    if f.clips.is_empty() {
        p.say(tr("Nothing here yet"), a);
    }
    for (i, t) in f.clips.iter().enumerate().take(CLIPS) {
        let r = a.cut_top(33.0).inset(0.0, 2.0);
        p.p.fill(r, 14.0, p.c.track);
        // In one line, and no more of a long text than can be seen.
        let line = t.chars().take(200).collect::<String>().split_whitespace().take(24).collect::<Vec<_>>().join(" ");
        p.left(&line, r.inset(12.0, 0.0), 13.0, 500, if i == 0 { p.c.text } else { p.c.dim });
        out.push((r, Tap::Copy(i)));
    }
    out
}
pub const CLIPS: usize = 4;
fn switches(p: &Pen, a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let sound = (!f.sound.device.is_empty()).then_some(!f.sound.muted);
    let all = [
        ('\u{E701}', tr("Wi-Fi"), f.radios.0, Switch::Wifi),
        ('\u{E702}', "Bluetooth", f.radios.1, Switch::Bluetooth),
        ('\u{E708}', tr("Dark"), Some(f.dark), Switch::Dark),
        (if sound == Some(false) { '\u{E74F}' } else { '\u{E767}' }, tr("Sound"), sound, Switch::Sound),
    ];
    let mut out = vec![];
    let (w, h) = ((a.w - 8.0) / 2.0, (a.h - 8.0) / 2.0);
    for (i, (glyph, name, on, what)) in all.into_iter().enumerate() {
        let r = rect(a.x + (i % 2) as f32 * (w + 8.0), a.y + (i / 2) as f32 * (h + 8.0), w, h);
        let ink = match on {
            Some(true) => p.c.on_accent,
            Some(false) => p.c.text,
            None => p.c.faint,
        };
        p.p.fill(r, r.h / 2.0, if on == Some(true) { p.c.accent } else { p.c.track });
        let mut t = r.inset(14.0, 0.0);
        p.p.icon(glyph, t.cut_left(18.0), 15.0, ink);
        t.cut_left(9.0);
        p.left(name, t, 13.0, 600, ink);
        if on.is_some() {
            out.push((r, Tap::Switch(what)));
        }
    }
    out
}

fn quote(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let (text, who) = quotes::of(Date::of(f.now), f.another);
    let whole = a;
    p.center(who, a.cut_bottom(26.0), 13.5, 500, p.c.accent);
    // As large as it fits.
    let fits = |s: &f32| p.p.height(text, *s, 500, a.w) <= a.h;
    let size = [26.0, 23.0, 20.0, 18.0, 16.0].into_iter().find(fits).unwrap_or(14.0);
    let r = a.center(a.w, p.p.height(text, size, 500, a.w));
    let t = |color| TextStyle { size, weight: 500, align: Align::Center, color, wrap: true };
    if p.bare {
        let k = if p.c.dark { Color::BLACK } else { Color::WHITE };
        p.p.text(text, r.offset(0.0, 1.2), t(k.alpha(0.3)));
    }
    p.p.text(text, r, t(p.c.text));
    vec![(whole, Tap::Another)]
}
/// So many apps have room.
pub const APPS: usize = 7;
fn launcher(p: &Pen, a: Rect, f: &Facts, w: &Widget) -> Vec<(Rect, Tap)> {
    // They are still being looked for.
    let Some(list) = f.apps.get(&w.text) else { return vec![] };
    if list.is_empty() {
        p.say(tr("Pin apps to the dock, or name some in the window for widgets"), a);
        return vec![];
    }
    let n = list.len().min(APPS) as f32;
    let wide = (a.w / n).min(72.0);
    let row = a.center(wide * n, a.h);
    let mut out = vec![];
    for (i, (_, name, icon)) in list.iter().enumerate().take(APPS) {
        let r = rect(row.x + i as f32 * wide, row.y, wide, row.h);
        let pic = r.center(42.0, 42.0);
        match icon {
            Some(b) => p.p.image_fit(b, pic, 1.0),
            // The first letter, for one without a picture.
            None => {
                p.p.fill(pic, 14.0, p.c.track);
                p.center(&name.chars().take(1).collect::<String>().to_uppercase(), pic, 20.0, 600, p.c.text);
            }
        }
        out.push((r, Tap::Launch(i)));
    }
    out
}
fn rates(p: &Pen, mut a: Rect, f: &Facts, w: &Widget) {
    let list = skew_core::feeds::currencies(&w.text);
    p.title(&mut a, &format!("1 {}", list[0]), "");
    let all = match f.rates.get(&w.text) {
        Some(Some(all)) => all,
        Some(None) => return p.say(tr("No rates for these currencies right now"), a),
        None => return,
    };
    let point = |s: String| if i18n::decimal_comma() { s.replace('.', ",") } else { s };
    for r in all {
        let (now, was) = r.last();
        let mut l = a.cut_top((a.h).min(32.0));
        p.left(&r.code, l.cut_left(46.0), 14.0, 600, p.c.dim);
        let change = (now / was - 1.0) * 100.0;
        let moved = change.abs() >= 0.005;
        let text = if moved { point(format!("{change:+.2}")).replace('-', "\u{2212}") + "%" } else { "0%".into() };
        p.right(&text, l.cut_right(62.0), 12.5, 500, if moved && change > 0.0 { p.c.accent } else { p.c.dim });
        // As many digits as say something.
        let digits = if now >= 100.0 {
            2
        } else if now >= 10.0 {
            3
        } else {
            4
        };
        p.right(&point(format!("{now:.digits$}")), l.cut_right(76.0), 15.5, 600, p.c.text);
        l.cut_right(10.0);
        p.p.chart(l.center(l.w, 16.0), &r.line(), 1.6, p.c.accent, false);
    }
}

/// What the day holds: a greeting, the weather, what comes next, and what is still to be done.
fn day(p: &Pen, mut a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let hello = match m / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let hello = if f.name.is_empty() { hello.to_string() } else { format!("{hello}, {}", f.name) };
    p.left(&hello, a.cut_top(32.0), 22.0, 600, p.c.text);
    let today = Date::of(f.now);
    p.left(&i18n::capital(&i18n::long_date(today)), a.cut_top(22.0), 13.5, 500, p.c.accent);
    a.cut_top(6.0);
    let next = f.events.iter().filter(|e| Date::of(e.start) == today && (e.start >= f.now - 900 || minutes(e.start) == 0)).min_by_key(|e| e.start);
    let next = match next {
        Some(e) if minutes(e.start) > 0 => format!("{}  {}", clock(minutes(e.start), f.h24), e.title),
        Some(e) => e.title.clone(),
        None => tr("Nothing planned").into(),
    };
    let left: Vec<_> = f.todos.iter().filter(|t| !t.done).collect();
    let todo = match left.as_slice() {
        [] => tr("All done").to_string(),
        [one] => one.text.clone(),
        [first, rest @ ..] => format!("{}  +{}", first.text, rest.len()),
    };
    let weather = f.weather.as_ref().map(|w| {
        let range = w.days.first().map_or(String::new(), |d| format!("   ↑ {}  ↓ {}", degrees(f, d.2), degrees(f, d.1)));
        (sky(w.sky, w.day), format!("{}{range}", degrees(f, w.temp)))
    });
    let rows: Vec<(Option<char>, String)> = [weather.as_ref().map(|w| (None, w.1.clone())), Some((Some('\u{E787}'), next)), Some((Some('\u{E73E}'), todo))].into_iter().flatten().collect();
    let h = a.h / rows.len() as f32;
    for (glyph, text) in rows {
        let mut r = a.cut_top(h);
        let mark = r.cut_left(20.0);
        match glyph {
            Some(g) => p.p.icon(g, mark, 14.0, p.c.accent),
            None => p.center(weather.as_ref().map_or("", |w| w.0), mark, 15.0, 400, p.c.text),
        }
        r.cut_left(12.0);
        p.left(&text, r, 14.0, 500, p.c.text);
    }
}

/// It looks like a field, and brings the one of Start.
fn search(p: &Pen, a: Rect) -> Vec<(Rect, Tap)> {
    let a = a.inset(1.0, 8.0);
    let round = a.h / 2.0;
    p.p.fill(a, round, p.c.tint.0);
    p.p.stroke(a, round, 1.0, p.c.rim.alpha(p.c.rim.a * 0.6));
    let mut r = a;
    let mark = r.cut_left(a.h).center(a.h - 16.0, a.h - 16.0);
    p.p.fill(mark, mark.h / 2.0, p.c.accent);
    p.p.icon('\u{E721}', mark, 16.0, p.c.on_accent);
    r.cut_right(18.0);
    p.p.text(tr("Search apps, files and the web"), r, TextStyle { size: 15.0, weight: 500, align: Align::Left, color: p.c.dim, wrap: false });
    vec![(a, Tap::Search)]
}

/// So many of them are looked for.
pub const SWATCHES: usize = 5;
fn colours(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    if f.swatches.is_empty() {
        p.say(tr("Nothing here yet"), a);
        return vec![];
    }
    let names = a.cut_bottom(22.0);
    let n = f.swatches.len();
    let cells = a.columns(n, 8.0);
    let mut out = vec![];
    for (i, (c, r)) in f.swatches.iter().zip(cells).enumerate() {
        let round = (r.w.min(r.h) / 2.0).min(20.0);
        p.p.fill(r, round, *c);
        p.p.stroke(r.inset(0.5, 0.5), round, 1.0, p.c.rim);
        if f.taken == Some(i) {
            p.p.icon('\u{E73E}', r, 18.0, if c.contrast(Color::WHITE) >= 3.0 { Color::WHITE } else { Color::BLACK });
        }
        let hex = c.hex();
        p.center(&hex[1..].to_uppercase(), rect(r.x - 4.0, names.y + 4.0, r.w + 8.0, names.h - 4.0), 11.5, 600, p.c.dim);
        out.push((Rect { h: r.h + names.h, ..r }, Tap::Swatch(i)));
    }
    out
}

/// The moon as it looks tonight, and when it is full and new again.
fn night(p: &Pen, mut a: Rect, f: &Facts) {
    let now = skew_platform::util::now();
    let share = moon(now);
    let r = (a.h / 2.0).min(44.0);
    let left = a.cut_left(r * 2.0);
    disc(p, left.cx(), left.cy(), r, share, f.place.is_some_and(|w| w.0 < 0.0));
    a.cut_left(20.0);
    let mut a = a.center(a.w, 78.0);
    p.left(&i18n::percent(((1.0 - (share * std::f32::consts::TAU).cos()) * 50.0).round()), a.cut_top(34.0), 26.0, 600, p.c.text);
    let (new, full) = moons(now);
    let mut rows = [(full, tr("Full moon")), (new, tr("New moon"))];
    rows.sort_by_key(|r| r.0);
    for (days, name) in rows {
        let mut r = a.cut_top(22.0);
        let when = if days == 0 { tr("Today").to_string() } else { i18n::plural(days as u64, "day", "days") };
        let w = p.p.measure(&when, 13.0, 600) + 6.0;
        p.right(&when, r.cut_right(w), 13.0, 600, if days == 0 { p.c.accent } else { p.c.text });
        p.left(name, r, 13.0, 500, p.c.dim);
    }
}

fn charge(p: &Pen, a: Rect, f: &Facts) {
    let Some(b) = f.battery else { return p.say(tr("No battery"), a) };
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0 - 6.0);
    let col = if b.percent <= 15 && !b.plugged { p.c.bad } else { p.c.accent };
    p.p.ring(x, y, r, 11.0, b.percent as f32 / 100.0, col, p.c.track);
    p.center(&i18n::percent(b.percent), rect(x - r, y - 24.0, r * 2.0, 38.0), 29.0, 600, p.c.text);
    let low = rect(x - r, y + 14.0, r * 2.0, 20.0);
    match b.minutes {
        _ if b.plugged => p.p.icon('\u{E945}', low, 14.0, p.c.accent),
        Some(m) => p.center(&i18n::span(m as i64 * 60), low, 12.5, 500, p.c.dim),
        None => {}
    }
}

fn stopwatch(p: &Pen, mut a: Rect, f: &Facts) -> Vec<(Rect, Tap)> {
    let runs = f.watch.since.is_some();
    let secs = f.watch.total().as_secs() as i64;
    let mut keys = a.cut_right(88.0).center(88.0, 40.0);
    let (go, zero) = (keys.cut_left(40.0), keys.cut_right(40.0));
    a.cut_right(10.0);
    let t = skew_core::date::countdown(secs);
    let size = (46.0 * a.w / p.p.measure(&t, 46.0, 600).max(1.0)).min(46.0);
    p.left(&t, a, size, 600, p.c.text);
    p.p.fill(go, 20.0, p.c.accent);
    p.p.icon(if runs { '\u{E769}' } else { '\u{E768}' }, go, 15.0, p.c.on_accent);
    p.p.fill(zero, 20.0, p.c.track);
    p.p.icon('\u{E72C}', zero, 14.0, if secs > 0 { p.c.text } else { p.c.faint });
    vec![(go, Tap::Watch), (zero, Tap::Zero)]
}

fn display(p: &Pen, mut a: Rect, f: &Facts) {
    let h = a.h / f.screens.len().clamp(1, 3) as f32;
    // One alone has room for large numbers.
    let big = if f.screens.len() == 1 { 24.0 } else { 15.0 };
    for s in f.screens.iter().take(3) {
        let mut r = a.cut_top(h);
        let mark = r.cut_left(24.0);
        p.p.icon('\u{E7F4}', mark, 18.0, p.c.accent);
        r.cut_left(14.0);
        let mut r = r.center(r.w, big * 1.4 + 20.0);
        p.left(&format!("{} × {}", s.size.0, s.size.1), r.cut_top(big * 1.4), big, 600, p.c.text);
        let scale = i18n::percent((s.scale * 100.0).round());
        p.left(&if s.hertz > 1 { format!("{} Hz  ·  {scale}", s.hertz) } else { scale }, r, 13.0, 500, p.c.dim);
    }
}

/// All 24 hours around, noon at the top, and the part of them that is light.
fn round(p: &Pen, a: Rect, f: &Facts) {
    let m = minutes(f.now);
    let (x, y, r) = (a.cx(), a.cy(), a.w.min(a.h) / 2.0 - 8.0);
    let share = |m: f64| (m / 1440.0 - 0.5) as f32;
    let at = |m: f64, r: f32| {
        let (s, c) = (share(m) * std::f32::consts::TAU).sin_cos();
        (x + r * s, y - r * c)
    };
    p.p.circle(x, y, r + 7.0, if p.c.dark { Color::BLACK.alpha(0.26) } else { Color::WHITE.alpha(0.42) });
    p.p.arc(x, y, r - 4.0, 10.0, 0.0, 1.0, p.c.track);
    if let Some((rise, set)) = daylight(f) {
        p.p.arc(x, y, r - 4.0, 10.0, share(rise), share(set), p.c.accent.alpha(0.55));
    }
    for h in 0..24 {
        let (tx, ty) = at(h as f64 * 60.0, r - 18.0);
        p.p.circle(tx, ty, if h % 6 == 0 { 1.9 } else { 0.9 }, if h % 6 == 0 { p.c.dim } else { p.c.faint });
    }
    let (hx, hy) = at(m as f64, r - 4.0);
    p.p.circle(hx, hy, 9.0, p.c.accent);
    p.p.circle(hx, hy, 3.6, p.c.on_accent);
    let t = clock(m, f.h24);
    let (big, small) = t.split_once(' ').unwrap_or((&t, ""));
    p.center(big, rect(x - r, y - 27.0, r * 2.0, 44.0), 36.0, 600, p.c.text);
    let low = if small.is_empty() { i18n::capital(i18n::weekday(Date::of(f.now).weekday())) } else { small.to_string() };
    p.center(&low, rect(x - r, y + 16.0, r * 2.0, 20.0), 13.0, 500, p.c.dim);
}

fn date(p: &Pen, mut a: Rect, f: &Facts) {
    let d = Date::of(f.now);
    p.center(&i18n::capital(i18n::weekday(d.weekday())), a.cut_top(24.0), 16.0, 600, p.c.accent);
    p.center(&i18n::capital(&i18n::month_year(d)), a.cut_bottom(22.0), 13.5, 500, p.c.dim);
    p.center(&d.d.to_string(), a, 96.0, 700, p.c.text);
}

/// What it feels like, wind, humidity, and whether it will rain within the hour.
fn air(p: &Pen, a: Rect, f: &Facts) {
    let Some(w) = &f.weather else {
        return p.say(if f.town.is_empty() { tr("Choose a town in the settings of Skew") } else { tr("No weather right now") }, a);
    };
    let hour = (minutes(f.now) / 60) as u8;
    let rain = w.hours.iter().find(|h| h.0 == hour).or(w.hours.first()).map_or(0.0, |h| h.3);
    let all = [
        (tr("Feels like"), degrees(f, w.feels)),
        (tr("Wind"), format!("{:.0} {}", w.wind, tr("km/h"))),
        (tr("Humidity"), i18n::percent(w.humidity.round())),
        (tr("Rain"), i18n::percent((rain * 100.0).round())),
    ];
    let cols = a.columns(2, 16.0);
    for (i, (name, v)) in all.iter().enumerate() {
        let c = cols[i % 2];
        let mut r = rect(c.x, a.y + (i / 2) as f32 * a.h / 2.0, c.w, a.h / 2.0).center(c.w, 46.0);
        p.mark(r.x, r.cy(), 34.0);
        r.cut_left(18.0);
        p.left(name, r.cut_top(18.0), 12.5, 500, p.c.dim);
        p.left(v, r, 20.0, 600, p.c.text);
    }
}
