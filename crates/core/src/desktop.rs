//! The layer behind the icons of the desktop: which wallpaper lives where, which widgets lie on it, and when all of
//! that has to stand still. `desktop.toml` in the folder of the profile.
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
}
impl Default for Play {
    fn default() -> Self {
        Play { on_battery: OnBattery::Pause, frames: 0, speed: 1.0, brightness: 0.0, contrast: 0.0, saturation: 0.0, hue: 0.0 }
    }
}
impl Play {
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
}
impl Kind {
    pub const ALL: [Kind; 10] = [Kind::Clock, Kind::Dial, Kind::Dots, Kind::Calendar, Kind::Weather, Kind::Music, Kind::Todo, Kind::Year, Kind::Battery, Kind::System];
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
        }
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
}
impl Default for Widget {
    fn default() -> Self {
        Widget { kind: Kind::Clock, screen: String::new(), x: 0.5, y: 0.2, scale: 1.0, plate: false }
    }
}
impl Widget {
    pub fn new(kind: Kind, x: f32, y: f32) -> Widget {
        Widget { kind, x, y, plate: !matches!(kind, Kind::Clock | Kind::Dial | Kind::Dots), ..Widget::default() }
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
    pub fit: Fit,
    /// Widgets cannot be moved.
    pub locked: bool,
    /// What was chosen before, the newest first.
    pub library: Vec<String>,
    pub play: Play,
    pub screens: BTreeMap<String, String>,
    pub widgets: Vec<Widget>,
}
impl Default for Desktop {
    fn default() -> Self {
        Desktop {
            on: false,
            wallpaper: "scene:folds".into(),
            fit: Fit::Fill,
            locked: false,
            library: vec![],
            play: Play::default(),
            screens: BTreeMap::new(),
            widgets: vec![Widget::new(Kind::Clock, 0.5, 0.16)],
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
        for v in [&mut p.brightness, &mut p.contrast, &mut p.saturation, &mut p.hue] {
            ok(v, -1.0, 1.0, 0.0);
        }
        p.frames = p.frames.min(240);
        for w in &mut self.widgets {
            ok(&mut w.x, 0.0, 1.0, 0.5);
            ok(&mut w.y, 0.0, 1.0, 0.5);
            ok(&mut w.scale, 0.5, 2.5, 1.0);
        }
        self.widgets.truncate(40);
        self.library.truncate(60);
    }
    /// What belongs on this screen.
    pub fn source(&self, screen: &str) -> Source {
        Source::parse(self.screens.get(screen).unwrap_or(&self.wallpaper))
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
            }
        }
        self.on = true;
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
    if m.away || m.fullscreen || m.calm || m.seen < SLIVER || m.saver {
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
        for bad in [Moment { away: true, ..m }, Moment { fullscreen: true, ..m }, Moment { seen: 0.01, ..m }, Moment { saver: true, ..m }, Moment { calm: true, ..m }] {
            assert_eq!(pace(bad, OnBattery::Go), Pace::Still, "{bad:?}");
        }
        let b = Moment { battery: true, ..m };
        assert_eq!(OnBattery::ALL.map(|o| pace(b, o)), [Pace::Still, Pace::Less, Pace::Go]);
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
        for k in Kind::ALL {
            let w = d.free(k, room);
            let r = w.place(room);
            let over = d.widgets.iter().map(|o| o.place(room)).filter(|o| r.x < o.right() && o.x < r.right() && r.y < o.bottom() && o.y < r.bottom()).count();
            assert_eq!(over, 0, "{k:?}");
            d.widgets.push(w);
        }
    }
}
