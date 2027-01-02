//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::{Color, Palette};
use crate::design::Design;
use crate::feeds::Town;
use crate::shortcut::Shortcuts;
use serde::{Deserialize, Serialize};
pub use skew_shapes::pixel::Skin;
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(
    /// When laptop mode is on. Without a battery it never is.
    When { OnBattery, Always, Never }
);
choice!(
    /// Whether VoidPad listens. `Auto`: where there is a touchpad.
    Listen { Auto, On, Off }
);
choice!(
    /// What is held for gestures on the touchpad.
    HoldKey { CapsLock, RightCtrl, RightAlt, RightShift, LeftCtrl, LeftAlt }
);
choice!(
    /// What swiping along one axis of the touchpad does.
    Swipe { Tracks, Volume, Nothing }
);
choice!(
    /// What tapping it does.
    Tap { PlayPause, Mute, Next, Previous, Nothing }
);
choice!(
    /// How round what Skew draws is.
    Corners { Round, Soft, Sharp }
);
choice!(
    /// Which end of the screen the row of islands is at.
    Align { Middle, Left, Right }
);
choice!(
    /// How much room something leaves.
    Room { Normal, Small, Large }
);
choice!(
    /// What stands under an app that is open.
    Marks { Lines, Dots, Hidden }
);
choice!(
    /// How long a bar that hides stays once the pointer has left it.
    Linger { Short, Second, Long }
);
choice!(
    /// What stands beside the time on the bar.
    Beside { Day, Date, Nothing }
);
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Corners {
    /// What the radius of a corner is multiplied by.
    pub fn factor(self) -> f32 {
        match self {
            Corners::Round => 1.0,
            Corners::Soft => 0.55,
            Corners::Sharp => 0.2,
        }
    }
}
impl Room {
    /// Between two islands.
    pub fn gap(self) -> f32 {
        match self {
            Room::Small => 3.0,
            Room::Normal => 8.0,
            Room::Large => 18.0,
        }
    }
    /// Between the bar and the edge of the screen.
    pub fn margin(self) -> f32 {
        match self {
            Room::Small => 2.0,
            Room::Normal => 8.0,
            Room::Large => 18.0,
        }
    }
    /// How large an icon becomes right under the pointer.
    pub fn growth(self) -> f32 {
        match self {
            Room::Small => 1.2,
            Room::Normal => 1.4,
            Room::Large => 1.7,
        }
    }
}
impl Linger {
    pub fn millis(self) -> u64 {
        match self {
            Linger::Short => 0,
            Linger::Second => 1000,
            Linger::Long => 3000,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub laptop: Laptop,
    pub voidpad: VoidPad,
    pub shortcuts: Shortcuts,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    /// A file in the folder of the profile; empty shows the first letter of the name.
    pub picture: String,
    /// The picture as it was chosen, and which part of it is shown.
    pub picture_whole: String,
    pub picture_part: crate::profile::View,
    pub size: Size,
    pub replace_taskbar: bool,
    /// Ask Explorer to leave once everything has started. It comes back when Skew ends.
    pub without_explorer: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    /// Ctrl+Shift+Esc opens our task manager.
    pub tasks_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    /// Our file manager opens pictures and videos in our own window.
    pub view_media: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The theme. Much of what follows is only for `Classic`, because the others bring their own.
    pub design: Design,
    /// What everything is made of.
    pub skin: Skin,
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    /// The icons of apps in black and white on dark.
    pub dark_icons: bool,
    pub corners: Corners,
    pub shadow: bool,
    /// The glass itself takes the colour, not only what lies on it.
    pub colourful: bool,
    /// Which of our own beginnings these settings come from: 0 for 0.1.0, 1 for 0.1.1, whose dock was not yet the one of Smooth.
    #[serde(default)]
    pub movement: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    /// What stands in the dock of the classic theme, and in that of the others. `Config::row` knows which one counts.
    pub order: Vec<Island>,
    pub dock: Vec<Island>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    /// By how much.
    pub growth: Room,
    /// Where the row of islands is.
    pub align: Align,
    /// Between the islands.
    pub gap: Room,
    /// From the edge of the screen.
    pub distance: Room,
    pub marks: Marks,
    /// Only while the bar hides.
    pub linger: Linger,
    pub beside: Beside,
    pub seconds: bool,
    /// Live pictures of the open windows, in the theme that has room for them.
    pub previews: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            for row in [&mut self.order, &mut self.dock] {
                if !row.contains(&Island::Tray) {
                    let at = row.iter().position(|i| *i == Island::Status).unwrap_or(0);
                    row.insert(at, Island::Tray);
                }
            }
        }
    }
}

impl Bar {
    /// Only what the bar cannot do without.
    pub const SIMPLE: &'static [Island] = &[Island::Status, Island::Pill, Island::Apps];
    /// The same for the themes, whose docks begin with Start and end with the clock.
    pub const DOCK: &'static [Island] = &[Island::Apps, Island::Pill, Island::Status];
    /// The meters too.
    pub const FULL: &'static [Island] = &[Island::Disk, Island::Memory, Island::Cpu, Island::Status, Island::Pill, Island::Apps, Island::Ai];
    pub fn simple(&self) -> bool {
        self.order.iter().all(|i| i.fixed() || *i == Island::Tray)
    }
    /// Start over with few islands or with the meters as well. Pinned tray icons are the user's own and stay.
    pub fn arrange(&mut self, simple: bool) {
        self.order = if simple { Self::SIMPLE } else { Self::FULL }.to_vec();
        self.dock = Self::DOCK.to_vec();
        for row in [&mut self.order, &mut self.dock].into_iter().filter(|_| !self.tray_pins.is_empty()) {
            let at = row.iter().position(|i| *i == Island::Status).unwrap_or(0);
            row.insert(at, Island::Tray);
        }
    }
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// Also what is no app anybody looks for, and what was hidden.
    pub everything: bool,
    /// Start as a narrow list, with the pins as icons only.
    pub compact: bool,
    /// How many apps stand side by side, unless it is a list.
    pub columns: usize,
    /// The row of what Skew itself brings along.
    pub tools: bool,
    /// Apps the user does not want to see in Start.
    pub hidden: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
    /// Ask LRCLIB for the words of the song that plays.
    pub lyrics: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Laptop {
    pub when: When,
    /// Set the power mode of Windows to efficiency, and back afterwards.
    pub save: bool,
    /// Effects that cost less.
    pub light: bool,
}
impl Default for Laptop {
    fn default() -> Self {
        Self { when: When::OnBattery, save: true, light: true }
    }
}

/// Music on the touchpad while a key is held. The same settings as in the VoidPad app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoidPad {
    pub listen: Listen,
    pub key: HoldKey,
    /// From 1, long swipes, to 10, very short ones.
    pub sensitivity: u8,
    pub sideways: Swipe,
    pub upright: Swipe,
    pub tap: Tap,
    pub two_fingers: Tap,
    pub swap_tracks: bool,
    pub freeze_pointer: bool,
    /// Say in the pill what a gesture did.
    pub feedback: bool,
    /// The settings of the app were looked for. That happens once, so it never undoes a choice made here.
    pub looked: bool,
}
impl Config {
    /// What stands in the dock, from left to right.
    pub fn row(&self) -> &Vec<Island> {
        if self.look.design.classic() {
            &self.bar.order
        } else {
            &self.bar.dock
        }
    }
    pub fn row_mut(&mut self) -> &mut Vec<Island> {
        if self.look.design.classic() {
            &mut self.bar.order
        } else {
            &mut self.bar.dock
        }
    }
    /// Take something out of the dock or put it in, before the clock where that stands at the end.
    pub fn toggle_island(&mut self, i: Island) {
        let classic = self.look.design.classic();
        let row = self.row_mut();
        if row.contains(&i) {
            row.retain(|x| *x != i);
        } else if classic || i == Island::ShowDesktop {
            row.push(i);
        } else {
            let at = row.iter().position(|x| *x == Island::Status).unwrap_or(row.len());
            row.insert(at, i);
        }
    }
}
impl Default for VoidPad {
    fn default() -> Self {
        Self {
            listen: Listen::Auto,
            key: HoldKey::CapsLock,
            sensitivity: 5,
            sideways: Swipe::Tracks,
            upright: Swipe::Volume,
            tap: Tap::PlayPause,
            two_fingers: Tap::Mute,
            swap_tracks: false,
            freeze_pointer: true,
            feedback: true,
            looked: false,
        }
    }
}
impl VoidPad {
    pub const LEAST: u8 = 1;
    pub const MOST: u8 = 10;
    pub fn on(&self, touchpad: bool) -> bool {
        match self.listen {
            Listen::Auto => touchpad,
            Listen::On => true,
            Listen::Off => false,
        }
    }
    /// The first builds kept three of these with laptop mode.
    fn take_from_laptop(&mut self, old: Option<&toml::Value>) {
        let text = |k: &str| old.and_then(|t| t.get(k)).and_then(|v| v.as_str());
        if old.and_then(|t| t.get("gestures")).and_then(|v| v.as_bool()) == Some(false) {
            self.listen = Listen::Off;
        }
        match text("key") {
            Some("right-ctrl") => self.key = HoldKey::RightCtrl,
            Some("right-alt") => self.key = HoldKey::RightAlt,
            _ => {}
        }
        match text("swipe") {
            Some("short") => self.sensitivity = 8,
            Some("long") => self.sensitivity = 2,
            _ => {}
        }
    }
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            picture: String::new(),
            picture_whole: String::new(),
            picture_part: Default::default(),
            size: Size::Normal,
            replace_taskbar: true,
            without_explorer: false,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            tasks_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            view_media: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Look {
    const MOVEMENT: u8 = 2;
    /// The colour of Skew itself.
    pub const OWN: &'static str = "#ff6b57";
    /// What stands for it in the blocky look.
    pub const GRASS: &'static str = "#7cc653";
    /// Dark or light, where `system` is how Windows has it.
    pub fn dark(&self, system: bool) -> bool {
        self.design.dark().unwrap_or(match self.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => system,
        })
    }
    /// Whether nothing shines through.
    pub fn solid(&self) -> bool {
        if self.design.classic() {
            self.glass == Glass::Solid || self.skin == Skin::Pixel
        } else {
            !self.design.glass()
        }
    }
    /// What the radius of corners is multiplied by.
    pub fn round(&self) -> f32 {
        if self.design.classic() {
            self.corners.factor()
        } else {
            1.0
        }
    }
    pub fn shadow(&self) -> bool {
        self.shadow || !self.design.classic()
    }
    /// The colours for all of this. `more`: how much denser than chosen the glass has to be.
    pub fn palette(&self, dark: bool, accent: Color, more: f32) -> Palette {
        if !self.design.classic() {
            return Palette::of(self.design, dark, accent);
        }
        let glass = |strength| {
            let p = Palette::new(dark, accent, strength);
            if self.colourful {
                p.colourful()
            } else {
                p
            }
        };
        match self.skin {
            Skin::Glass if more == 0.0 => glass(self.tint),
            Skin::Glass => glass((self.tint + more).min(0.9)),
            Skin::Pixel => Palette::pixel(dark, if self.accent == Look::OWN || self.accent.is_empty() { Color::parse(Look::GRASS).unwrap_or(accent) } else { accent }),
        }
    }
}
/// Looks that are ready to be taken with one click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    Glass,
    Clear,
    Colourful,
    Plain,
    Blocks,
}
impl Ready {
    pub const ALL: [Ready; 5] = [Ready::Glass, Ready::Clear, Ready::Colourful, Ready::Plain, Ready::Blocks];
    /// Only what things are made of. Theme, accent, typeface and motion stay as they were chosen.
    pub fn dress(self, l: &mut Look) {
        let usual = Look::default();
        (l.skin, l.glass, l.tint, l.corners, l.shadow, l.colourful) = (usual.skin, usual.glass, usual.tint, usual.corners, usual.shadow, usual.colourful);
        match self {
            Ready::Glass => {}
            Ready::Clear => (l.tint, l.shadow) = (0.45, false),
            Ready::Colourful => (l.tint, l.colourful) = (0.74, true),
            Ready::Plain => (l.glass, l.corners, l.shadow) = (Glass::Solid, Corners::Soft, false),
            Ready::Blocks => l.skin = Skin::Pixel,
        }
    }
    pub fn worn(self, l: &Look) -> bool {
        let mut other = l.clone();
        self.dress(&mut other);
        // Among blocks the rest cannot be seen.
        other == *l || self == Ready::Blocks && l.skin == Skin::Pixel
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            design: Design::Graphite,
            skin: Skin::Glass,
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            dark_icons: false,
            corners: Corners::Round,
            shadow: true,
            colourful: false,
            movement: Look::MOVEMENT,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        Self {
            edge: Edge::Bottom,
            order: Bar::FULL.to_vec(),
            dock: Bar::DOCK.to_vec(),
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            growth: Room::Normal,
            align: Align::Middle,
            gap: Room::Normal,
            distance: Room::Normal,
            marks: Marks::Lines,
            linger: Linger::Short,
            beside: Beside::Day,
            seconds: false,
            previews: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl SearchCfg {
    const COLUMNS: usize = 6;
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true, everything: false, compact: false, columns: SearchCfg::COLUMNS, tools: true, hidden: vec![] }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true, lyrics: false }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
/// Parts of the settings that can go back to how they were in the beginning. What somebody collected there stays.
impl Config {
    pub fn fresh_look(&mut self) {
        // The theme is no setting among others: who starts over wants it as it comes.
        self.look = Look { design: self.look.design, ..Look::default() };
    }
    pub fn fresh_bar(&mut self) {
        let was = std::mem::take(&mut self.bar);
        (self.bar.pins, self.bar.hidden_apps, self.bar.icons, self.bar.start_pins, self.bar.tray_pins) = (was.pins, was.hidden_apps, was.icons, was.start_pins, was.tray_pins);
        self.bar.arrange(false);
    }
    pub fn fresh_search(&mut self) {
        self.search = SearchCfg { hidden: std::mem::take(&mut self.search.hidden), ..Default::default() };
    }
    pub fn fresh_alerts(&mut self) {
        self.alerts = Alerts { muted: std::mem::take(&mut self.alerts.muted), ..Default::default() };
    }
    /// The same settings after such a step. Without a difference there is nothing to go back to.
    pub fn after(&self, f: fn(&mut Config)) -> Config {
        let mut c = self.clone();
        f(&mut c);
        c
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            laptop: section(&t, "laptop"),
            voidpad: section(&t, "voidpad"),
            shortcuts: section(&t, "shortcuts"),
        };
        if !t.contains_key("voidpad") {
            c.voidpad.take_from_laptop(t.get("laptop"));
        }
        // Blocks were chosen on purpose, and only the classic theme has them.
        let named = t.get("look").and_then(|l| l.get("design")).is_some();
        if !named && c.look.skin == Skin::Pixel {
            c.look.design = Design::Classic;
        }
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        if !crate::profile::is_picture(&self.general.picture) {
            self.general.picture.clear();
        }
        if !crate::profile::is_whole(&self.general.picture_whole) {
            self.general.picture_whole.clear();
        }
        let need = |row: &mut Vec<Island>, must: Island, at: usize| {
            if !row.contains(&must) {
                row.insert(at.min(row.len()), must);
            }
        };
        for row in [&mut self.bar.order, &mut self.bar.dock] {
            let mut seen = std::collections::HashSet::new();
            row.retain(|i| seen.insert(*i));
        }
        let middle = self.bar.order.len() / 2;
        need(&mut self.bar.order, Island::Pill, middle);
        need(&mut self.bar.order, Island::Status, 0);
        need(&mut self.bar.order, Island::Apps, usize::MAX);
        need(&mut self.bar.dock, Island::Apps, 0);
        need(&mut self.bar.dock, Island::Status, usize::MAX);
        let clock = self.bar.dock.iter().position(|i| *i == Island::Status).unwrap_or(0);
        need(&mut self.bar.dock, Island::Pill, clock);
        // 0.1.0 wrote its hurried speed into the settings of everybody, chosen or not.
        let written = std::mem::replace(&mut self.look.movement, Look::MOVEMENT);
        if written == 0 && self.look.speed == MotionSpeed::Snappy {
            self.look.speed = MotionSpeed::Normal;
        }
        if written < Look::MOVEMENT {
            self.like_smooth();
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.search.columns = self.search.columns.clamp(4, 9);
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        self.shortcuts.repair();
        self.voidpad.sensitivity = self.voidpad.sensitivity.clamp(VoidPad::LEAST, VoidPad::MOST);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    /// What 0.1.1 brought along itself becomes what Smooth has there. What somebody chose stays.
    fn like_smooth(&mut self) {
        let (look, bar) = (Look::default(), Bar::default());
        self.bar.floating_panels = bar.floating_panels;
        if self.look.accent == Look::OWN {
            self.look.accent = look.accent;
        }
        if self.look.tint == 0.55 {
            self.look.tint = look.tint;
        }
        if self.bar.icon_size == 28.0 {
            self.bar.icon_size = bar.icon_size;
        }
        let order: Vec<_> = self.bar.order.iter().copied().filter(|i| *i != Island::Tray).collect();
        if order == [Island::Apps, Island::Pill, Island::Status] || order == [Island::Disk, Island::Memory, Island::Cpu, Island::Apps, Island::Pill, Island::Network, Island::Status] {
            self.bar.arrange(false);
        }
    }
    /// What its file holds.
    pub fn text(&self) -> std::io::Result<String> {
        toml::to_string_pretty(self).map_err(std::io::Error::other)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::store::write_atomic(path, self.text()?.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn gestures_move_out_of_laptop_mode() {
        let c = Config::parse("[laptop]\nwhen = \"never\"\ngestures = false\nkey = \"right-ctrl\"\nswipe = \"short\"");
        assert_eq!(c.laptop.when, When::Never);
        assert_eq!(c.voidpad, VoidPad { listen: Listen::Off, key: HoldKey::RightCtrl, sensitivity: 8, ..Default::default() });
        // Once they have moved, what is left behind says nothing any more.
        let c = Config::parse("[laptop]\ngestures = false\nswipe = \"long\"\n[voidpad]\ntap = \"next\"\nsensitivity = 99");
        assert_eq!(c.voidpad, VoidPad { tap: Tap::Next, sensitivity: 10, ..Default::default() });
        assert_eq!(Config::parse(&c.text().unwrap()), c);
        assert_eq!(Config::parse("[laptop]\ngestures = true").voidpad, VoidPad::default());
    }
    #[test]
    fn voidpad_waits_for_a_touchpad_unless_told_otherwise() {
        let v = VoidPad::default();
        assert!(v.on(true) && !v.on(false));
        assert!(VoidPad { listen: Listen::On, ..v.clone() }.on(false) && !VoidPad { listen: Listen::Off, ..v }.on(true));
    }
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn a_picture_stays_in_its_folder() {
        let of = |p: &str| Config::parse(&format!("[general]\npicture = '{p}'\n")).general.picture;
        assert_eq!((of("picture-12.png").as_str(), of("..\\picture-12.png").as_str(), of("C:\\a.png").as_str()), ("picture-12.png", "", ""));
    }
    #[test]
    fn the_hurried_speed_goes_once() {
        let speed = |t: &str| Config::parse(t).look.speed;
        assert_eq!(speed("[look]\nspeed = \"snappy\""), MotionSpeed::Normal);
        assert_eq!(speed("[look]\nspeed = \"relaxed\""), MotionSpeed::Relaxed);
        assert_eq!(speed("[look]\nspeed = \"snappy\"\nmovement = 1"), MotionSpeed::Snappy);
    }
    #[test]
    fn an_older_dock_becomes_the_one_of_smooth_once() {
        let old =
            "[look]\nmovement = 1\naccent = \"#ff6b57\"\ntint = 0.55\n[bar]\nfloating_panels = true\nicon_size = 28.0\norder = [\"apps\", \"pill\", \"tray\", \"status\"]\ntray_pins = [\"guid:1\"]";
        let c = Config::parse(old);
        assert_eq!((c.look.clone(), c.bar.floating_panels, c.bar.icon_size), (Look::default(), false, 26.0));
        assert!(c.bar.order.starts_with(&[Island::Disk]) && c.bar.order.contains(&Island::Tray));
        // What somebody chose stays, and so does what is chosen from now on.
        let c = Config::parse("[look]\nmovement = 1\naccent = \"#4ade80\"\n[bar]\nicon_size = 32.0\norder = [\"status\", \"apps\", \"cpu\", \"pill\"]");
        assert_eq!((c.look.accent.as_str(), c.bar.icon_size, c.bar.order), ("#4ade80", 32.0, vec![Island::Status, Island::Apps, Island::Cpu, Island::Pill]));
        assert!(Config::parse(&old.replace("movement = 1", "movement = 2")).bar.floating_panels);
    }
    #[test]
    fn few_islands_or_many() {
        let mut c = Config::default();
        assert!(!c.bar.simple());
        c.bar.toggle_tray_pin("guid:1");
        c.bar.arrange(true);
        assert!(c.bar.simple());
        assert_eq!(c.bar.order, [Island::Tray, Island::Status, Island::Pill, Island::Apps]);
        c.bar.arrange(false);
        assert!(c.bar.order.contains(&Island::Cpu) && c.bar.order.contains(&Island::Tray));
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("skew-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn a_ready_look_is_worn_after_it_was_taken_and_leaves_the_rest_alone() {
        let mut l = Look { accent: "#ff0000".into(), dark_icons: true, corners: Corners::Sharp, ..Default::default() };
        assert!(Ready::ALL.iter().all(|r| !r.worn(&l)));
        for r in Ready::ALL {
            r.dress(&mut l);
            assert_eq!(Ready::ALL.into_iter().filter(|x| x.worn(&l)).collect::<Vec<_>>(), [r]);
            assert!(l.dark_icons && l.accent == "#ff0000");
        }
        assert!(Ready::Glass.worn(&Look::default()));
    }
    #[test]
    fn going_back_keeps_what_was_collected() {
        let mut c = Config::parse("[bar]\nalign = \"left\"\ndistance = \"huge\"\ngap = \"small\"\npins = [\"a\"]\nhidden_apps = [\"b\"]\ntray_pins = [\"t\"]\n[search]\ncolumns = 99\nhidden = [\"c\"]\n[alerts]\nseconds = 20\nmuted = [\"d\"]");
        assert_eq!((c.bar.align, c.bar.distance, c.bar.gap, c.search.columns), (Align::Left, Room::Normal, Room::Small, 9));
        for f in [Config::fresh_bar, Config::fresh_search, Config::fresh_alerts, Config::fresh_look] {
            c = c.after(f);
            assert_eq!(c.after(f), c, "twice is no more than once");
        }
        assert_eq!((c.bar.align, c.bar.pins.clone(), c.bar.hidden_apps.clone()), (Align::Middle, Some(vec!["a".to_string()]), vec!["b".to_string()]));
        assert!(c.bar.order.contains(&Island::Tray));
        assert_eq!((c.search.columns, c.search.hidden, c.alerts.seconds, c.alerts.muted), (6, vec!["c".to_string()], 6, vec!["d".to_string()]));
    }
    #[test]
    fn a_look_has_its_own_colours_unless_one_was_chosen() {
        let mut l = Config::parse("[look]\nskin = \"pixel\"").look;
        assert_eq!(l.design, Design::Classic);
        let red = Color::parse("#ff0000").unwrap();
        assert_eq!((l.skin, l.palette(true, red, 0.0).accent), (Skin::Pixel, Color::parse(Look::GRASS).unwrap()));
        l.accent = "#ff0000".into();
        assert_eq!(l.palette(true, red, 0.0).accent, red);
        l.skin = Skin::Glass;
        assert_eq!(l.palette(true, red, 0.0), Palette::new(true, red, l.tint));
        assert_eq!(Config::parse("[look]\nskin = \"wood\"").look, Look::default());
    }
    #[test]
    fn graphite_unless_another_theme_was_chosen() {
        // Also for those who had Skew before there were themes, but for the blocks.
        assert_eq!(Config::default().look.design, Design::Graphite);
        assert_eq!(Config::parse("[look]\nskin = \"glass\"\ntint = 0.4\nmovement = 2").look.design, Design::Graphite);
        assert_eq!(Config::parse("[look]\ndesign = \"graphite\"\nskin = \"pixel\"").look.design, Design::Graphite);
        for d in Design::ALL {
            let mut c = Config::default();
            c.look.design = d;
            let back = Config::parse(&c.text().unwrap());
            assert_eq!(back, c);
            assert!(back.text().unwrap().contains(&format!("design = \"{}\"", format!("{d:?}").to_lowercase())));
        }
    }
    #[test]
    fn each_kind_of_dock_has_its_own_row() {
        let mut c = Config::parse("[bar]\norder = [\"cpu\", \"apps\"]\ndock = [\"status\", \"status\"]");
        assert_eq!(c.row(), &[Island::Apps, Island::Pill, Island::Status]);
        c.toggle_island(Island::Memory);
        assert_eq!(c.row(), &[Island::Apps, Island::Pill, Island::Memory, Island::Status], "the clock stays at the end");
        c.look.design = Design::Classic;
        assert!(c.row().contains(&Island::Cpu) && !c.row().contains(&Island::Memory));
        c.toggle_island(Island::Cpu);
        assert!(!c.row().contains(&Island::Cpu));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
