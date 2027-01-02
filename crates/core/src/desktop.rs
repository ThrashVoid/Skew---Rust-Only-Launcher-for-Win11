//! The layer behind the icons of the desktop: which wallpaper lives where, which widgets lie on it, and when all of
//! that has to stand still. `desktop.toml` in the folder of the profile.
use crate::date::Date;
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What we draw ourselves, by the name it has in the settings and the one people read.
pub const SCENES: [(&str, &str); 4] = [("folds", "Folds"), ("ridges", "Ridges"), ("snow", "Snowfall"), ("ink", "Ink")];
pub const VIDEOS: [&str; 8] = ["mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg"];
pub const PICTURES: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "webp", "tif", "jxl"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The picture of Windows; nothing of ours lies over it.
    Windows,
    Scene(String),
    Video(String),
    Gif(String),
    Picture(String),
}
impl Source {
    /// `scene:folds`, or the path of a file.
    pub fn parse(s: &str) -> Source {
        if let Some(n) = s.strip_prefix("scene:") {
            return if SCENES.iter().any(|x| x.0 == n) { Source::Scene(n.into()) } else { Source::Windows };
        }
        let end = s.rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
        match end.as_str() {
            "gif" => Source::Gif(s.into()),
            e if VIDEOS.contains(&e) => Source::Video(s.into()),
            e if PICTURES.contains(&e) => Source::Picture(s.into()),
            _ => Source::Windows,
        }
    }
    pub fn moves(&self) -> bool {
        matches!(self, Source::Scene(_) | Source::Video(_) | Source::Gif(_))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// Covers the screen; what is too much is cut off.
    #[default]
    Fill,
    /// All of it can be seen, with bars where it does not reach.
    Fit,
    Stretch,
    /// In its own size.
    Center,
}
impl Fit {
    pub const ALL: [Fit; 4] = [Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center];
    /// Where a picture of size `w`×`h` lies on a screen.
    pub fn place(self, (w, h): (f32, f32), screen: (f32, f32)) -> Rect {
        let (w, h) = (w.max(1.0), h.max(1.0));
        let (kx, ky) = (screen.0 / w, screen.1 / h);
        let (kx, ky) = match self {
            Fit::Fill => (kx.max(ky), kx.max(ky)),
            Fit::Fit => (kx.min(ky), kx.min(ky)),
            Fit::Stretch => (kx, ky),
            Fit::Center => (1.0, 1.0),
        };
        let (w, h) = (w * kx, h * ky);
        rect((screen.0 - w) / 2.0, (screen.1 - h) / 2.0, w, h)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OnBattery {
    #[default]
    Pause,
    /// Fewer frames.
    Less,
    Go,
}
impl OnBattery {
    pub const ALL: [OnBattery; 3] = [OnBattery::Pause, OnBattery::Less, OnBattery::Go];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Play {
    pub on_battery: OnBattery,
    /// At most this many frames in a second; 0 takes the video as it is.
    pub frames: u32,
    pub speed: f32,
    /// These four from -1 to 1, with 0 for no change.
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub hue: f32,
    /// Of pictures and videos: softer or sharper, also from -1 to 1.
    pub sharpness: f32,
    /// Pictures and videos are turned to the right this often, by 90°.
    pub turn: u8,
}
impl Default for Play {
    fn default() -> Self {
        Play { on_battery: OnBattery::Pause, frames: 0, speed: 1.0, brightness: 0.0, contrast: 0.0, saturation: 0.0, hue: 0.0, sharpness: 0.0, turn: 0 }
    }
}
impl Play {
    /// The size of a picture once it is turned.
    pub fn turned(&self, (w, h): (f32, f32)) -> (f32, f32) {
        if self.turn % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// Milliseconds a frame has to stay, at least.
    pub fn least(&self, less: bool) -> f64 {
        let n = match (self.frames, less) {
            (0, false) => return 0.0,
            (0, true) => 15,
            (n, true) => n.min(15),
            (n, false) => n,
        };
        1000.0 / n as f64
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Clock,
    Dial,
    Dots,
    Calendar,
    Weather,
    Music,
    Todo,
    Year,
    Battery,
    System,
    Hands,
    Tall,
    Binary,
    Week,
    Gone,
    Sky,
    Hours,
    Record,
    Levels,
    Volume,
    Mixer,
    Outputs,
    Focus,
    Until,
    Note,
    Habit,
    Rings,
    Cores,
    Network,
    Disks,
    Programs,
    Agenda,
    Screen,
    Photo,
    Code,
    Flip,
    World,
    Lyrics,
    Folder,
    Machine,
    Words,
    Clips,
    Switches,
    Quote,
    Apps,
    Rates,
    Day,
    Search,
    Colours,
    Moon,
    Charge,
    Stopwatch,
    Display,
    Round,
    Date,
    Air,
}
impl Kind {
    pub const ALL: [Kind; 56] = [
        Kind::Clock,
        Kind::Dial,
        Kind::Dots,
        Kind::Calendar,
        Kind::Weather,
        Kind::Music,
        Kind::Todo,
        Kind::Year,
        Kind::Battery,
        Kind::System,
        Kind::Hands,
        Kind::Tall,
        Kind::Binary,
        Kind::Week,
        Kind::Gone,
        Kind::Sky,
        Kind::Hours,
        Kind::Record,
        Kind::Levels,
        Kind::Volume,
        Kind::Mixer,
        Kind::Outputs,
        Kind::Focus,
        Kind::Until,
        Kind::Note,
        Kind::Habit,
        Kind::Rings,
        Kind::Cores,
        Kind::Network,
        Kind::Disks,
        Kind::Programs,
        Kind::Agenda,
        Kind::Screen,
        Kind::Photo,
        Kind::Code,
        Kind::Flip,
        Kind::World,
        Kind::Lyrics,
        Kind::Folder,
        Kind::Machine,
        Kind::Words,
        Kind::Clips,
        Kind::Switches,
        Kind::Quote,
        Kind::Apps,
        Kind::Rates,
        Kind::Day,
        Kind::Search,
        Kind::Colours,
        Kind::Moon,
        Kind::Charge,
        Kind::Stopwatch,
        Kind::Display,
        Kind::Round,
        Kind::Date,
        Kind::Air,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Clock => "Clock",
            Kind::Dial => "Dial",
            Kind::Dots => "Dot clock",
            Kind::Calendar => "Calendar",
            Kind::Weather => "Weather",
            Kind::Music => "Now playing",
            Kind::Todo => "To-do",
            Kind::Year => "Year",
            Kind::Battery => "Battery",
            Kind::System => "System",
            Kind::Hands => "Analog clock",
            Kind::Tall => "Tall clock",
            Kind::Binary => "Binary clock",
            Kind::Week => "Week",
            Kind::Gone => "Time gone by",
            Kind::Sky => "Sun and moon",
            Kind::Hours => "Next hours",
            Kind::Record => "Record",
            Kind::Levels => "Sound bars",
            Kind::Volume => "Volume",
            Kind::Mixer => "Volume of apps",
            Kind::Outputs => "Sound output",
            Kind::Focus => "Focus timer",
            Kind::Until => "Countdown",
            Kind::Note => "Note",
            Kind::Habit => "Habit",
            Kind::Rings => "Rings",
            Kind::Cores => "Processor cores",
            Kind::Network => "Network",
            Kind::Disks => "Disks",
            Kind::Programs => "Busiest programs",
            Kind::Agenda => "Next events",
            Kind::Screen => "Screen time",
            Kind::Photo => "Photo",
            Kind::Code => "GitHub year",
            Kind::Flip => "Flip clock",
            Kind::World => "World clock",
            Kind::Lyrics => "Lyrics",
            Kind::Folder => "Folder",
            Kind::Machine => "This computer",
            Kind::Words => "Clock in words",
            Kind::Clips => "Clipboard",
            Kind::Switches => "Quick switches",
            Kind::Quote => "Quote",
            Kind::Apps => "App dock",
            Kind::Rates => "Exchange rates",
            Kind::Day => "My day",
            Kind::Search => "Search",
            Kind::Colours => "Colours of the wallpaper",
            Kind::Moon => "Moon",
            Kind::Charge => "Battery ring",
            Kind::Stopwatch => "Stopwatch",
            Kind::Display => "Display",
            Kind::Round => "Day ring",
            Kind::Date => "Date",
            Kind::Air => "Weather in detail",
        }
    }
    /// It looks best without a plate.
    pub fn bare(self) -> bool {
        matches!(
            self,
            Kind::Clock | Kind::Dial | Kind::Dots | Kind::Hands | Kind::Tall | Kind::Record | Kind::Levels | Kind::Photo | Kind::Flip | Kind::Lyrics | Kind::Words | Kind::Quote | Kind::Round
        )
    }
    /// In units of the design, before the size somebody has chosen.
    pub fn size(self) -> (f32, f32) {
        match self {
            Kind::Clock => (380.0, 170.0),
            Kind::Dial => (190.0, 190.0),
            Kind::Dots => (300.0, 130.0),
            Kind::Calendar => (270.0, 270.0),
            Kind::Weather => (300.0, 170.0),
            Kind::Music => (340.0, 130.0),
            Kind::Todo => (270.0, 220.0),
            Kind::Year => (330.0, 150.0),
            Kind::Battery => (180.0, 84.0),
            Kind::System => (300.0, 110.0),
            Kind::Hands => (190.0, 190.0),
            Kind::Tall => (170.0, 250.0),
            Kind::Binary => (210.0, 130.0),
            Kind::Week => (380.0, 96.0),
            Kind::Gone => (290.0, 170.0),
            Kind::Sky => (330.0, 170.0),
            Kind::Hours => (360.0, 150.0),
            Kind::Record => (220.0, 220.0),
            Kind::Levels => (260.0, 110.0),
            Kind::Volume => (270.0, 70.0),
            Kind::Mixer => (300.0, 200.0),
            Kind::Outputs => (290.0, 170.0),
            Kind::Focus => (230.0, 230.0),
            Kind::Until => (250.0, 130.0),
            Kind::Note => (250.0, 190.0),
            Kind::Habit => (300.0, 120.0),
            Kind::Rings => (300.0, 130.0),
            Kind::Cores => (270.0, 130.0),
            Kind::Network => (300.0, 150.0),
            Kind::Disks => (290.0, 150.0),
            Kind::Programs => (300.0, 190.0),
            Kind::Agenda => (290.0, 190.0),
            Kind::Screen => (290.0, 200.0),
            Kind::Photo => (280.0, 210.0),
            Kind::Code => (420.0, 140.0),
            Kind::Flip => (320.0, 170.0),
            Kind::World => (290.0, 210.0),
            Kind::Lyrics => (460.0, 170.0),
            Kind::Folder => (360.0, 250.0),
            Kind::Machine => (340.0, 200.0),
            Kind::Words => (400.0, 170.0),
            Kind::Clips => (300.0, 200.0),
            Kind::Switches => (310.0, 150.0),
            Kind::Quote => (420.0, 170.0),
            Kind::Apps => (420.0, 92.0),
            Kind::Rates => (300.0, 200.0),
            Kind::Day => (330.0, 200.0),
            Kind::Search => (360.0, 72.0),
            Kind::Colours => (320.0, 120.0),
            Kind::Moon => (300.0, 130.0),
            Kind::Charge => (170.0, 170.0),
            Kind::Stopwatch => (270.0, 120.0),
            Kind::Display => (270.0, 130.0),
            Kind::Round => (210.0, 210.0),
            Kind::Date => (190.0, 200.0),
            Kind::Air => (300.0, 150.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub kind: Kind,
    /// The name Windows has for the screen; empty is the main one.
    pub screen: String,
    /// How far it is through the room it has to move, 0 to 1. So it stays in its corner on any screen.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// On a plate, or drawn straight on the wallpaper.
    pub plate: bool,
    /// What a note says, what is counted down to, the name of a habit, the file of a photo, cities, a folder, apps, currencies.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The day that is counted down to, as `2027-01-31`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub until: String,
}
impl Default for Widget {
    fn default() -> Self {
        Widget { kind: Kind::Clock, screen: String::new(), x: 0.5, y: 0.2, scale: 1.0, plate: false, text: String::new(), until: String::new() }
    }
}
impl Widget {
    pub fn new(kind: Kind, x: f32, y: f32) -> Widget {
        Widget { kind, x, y, plate: !kind.bare(), ..Widget::default() }
    }
    /// Where it lies in the part of the screen that is free, in units of the design.
    pub fn place(&self, room: Rect) -> Rect {
        let (w, h) = self.kind.size();
        let (w, h) = (w * self.scale, h * self.scale);
        rect(room.x + (room.w - w).max(0.0) * self.x, room.y + (room.h - h).max(0.0) * self.y, w, h)
    }
    /// It was put there.
    pub fn put(&mut self, at: Rect, room: Rect) {
        let share = |v: f32, free: f32| if free > 0.5 { (v / free).clamp(0.0, 1.0) } else { 0.0 };
        (self.x, self.y) = (share(at.x - room.x, room.w - at.w), share(at.y - room.y, room.h - at.h));
    }
}

/// The sound of a video. Only the main screen has one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    /// 0 to 1. Without any the sound is not even read.
    pub volume: f32,
    /// Quiet while anything else can be heard.
    pub polite: bool,
}
impl Default for Sound {
    fn default() -> Self {
        Sound { volume: 0.0, polite: true }
    }
}

/// Wallpapers that take turns. Which one it is follows from the clock alone, so nothing has to be remembered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turns {
    /// Minutes for each; 0 for never.
    pub every: u32,
    pub shuffle: bool,
    pub items: Vec<String>,
}
impl Turns {
    pub const EVERY: [u32; 5] = [0, 10, 60, 360, 1440];
    /// Whose turn it is among `items`, those of ours that are there. `minute` counts on the clock of the user.
    pub fn now<'a>(&self, items: &[&'a str], minute: i64, skipped: i64) -> Option<&'a str> {
        if self.every == 0 || items.is_empty() {
            return None;
        }
        let n = items.len();
        let slot = minute.div_euclid(self.every as i64) + skipped;
        let (round, at) = (slot.div_euclid(n as i64), slot.rem_euclid(n as i64) as usize);
        if !self.shuffle || n < 3 {
            return Some(items[at]);
        }
        let mut order = shuffled(n, round);
        // The last of a round must not be the first of the next.
        if order[0] == shuffled(n, round - 1)[n - 1] {
            order.swap(0, 1);
        }
        Some(items[order[at]])
    }
}
fn shuffled(n: usize, seed: i64) -> Vec<usize> {
    let mut x = seed as u64;
    let mut next = || {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    };
    let mut v: Vec<_> = (0..n).collect();
    for i in (1..n).rev() {
        v.swap(i, (next() % (i as u64 + 1)) as usize);
    }
    v
}

/// The day somebody means with `24 December`, `tomorrow` or `2027-01-31`.
pub fn day(text: &str, today: Date) -> Option<Date> {
    let text = text.trim().to_lowercase();
    // Every entry has a title, and without a day it lands on the page that is open.
    let page = Date::new(1970, 1, 1);
    let quick = || crate::quickadd::parse(&format!("x {text}"), today, page).map(|e| e.day).filter(|d| *d != page);
    Date::parse(&text).or_else(|| named(&text, today)).or_else(quick)
}
/// With the name of the month, in the language of Skew or in English, and the year if it is not the next time.
fn named(text: &str, today: Date) -> Option<Date> {
    const ENGLISH: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let numbers: Vec<i32> = text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
    let year = numbers.iter().copied().find(|n| (1900..3000).contains(n));
    let mut small = numbers.iter().copied().filter(|n| (1..=31).contains(n));
    let month = if text.contains(['月', '월']) {
        small.next()
    } else {
        // Endings change with the case, and some write only the beginning.
        let is = |word: &str, name: &str| {
            let same = word.chars().zip(name.chars()).take_while(|(a, b)| a == b).count();
            same >= 3 && (same == word.chars().count() || same + 3 >= name.chars().count())
        };
        text.split(|c: char| !c.is_alphabetic()).find_map(|w| (1..=12).find(|m| is(w, &crate::i18n::month(*m as u8).to_lowercase()) || w.starts_with(ENGLISH[*m as usize - 1])))
    };
    let (m, d) = match month {
        Some(m) => (m, small.next()?),
        // `31.1.` is the day first, wherever people write it with dots.
        None if text.contains('.') && text.chars().all(|c| c.is_ascii_digit() || " .".contains(c)) => {
            let d = small.next()?;
            (small.next()?, d)
        }
        None => return None,
    };
    if m > 12 {
        return None;
    }
    let (m, d) = (m as u8, d as u8);
    let on = |y| Some(Date::new(y, m, d)).filter(|x| x.d <= x.month_len());
    match year {
        Some(y) => on(y),
        None => on(today.y).filter(|d| *d >= today).or_else(|| on(today.y + 1)),
    }
}

/// When the sun rises and sets on a day, in minutes after midnight of UTC. `None` where it does neither.
pub fn sun(day: Date, lat: f64, lon: f64) -> Option<(f64, f64)> {
    // The usual formulas of NOAA; good to a minute or two.
    let noon = (day.days() - Date::new(2000, 1, 1).days()) as f64 - lon / 360.0;
    let m = (357.5291 + 0.985_600_28 * noon).to_radians();
    let c = 1.9148 * m.sin() + 0.02 * (2.0 * m).sin() + 0.0003 * (3.0 * m).sin();
    let l = m + (c + 180.0 + 102.9372).to_radians();
    let transit = noon + 0.0053 * m.sin() - 0.0069 * (2.0 * l).sin();
    let decl = (l.sin() * 23.4397f64.to_radians().sin()).asin();
    let lat = lat.to_radians();
    let w = ((-0.833f64).to_radians().sin() - lat.sin() * decl.sin()) / (lat.cos() * decl.cos());
    if !(-1.0..=1.0).contains(&w) {
        return None;
    }
    // From days since noon of the first to minutes of this one.
    let minutes = |t: f64| (t - noon - lon / 360.0) * 1440.0 + 720.0;
    let half = w.acos().to_degrees() / 360.0;
    Some((minutes(transit - half), minutes(transit + half)))
}
/// How far the moon is through its round, 0 to 1: new, and full in the middle.
pub fn moon(utc: i64) -> f32 {
    // From a new moon on 6 January 2000, 18:14.
    (((utc - 947_182_440) as f64 / 86_400.0 / 29.530_588_853).rem_euclid(1.0)) as f32
}

/// In how many days it is new and full again.
pub fn moons(utc: i64) -> (i64, i64) {
    let at = moon(utc) as f64;
    let wait = |to: f64| ((to - at).rem_euclid(1.0) * 29.530_588_853).round() as i64;
    (wait(0.0), wait(0.5))
}

/// Let go here, it comes to lie in line with the others, the edges, the middle.
pub fn snap(mut r: Rect, others: &[Rect], room: Rect, reach: f32) -> Rect {
    const GAP: f32 = 16.0;
    let best = |lines: Vec<f32>, at: f32| lines.into_iter().filter(|l| (l - at).abs() <= reach).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(at);
    let (mut xs, mut ys) = (vec![room.x, room.right() - r.w, room.cx() - r.w / 2.0], vec![room.y, room.bottom() - r.h, room.cy() - r.h / 2.0]);
    for o in others {
        xs.extend([o.x, o.right() - r.w, o.cx() - r.w / 2.0, o.right() + GAP, o.x - GAP - r.w]);
        ys.extend([o.y, o.bottom() - r.h, o.cy() - r.h / 2.0, o.bottom() + GAP, o.y - GAP - r.h]);
    }
    (r.x, r.y) = (best(xs, r.x), best(ys, r.y));
    r.x = r.x.min(room.right() - r.w).max(room.x);
    r.y = r.y.min(room.bottom() - r.h).max(room.y);
    r
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub on: bool,
    /// For every screen that has none of its own.
    pub wallpaper: String,
    /// Instead of it while Windows is dark; empty for the same.
    pub dark: String,
    pub fit: Fit,
    /// Widgets cannot be moved.
    pub locked: bool,
    /// While SkewPlay plays, its moving cover and lyrics lie over the wallpaper.
    pub song: bool,
    /// What was chosen before, the newest first.
    pub library: Vec<String>,
    pub play: Play,
    pub sound: Sound,
    pub turns: Turns,
    pub screens: BTreeMap<String, String>,
    /// It stands still while one of these is open.
    pub rests: Vec<Rest>,
    pub widgets: Vec<Widget>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skins: Vec<Worn>,
}
/// A skin that lies on the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Worn {
    /// Its file, from the folder of skins on: `Clock\\Small.ini`.
    pub file: String,
    pub screen: String,
    /// As with widgets.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}
impl Default for Worn {
    fn default() -> Self {
        Worn { file: String::new(), screen: String::new(), x: 0.5, y: 0.5, scale: 1.0 }
    }
}
/// An app the wallpaper makes room for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    /// The name of its file, without the folder, because updates of some apps move them.
    pub exe: String,
    pub name: String,
}
impl Rest {
    /// `path` is the file of a program that runs.
    pub fn is(&self, path: &str) -> bool {
        let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
        !file.is_empty() && file.to_lowercase() == self.exe.to_lowercase()
    }
}
impl Default for Desktop {
    fn default() -> Self {
        Desktop {
            on: false,
            wallpaper: "scene:folds".into(),
            dark: String::new(),
            fit: Fit::Fill,
            locked: false,
            song: false,
            library: vec![],
            play: Play::default(),
            sound: Sound::default(),
            turns: Turns::default(),
            screens: BTreeMap::new(),
            rests: vec![],
            widgets: vec![Widget::new(Kind::Clock, 0.5, 0.16)],
            skins: vec![],
        }
    }
}
impl Desktop {
    pub fn path(data: &Path) -> PathBuf {
        crate::profile::home(data).join("desktop.toml")
    }
    /// A small picture of what lies behind everything, for whoever needs its colours.
    pub fn still(data: &Path) -> PathBuf {
        crate::profile::home(data).join("desktop-still.png")
    }
    pub fn load(path: &Path) -> Desktop {
        let Some(t) = crate::store::read(path) else { return Desktop::default() };
        let mut d: Desktop = toml::from_str(&t).unwrap_or_else(|_| {
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
            Desktop::default()
        });
        d.repair();
        d
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::store::write_atomic(path, toml::to_string_pretty(self).map_err(std::io::Error::other)?.as_bytes())
    }
    fn repair(&mut self) {
        let ok = |v: &mut f32, a: f32, b: f32, or: f32| *v = if v.is_finite() { v.clamp(a, b) } else { or };
        let p = &mut self.play;
        ok(&mut p.speed, 0.1, 4.0, 1.0);
        for v in [&mut p.brightness, &mut p.contrast, &mut p.saturation, &mut p.hue, &mut p.sharpness] {
            ok(v, -1.0, 1.0, 0.0);
        }
        p.frames = p.frames.min(240);
        p.turn %= 4;
        self.rests.truncate(60);
        ok(&mut self.sound.volume, 0.0, 1.0, 0.0);
        self.turns.items.truncate(60);
        for w in &mut self.widgets {
            ok(&mut w.x, 0.0, 1.0, 0.5);
            ok(&mut w.y, 0.0, 1.0, 0.5);
            ok(&mut w.scale, 0.5, 2.5, 1.0);
        }
        for s in &mut self.skins {
            ok(&mut s.x, 0.0, 1.0, 0.5);
            ok(&mut s.y, 0.0, 1.0, 0.5);
            ok(&mut s.scale, 0.5, 4.0, 1.0);
        }
        self.skins.retain(|s| !s.file.is_empty());
        self.skins.truncate(60);
        // Room for each of them more than once; only a broken file has more.
        self.widgets.truncate(4 * Kind::ALL.len());
        self.library.truncate(60);
    }
    /// What belongs on this screen, with nothing taking turns.
    pub fn source(&self, screen: &str) -> Source {
        Source::parse(self.screens.get(screen).unwrap_or(&self.wallpaper))
    }
    /// What belongs on every screen that has none of its own, now. `there` says which files can be found.
    pub fn current(&self, minute: i64, skipped: i64, dark: bool, there: impl Fn(&str) -> bool) -> &str {
        let items: Vec<_> = self.turns.items.iter().map(|i| i.as_str()).filter(|i| there(i)).collect();
        self.turns.now(&items, minute, skipped).unwrap_or(if dark && !self.dark.is_empty() { &self.dark } else { &self.wallpaper })
    }
    /// A new widget where none lies yet, in the free part of the main screen.
    pub fn free(&self, kind: Kind, room: Rect) -> Widget {
        let taken: Vec<_> = self.widgets.iter().filter(|w| w.screen.is_empty()).map(|w| w.place(room)).collect();
        // Corners first, then along the edges, then the middle.
        const AT: [(f32, f32); 15] =
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.0), (0.5, 1.0), (0.0, 0.5), (1.0, 0.5), (0.25, 0.0), (0.75, 0.0), (0.25, 1.0), (0.75, 1.0), (0.5, 0.5), (0.25, 0.5), (0.75, 0.5)];
        let clash = |w: &Widget| {
            let r = w.place(room);
            let over = |a: f32, b: f32, c: f32, d: f32| (b.min(d) - a.max(c)).max(0.0);
            taken.iter().map(|t| over(r.x, r.right(), t.x, t.right()) * over(r.y, r.bottom(), t.y, t.bottom())).sum::<f32>()
        };
        let all = AT.map(|(x, y)| Widget::new(kind, x, y));
        all.into_iter().min_by(|a, b| clash(a).total_cmp(&clash(b))).unwrap_or_default()
    }
    /// Use this from now on, and remember it.
    pub fn choose(&mut self, what: &str, screen: Option<&str>) {
        match screen {
            Some(s) => {
                self.screens.insert(s.into(), what.into());
            }
            None => {
                self.wallpaper = what.into();
                self.screens.clear();
                // Whoever picks one wants to see that one.
                self.turns.every = 0;
                self.dark.clear();
            }
        }
        self.on = true;
        self.remember(what);
    }
    /// Keep a file in the list to choose from.
    pub fn remember(&mut self, what: &str) {
        if !what.is_empty() && !what.starts_with("scene:") {
            self.library.retain(|l| l != what);
            self.library.insert(0, what.into());
            self.library.truncate(60);
        }
    }
}

/// How much of a screen can be seen past the windows on it, 0 to 1. All in pixels.
pub fn seen(screen: Rect, windows: &[Rect]) -> f32 {
    const N: (usize, usize) = (48, 27);
    let near: Vec<_> = windows.iter().filter(|w| w.x < screen.right() && w.right() > screen.x && w.y < screen.bottom() && w.bottom() > screen.y).collect();
    if near.is_empty() {
        return 1.0;
    }
    let free = |i: usize| {
        let (x, y) = ((i % N.0) as f32 + 0.5, (i / N.0) as f32 + 0.5);
        let (x, y) = (screen.x + x / N.0 as f32 * screen.w, screen.y + y / N.1 as f32 * screen.h);
        !near.iter().any(|w| w.contains(x, y))
    };
    (0..N.0 * N.1).filter(|i| free(*i)).count() as f32 / (N.0 * N.1) as f32
}

/// What decides about moving, all at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment {
    /// The least there is of the desktop on this screen, 0 to 1.
    pub seen: f32,
    /// Something fills a whole screen, on this one or another.
    pub fullscreen: bool,
    /// An app is open that the wallpaper makes room for.
    pub app: bool,
    /// Locked, or the screens are off, or somebody else is signed in.
    pub away: bool,
    pub battery: bool,
    /// Windows saves energy.
    pub saver: bool,
    /// Windows shows no animations, or the screen is on another computer.
    pub calm: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Go,
    Less,
    Still,
}
/// Less than this of the desktop is not worth moving for.
pub const SLIVER: f32 = 0.06;
pub fn pace(m: Moment, on_battery: OnBattery) -> Pace {
    if m.away || m.fullscreen || m.app || m.calm || m.seen < SLIVER || m.saver {
        return Pace::Still;
    }
    match (m.battery, on_battery) {
        (false, _) | (true, OnBattery::Go) => Pace::Go,
        (true, OnBattery::Less) => Pace::Less,
        (true, OnBattery::Pause) => Pace::Still,
    }
}
/// After standing still for this long everything that costs memory goes, and a picture takes its place.
pub const SLEEP: Duration = Duration::from_secs(8);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_moon_comes_around() {
        // A new moon on 6 January 2000, a full one on 21 January.
        let new = 947_182_440;
        assert_eq!(moons(new), (0, 15));
        assert_eq!(moons(new + 10 * 86_400), (20, 5));
        assert_eq!(moons(new + 20 * 86_400).0, 10);
    }
    #[test]
    fn a_desktop_with_one_of_each_widget_keeps_them_all() {
        let mut d = Desktop { widgets: Kind::ALL.map(|kind| Widget { kind, ..Widget::default() }).into(), ..Desktop::default() };
        d.repair();
        assert_eq!(d.widgets.len(), Kind::ALL.len());
    }
    #[test]
    fn what_a_name_means() {
        assert_eq!(Source::parse("scene:folds"), Source::Scene("folds".into()));
        assert_eq!(Source::parse("scene:gone"), Source::Windows);
        assert_eq!(Source::parse(r"C:\a.b\Sea.MP4"), Source::Video(r"C:\a.b\Sea.MP4".into()));
        assert_eq!((Source::parse(""), Source::parse(r"C:\x.exe"), Source::parse("gif")), (Source::Windows, Source::Windows, Source::Windows));
        assert!(Source::parse("a.gif").moves() && !Source::parse("a.png").moves());
        assert!(SCENES.iter().all(|s| Source::parse(&format!("scene:{}", s.0)).moves()));
    }
    #[test]
    fn pictures_lie_where_they_should() {
        let s = (1920.0, 1080.0);
        assert_eq!(Fit::Fill.place((1000.0, 1000.0), s), rect(0.0, -420.0, 1920.0, 1920.0));
        assert_eq!(Fit::Fit.place((1000.0, 1000.0), s), rect(420.0, 0.0, 1080.0, 1080.0));
        assert_eq!(Fit::Stretch.place((10.0, 10.0), s), rect(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(Fit::Center.place((1000.0, 1000.0), s), rect(460.0, 40.0, 1000.0, 1000.0));
    }
    #[test]
    fn covered_or_not() {
        let s = rect(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(seen(s, &[]), 1.0);
        assert_eq!(seen(s, &[rect(1920.0, 0.0, 1920.0, 1080.0)]), 1.0, "it is on the next screen");
        assert_eq!(seen(s, &[rect(-8.0, -8.0, 1936.0, 1096.0)]), 0.0);
        // Two halves beside each other cover it as well.
        assert_eq!(seen(s, &[rect(0.0, 0.0, 960.0, 1080.0), rect(960.0, 0.0, 960.0, 1080.0)]), 0.0);
        let half = seen(s, &[rect(0.0, 0.0, 960.0, 1080.0), rect(100.0, 100.0, 500.0, 500.0)]);
        assert!((half - 0.5).abs() < 0.03, "{half}");
        // A maximised window leaves only the taskbar.
        assert!(seen(s, &[rect(0.0, 0.0, 1920.0, 1032.0)]) < SLIVER);
    }
    #[test]
    fn it_stands_still_when_nobody_looks() {
        let m = Moment { seen: 1.0, ..Moment::default() };
        assert_eq!(pace(m, OnBattery::Pause), Pace::Go);
        for bad in [Moment { away: true, ..m }, Moment { fullscreen: true, ..m }, Moment { app: true, ..m }, Moment { seen: 0.01, ..m }, Moment { saver: true, ..m }, Moment { calm: true, ..m }] {
            assert_eq!(pace(bad, OnBattery::Go), Pace::Still, "{bad:?}");
        }
        let b = Moment { battery: true, ..m };
        assert_eq!(OnBattery::ALL.map(|o| pace(b, o)), [Pace::Still, Pace::Less, Pace::Go]);
    }
    #[test]
    fn apps_it_makes_room_for() {
        let r = Rest { exe: "Blender.exe".into(), name: "Blender".into() };
        assert!(r.is(r"C:\Program Files\Blender 5\blender.exe") && r.is("BLENDER.EXE"));
        assert!(!r.is(r"C:\blender.exe\other.exe") && !r.is("") && !Rest::default().is(""));
        let d = Desktop { rests: vec![r], play: Play { turn: 7, sharpness: 9.0, ..Play::default() }, ..Desktop::default() };
        let mut back: Desktop = toml::from_str(&toml::to_string_pretty(&d).unwrap()).unwrap();
        back.repair();
        assert_eq!((back.rests, back.play.turn, back.play.sharpness), (d.rests, 3, 1.0));
    }
    #[test]
    fn days_as_people_write_them() {
        let t = Date::new(2026, 12, 27);
        for (s, d) in [
            ("2027-01-31", Some((2027, 1, 31))),
            ("tomorrow", Some((2026, 12, 28))),
            ("24 December", Some((2027, 12, 24))),
            ("24 December 2028", Some((2028, 12, 24))),
            ("dec 3", Some((2027, 12, 3))),
            ("30 dec", Some((2026, 12, 30))),
            ("30 feb", None),
            ("12月24日", Some((2027, 12, 24))),
            ("Monday, 31 January 2028", Some((2028, 1, 31))),
            ("31.1.", Some((2027, 1, 31))),
            ("", None),
            ("soon", None),
        ] {
            assert_eq!(day(s, t), d.map(|(y, m, d)| Date::new(y, m, d)), "{s}");
        }
    }
    #[test]
    fn everybody_has_a_turn() {
        let items = ["a", "b", "c", "d", "e"];
        let mut t = Turns { every: 10, shuffle: false, items: vec![] };
        assert_eq!([0, 9, 10, 49, 50].map(|m| t.now(&items, m, 0).unwrap()), ["a", "a", "b", "e", "a"]);
        assert_eq!((t.now(&items, 0, 1), t.now(&items, 0, -1), t.now(&[], 5, 0)), (Some("b"), Some("e"), None));
        t.shuffle = true;
        let all: Vec<_> = (0..500).map(|i| t.now(&items, i * 10, 0).unwrap()).collect();
        for round in all.chunks(5) {
            let mut r = round.to_vec();
            r.sort();
            assert_eq!(r, items);
        }
        assert!(all.windows(2).all(|w| w[0] != w[1]), "never the same twice in a row");
        assert!(all.chunks(5).any(|r| r != items));
        t.every = 0;
        assert_eq!(t.now(&items, 5, 0), None);
    }
    #[test]
    fn turns_come_before_the_dark_one() {
        let mut d = Desktop { dark: "scene:ink".into(), ..Desktop::default() };
        assert_eq!((d.current(0, 0, false, |_| true), d.current(0, 0, true, |_| true)), ("scene:folds", "scene:ink"));
        d.turns = Turns { every: 10, shuffle: false, items: vec!["gone.mp4".into(), "scene:snow".into()] };
        assert_eq!(d.current(0, 0, true, |f| f != "gone.mp4"), "scene:snow");
        assert_eq!(d.current(0, 0, true, |_| false), "scene:ink");
        d.choose("scene:ridges", None);
        assert_eq!(d.current(0, 0, true, |_| true), "scene:ridges");
    }
    #[test]
    fn the_sun_and_the_moon() {
        let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() < 4.0 && (b - d).abs() < 4.0;
        // London at midsummer: 3:43 and 20:21 UTC. Delhi on new year's day: 1:44 and 12:05 UTC.
        let l = sun(Date::new(2024, 6, 20), 51.51, -0.13).unwrap();
        assert!(near(l, (223.0, 1221.0)), "{l:?}");
        let d = sun(Date::new(2024, 1, 1), 28.61, 77.21).unwrap();
        assert!(near(d, (104.0, 725.0)), "{d:?}");
        assert_eq!(sun(Date::new(2024, 6, 20), 78.2, 15.6), None);
        // Full on 25 January 2024, 17:54, and new on 8 April 2024, 18:21.
        assert!((moon(1_706_205_240) - 0.5).abs() < 0.03);
        let n = moon(1_712_600_460);
        assert!(!(0.03..0.97).contains(&n), "{n}");
    }
    #[test]
    fn frames_have_their_time() {
        let p = Play { frames: 30, ..Play::default() };
        assert_eq!((Play::default().least(false), p.least(false).round(), p.least(true).round()), (0.0, 33.0, 67.0));
    }
    #[test]
    fn widgets_keep_their_corner() {
        let (a, b) = (rect(0.0, 0.0, 1920.0, 1080.0), rect(0.0, 0.0, 1280.0, 720.0));
        let mut w = Widget::new(Kind::Dial, 0.0, 0.0);
        w.put(rect(1730.0, 890.0, 190.0, 190.0), a);
        assert_eq!((w.x, w.y), (1.0, 1.0));
        assert_eq!(w.place(b), rect(1090.0, 530.0, 190.0, 190.0));
        w.put(rect(300.0, 200.0, 190.0, 190.0), a);
        let r = w.place(a);
        assert!((r.x - 300.0).abs() < 0.01 && (r.y - 200.0).abs() < 0.01);
        // Larger than the screen: it starts at the edge.
        assert_eq!(w.place(rect(0.0, 0.0, 100.0, 100.0)).x, 0.0);
    }
    #[test]
    fn they_line_up() {
        let room = rect(0.0, 0.0, 1000.0, 800.0);
        let other = rect(300.0, 300.0, 200.0, 100.0);
        // Below it, in line on the left.
        assert_eq!(snap(rect(306.0, 411.0, 150.0, 80.0), &[other], room, 10.0), rect(300.0, 416.0, 150.0, 80.0));
        // Far from everything it stays where it is.
        assert_eq!(snap(rect(700.0, 100.0, 150.0, 80.0), &[other], room, 10.0), rect(700.0, 100.0, 150.0, 80.0));
        // It cannot leave.
        assert_eq!(snap(rect(-500.0, 5000.0, 150.0, 80.0), &[], room, 10.0), rect(0.0, 720.0, 150.0, 80.0));
    }
    #[test]
    fn settings_survive() {
        let p = std::env::temp_dir().join(format!("skew-desktop-{}.toml", std::process::id()));
        let mut d = Desktop::default();
        d.choose(r"C:\Sea.mp4", None);
        d.choose(r"C:\Wood.png", Some(r"\\.\DISPLAY2"));
        d.widgets.push(Widget::new(Kind::Music, 1.0, 0.5));
        d.save(&p).unwrap();
        let l = Desktop::load(&p);
        assert_eq!(l, d);
        assert_eq!((l.source(r"\\.\DISPLAY1"), l.source(r"\\.\DISPLAY2")), (Source::Video(r"C:\Sea.mp4".into()), Source::Picture(r"C:\Wood.png".into())));
        assert_eq!(l.library, [r"C:\Wood.png", r"C:\Sea.mp4"]);
        std::fs::write(&p, "on = true\n[play]\nspeed = nan\nbrightness = 9.0\n[[widgets]]\nkind = \"dial\"\nx = 7.0").unwrap();
        let l = Desktop::load(&p);
        assert_eq!((l.on, l.play.speed, l.play.brightness, l.widgets[0].x), (true, 1.0, 1.0, 1.0));
        std::fs::write(&p, "on = [").unwrap();
        assert_eq!(Desktop::load(&p), Desktop::default());
        let _ = std::fs::remove_file(p.with_extension("broken.toml"));
        let _ = std::fs::remove_file(p);
    }
    #[test]
    fn new_widgets_find_free_places() {
        let room = rect(20.0, 20.0, 1880.0, 960.0);
        let mut d = Desktop::default();
        for k in Kind::ALL.into_iter().take(10) {
            let w = d.free(k, room);
            let r = w.place(room);
            let over = d.widgets.iter().map(|o| o.place(room)).filter(|o| r.x < o.right() && o.x < r.right() && r.y < o.bottom() && o.y < r.bottom()).count();
            assert_eq!(over, 0, "{k:?}");
            d.widgets.push(w);
        }
    }
}
