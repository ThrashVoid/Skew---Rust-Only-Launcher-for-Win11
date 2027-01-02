//! The window where wallpapers and widgets are chosen. Every change is on the desktop at once.
use crate::guest;
use crate::skins::{self, pc};
use crate::{host, shots};
use skew_compose::Bitmap;
use skew_core::color::Color;
use skew_core::config::Config;
use skew_core::date::Date;
use skew_core::desktop::{day, Desktop, Fit, Kind, OnBattery, Play, Rest, Source, Turns, Worn, PICTURES, SCENES, VIDEOS};
use skew_core::i18n::tr;
use skew_core::{profile, rect, Rect};
use skew_platform::image::Pixels;
use skew_platform::util::{self, hwnd, Monitor};
use skew_platform::wins;
use skew_skins::pack::{Pack, Package, Trouble};
use skew_window::{design, head, run, size, snapshot, App, Button, Cx, Drag, How, Item, Key, Link, Options, Phase, Ui};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

const SIZE: (f32, f32) = (940.0, 640.0);
/// The panel at the right.
const SIDE: f32 = 270.0;
const CARD: f32 = 148.0;
/// How round a picture of something to choose is.
fn round() -> f32 {
    if design().classic() {
        11.0
    } else {
        design().kit().row.max(16.0)
    }
}
/// While something is dragged, the desktop follows this often.
const FOLLOW: Duration = Duration::from_millis(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rail {
    Speed,
    Brightness,
    Contrast,
    Saturation,
    Hue,
    Sharpness,
    Size,
    Volume,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Walls,
    Widgets,
    Skins,
}
/// What the panel at the right is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Look,
    Sound,
    Turns,
    Rests,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Page(Page),
    On,
    Choose(String),
    ChooseOn(String, String),
    Forget(String),
    Add,
    Fit(Fit),
    Battery(OnBattery),
    Slide(Rail),
    Plain,
    Put(Kind),
    Pick(usize),
    Remove(usize),
    Plate,
    Lock,
    Tab(Tab),
    Polite,
    Every(u32),
    Shuffle,
    Skip,
    Dark(String),
    Photo,
    Turn,
    /// Ask which app the wallpaper should make room for.
    Apps,
    Rest(Rest),
    Program,
    Unrest(usize),
    /// Lay a skin on the desktop, or take it off.
    Wear(String),
    Show(String),
    Pack,
}
pub enum Msg {
    Thumb(String, Option<Pixels>),
    Cards(Vec<(Kind, Pixels)>),
    Added(Vec<String>),
    Front,
    /// Nothing was typed since: write it down.
    Typed(u32),
    Photo(String),
    /// Windows may have another wallpaper.
    Another,
    /// What is open, and where somebody asked.
    Open((f32, f32), Vec<Rest>),
    Program(Rest),
    /// The skins that are there.
    Found(Vec<String>),
    Skin(String, Option<Pixels>),
    /// A package that could be read.
    Package(Box<Package>),
    Installed(std::result::Result<Pack, Trouble>),
}
pub struct Studio {
    cfg: Desktop,
    page: Page,
    tab: Tab,
    typed: u32,
    picked: usize,
    monitors: Vec<Monitor>,
    /// `None` for one that cannot be shown.
    thumbs: HashMap<String, Option<Rc<Bitmap>>>,
    asked: Vec<String>,
    cards: HashMap<Kind, Rc<Bitmap>>,
    /// The colour they were drawn in.
    cards_in: Option<Color>,
    /// Where the sliders were drawn.
    rails: RefCell<HashMap<Rail, Rect>>,
    skins: Vec<String>,
    /// There is a SkewPlay that can draw on the desktop.
    song: bool,
    /// Taken off for as long as a new version of them is installed.
    away: Vec<Worn>,
    /// How that went.
    news: String,
    sliding: Option<Rail>,
    sent: Instant,
    /// Only for a picture: nothing is written and nothing started.
    dry: bool,
}

impl Studio {
    fn new(cfg: Desktop, page: Page, dry: bool) -> Studio {
        Studio {
            cfg,
            page,
            tab: Tab::Look,
            typed: 0,
            picked: 0,
            monitors: util::monitors(),
            thumbs: HashMap::new(),
            asked: vec![],
            cards: HashMap::new(),
            cards_in: None,
            rails: RefCell::default(),
            skins: vec![],
            song: guest::program().is_some(),
            away: vec![],
            news: String::new(),
            sliding: None,
            sent: Instant::now(),
            dry,
        }
    }
    /// What can be chosen: the one of Windows, our own, the files.
    fn choices(&self) -> Vec<String> {
        let own = SCENES.iter().map(|s| format!("scene:{}", s.0));
        // What takes turns lies below it, so it is no choice there.
        let song = (self.song && self.tab != Tab::Turns).then(|| SONG.to_string());
        own.chain(song).chain([String::new()]).chain(self.cfg.library.iter().cloned()).collect()
    }
    /// Draw the widgets that can be chosen, in the colour of now.
    fn dress(&mut self, l: Link<Msg>) {
        let accent = crate::accent(&Config::load(&profile::settings(&util::data_dir())).look, None);
        if self.page == Page::Widgets && self.cards_in != Some(accent) {
            self.cards_in = Some(accent);
            l.work(move |l| {
                if let Ok(v) = shots::cards(0.75, accent) {
                    l.send(Msg::Cards(v));
                }
            });
        }
    }
    /// Get pictures of what has none yet, one after the other on a thread of its own.
    fn look(&mut self, l: Link<Msg>) {
        let new: Vec<_> = self.choices().into_iter().filter(|c| c != SONG && !self.asked.contains(c)).collect();
        if new.is_empty() {
            return;
        }
        self.asked.extend(new.clone());
        l.work(move |l| {
            for c in new {
                let p = shots::wallpaper(&Source::parse(&c), (384, 216), Fit::Fill, &Play::default()).ok();
                if !l.send(Msg::Thumb(c, p)) {
                    return;
                }
            }
            util::give_back();
        });
    }
    /// Look which skins there are, and draw those that were not drawn yet.
    fn find(&mut self, l: Link<Msg>) {
        if self.page != Page::Skins || self.dry {
            return;
        }
        let known: Vec<_> = self.asked.iter().filter_map(|a| a.strip_prefix(SKIN)).map(String::from).collect();
        l.work(move |l| {
            let folder = pc::folder();
            let all = skins::all(&folder);
            if !l.send(Msg::Found(all.clone())) {
                return;
            }
            for f in all.into_iter().filter(|f| !known.contains(f)) {
                let p = skins::small(&folder, &f, 1);
                if !l.send(Msg::Skin(f, p)) {
                    return;
                }
            }
            util::give_back();
        });
    }
    fn worn(&self) -> Option<&Worn> {
        self.cfg.skins.get(self.picked)
    }
    /// How large the chosen one is.
    fn scale(&mut self) -> Option<&mut f32> {
        match self.page {
            Page::Skins => self.cfg.skins.get_mut(self.picked).map(|w| &mut w.scale),
            _ => self.cfg.widgets.get_mut(self.picked).map(|w| &mut w.scale),
        }
    }
    fn save(&mut self) {
        if self.dry {
            return;
        }
        let path = Desktop::path(&util::data_dir());
        // Widgets may have been moved on the desktop since; those places are newer than ours.
        let now = Desktop::load(&path);
        if now.widgets.len() == self.cfg.widgets.len() {
            for (m, n) in self.cfg.widgets.iter_mut().zip(now.widgets) {
                if m.kind == n.kind {
                    (m.x, m.y, m.screen) = (n.x, n.y, n.screen);
                }
            }
        }
        for s in &mut self.cfg.skins {
            if let Some(n) = now.skins.iter().find(|n| n.file == s.file) {
                (s.x, s.y, s.screen) = (n.x, n.y, n.screen.clone());
            }
        }
        let _ = self.cfg.save(&path);
        self.sent = Instant::now();
        if !host::tell(host::RELOAD) && self.cfg.on {
            crate::start();
        }
    }
    fn amount(&self, r: Rail) -> f32 {
        let p = &self.cfg.play;
        match r {
            // In the middle nothing is changed; the ends are a quarter and four times.
            Rail::Speed => p.speed.log2() / 4.0 + 0.5,
            Rail::Brightness => p.brightness / 2.0 + 0.5,
            Rail::Contrast => p.contrast / 2.0 + 0.5,
            Rail::Saturation => p.saturation / 2.0 + 0.5,
            Rail::Hue => p.hue / 2.0 + 0.5,
            Rail::Sharpness => p.sharpness / 2.0 + 0.5,
            Rail::Volume => self.cfg.sound.volume,
            Rail::Size => {
                let of = if self.page == Page::Skins { self.worn().map(|w| w.scale) } else { self.cfg.widgets.get(self.picked).map(|w| w.scale) };
                of.map_or(0.5, |s| (s - 0.5) / 1.5)
            }
        }
    }
    fn slide(&mut self, r: Rail, x: f32) {
        let Some(a) = self.rails.borrow().get(&r).copied() else { return };
        let mut v = ((x - a.x) / a.w).clamp(0.0, 1.0);
        if (v - 0.5).abs() < 0.03 && !matches!(r, Rail::Size | Rail::Volume) {
            v = 0.5;
        }
        let p = &mut self.cfg.play;
        match r {
            Rail::Speed => p.speed = 2f32.powf((v - 0.5) * 4.0),
            Rail::Brightness => p.brightness = v * 2.0 - 1.0,
            Rail::Contrast => p.contrast = v * 2.0 - 1.0,
            Rail::Saturation => p.saturation = v * 2.0 - 1.0,
            Rail::Hue => p.hue = v * 2.0 - 1.0,
            Rail::Sharpness => p.sharpness = v * 2.0 - 1.0,
            Rail::Volume => self.cfg.sound.volume = (v * 50.0).round() / 50.0,
            Rail::Size => {
                if let Some(s) = self.scale() {
                    // In steps, so that two can be made the same size.
                    *s = ((0.5 + v * 1.5) * 20.0).round() / 20.0;
                }
            }
        }
    }
    /// Something is shown that is not one of ours, which are soft and fill every screen as they are.
    fn files(&self) -> bool {
        let c = &self.cfg;
        let turns = c.turns.items.iter().filter(|_| c.turns.every > 0);
        [&c.wallpaper, &c.dark].into_iter().chain(c.screens.values()).chain(turns).any(|w| !matches!(Source::parse(w), Source::Windows | Source::Scene(_)))
    }
    /// The free part of the main screen, in units of the design.
    fn room(&self) -> Rect {
        let m = self.monitors.iter().find(|m| m.primary).or(self.monitors.first());
        let (w, h) = m.map_or((1920.0, 1080.0), |m| (m.w as f32 / m.scale, m.h as f32 / m.scale));
        rect(20.0, 20.0, w - 40.0, h - 116.0)
    }

    fn slider(&self, ui: &mut Ui<Act>, a: &mut Rect, name: &str, value: &str, r: Rail) {
        let mut row = a.cut_top(20.0);
        ui.right(value, row.cut_right(52.0), 12.0, 500, ui.c.dim);
        ui.text(name, row, 12.5, 500, ui.c.text);
        let whole = a.cut_top(22.0);
        // Its ends lie under those of the name and the number.
        let rail = rect(whole.x + 3.0, whole.y, whole.w - 6.0, whole.h);
        self.rails.borrow_mut().insert(r, rail);
        let (v, bar) = (self.amount(r).clamp(0.0, 1.0), rail.center(rail.w + 6.0, 6.0));
        ui.p.fill(bar, 3.0, ui.c.track);
        // From nothing: the left end, or the middle where both ways are possible.
        let zero = if matches!(r, Rail::Size | Rail::Volume) { 0.0 } else { 0.5 };
        let (from, to) = (v.min(zero), v.max(zero));
        if to - from > 0.005 {
            ui.p.fill(rect(rail.x + from * rail.w - 1.0, bar.y, (to - from) * rail.w + 2.0, bar.h), 3.0, ui.c.accent);
        }
        ui.p.circle((rail.x + v * rail.w).clamp(whole.x + 7.5, whole.right() - 7.5), rail.cy(), 7.5, if ui.c.dark { ui.c.text } else { ui.c.accent });
        ui.spot(whole, name, None, Act::Slide(r));
        a.cut_top(4.0);
    }
    fn switch(&self, ui: &mut Ui<Act>, mut row: Rect, name: &str, on: bool, act: Act) {
        ui.spot(row, name, None, act);
        if !ui.classic() {
            ui.switch(row, on, false);
            row.cut_right(50.0);
            return ui.text(name, row, 13.0, 500, ui.c.text);
        }
        let b = ui.p.crisp(row.cut_right(40.0).center(40.0, 20.0));
        ui.p.fill(b, 10.0, if on { ui.c.accent } else { ui.c.track });
        ui.p.circle(if on { b.right() - 10.0 } else { b.x + 10.0 }, b.cy(), 6.5, if on { ui.c.on_accent } else { ui.c.dim });
        ui.text(name, row, 13.0, 500, ui.c.text);
    }
    /// A few words of which one holds, in as many lines as it takes.
    fn pick(&self, ui: &mut Ui<Act>, a: &mut Rect, name: &str, options: &[(&str, Act, bool)]) {
        ui.text(name, a.cut_top(20.0), 12.5, 500, ui.c.dim);
        let (mut x, mut row) = (a.x, a.cut_top(28.0));
        for (label, act, on) in options {
            let w = ui.p.measure(label, 12.5, 600) + 24.0;
            if x + w > row.right() && x > row.x {
                row = a.cut_top(32.0).inset(0.0, 2.0);
                x = row.x;
            }
            let r = rect(x, row.y, w.min(row.w), 28.0);
            ui.p.fill(r, 14.0, if *on { ui.c.accent } else { ui.soft() });
            ui.center(label, r, 12.5, 600, if *on { ui.c.on_accent } else { ui.c.text });
            ui.spot(r, label, Some(14.0), act.clone());
            x += w + 5.0;
        }
        a.cut_top(12.0);
    }
    fn side(&self, ui: &mut Ui<Act>, mut a: Rect) {
        self.switch(ui, a.cut_top(30.0), tr("Living desktop"), self.cfg.on, Act::On);
        a.cut_top(12.0);
        if self.page == Page::Skins {
            self.switch(ui, a.cut_top(30.0), tr("Keep skins in place"), self.cfg.locked, Act::Lock);
            a.cut_top(14.0);
            ui.text(tr("On the desktop"), a.cut_top(22.0), 12.5, 500, ui.c.dim);
            let mut foot = a.cut_bottom(if self.worn().is_some() { 194.0 } else { 100.0 });
            match self.cfg.skins.len() {
                0 => ui.text(tr("Nothing here yet"), a.cut_top(30.0), 13.0, 400, ui.c.faint),
                n => ui.list("worn", rect(a.x - 8.0, a.y, a.w + 16.0, a.h), 34.0, n),
            }
            foot.cut_top(10.0);
            if let Some(w) = self.worn() {
                self.slider(ui, &mut foot, tr("Size"), &skew_core::i18n::percent((w.scale * 100.0).round()), Rail::Size);
                foot.cut_top(2.0);
                ui.button(foot.cut_top(32.0), None, tr("Remove"), skew_window::Kind::Normal, Act::Wear(w.file.clone()));
                foot.cut_top(12.0);
            }
            self.hint(ui, foot, if self.news.is_empty() { tr("Drop .rmskin files here to add them. A click puts a skin on the desktop, another one takes it off.") } else { &self.news });
            return;
        }
        if self.page == Page::Widgets {
            self.switch(ui, a.cut_top(30.0), tr("Keep widgets in place"), self.cfg.locked, Act::Lock);
            a.cut_top(14.0);
            ui.text(tr("On the desktop"), a.cut_top(22.0), 12.5, 500, ui.c.dim);
            let kind = self.cfg.widgets.get(self.picked).map(|w| w.kind);
            let more = match kind {
                Some(Kind::Until) => 84.0,
                Some(Kind::Note | Kind::Habit | Kind::Photo | Kind::World | Kind::Folder | Kind::Apps | Kind::Rates) => 42.0,
                _ => 0.0,
            };
            let foot = a.cut_bottom(136.0 + more);
            if self.cfg.widgets.is_empty() {
                ui.text(tr("Nothing here yet"), a.cut_top(30.0), 13.0, 400, ui.c.faint);
                return;
            }
            ui.list("placed", rect(a.x - 8.0, a.y, a.w + 16.0, a.h), 34.0, self.cfg.widgets.len());
            let mut a = foot;
            a.cut_top(10.0);
            if let Some(w) = self.cfg.widgets.get(self.picked) {
                let mut line = |ui: &mut Ui<Act>, id, name| {
                    ui.field(a.cut_top(34.0), id, name, None);
                    a.cut_top(8.0);
                };
                match w.kind {
                    Kind::Note => line(ui, TEXT, tr("What the note says")),
                    Kind::Habit => line(ui, TEXT, tr("Name of the habit")),
                    Kind::World => line(ui, TEXT, tr("Cities, with commas between them")),
                    Kind::Apps => line(ui, TEXT, tr("Apps, with commas between them")),
                    Kind::Rates => line(ui, TEXT, tr("Currencies, such as USD, EUR, INR")),
                    Kind::Folder => {
                        ui.button(a.cut_top(34.0), Some('\u{E8B7}'), tr("Choose a folder"), skew_window::Kind::Normal, Act::Photo);
                        a.cut_top(8.0);
                    }
                    Kind::Until => {
                        line(ui, TEXT, tr("What for"));
                        line(ui, UNTIL, tr("Which day, such as 24 December"));
                    }
                    Kind::Photo => {
                        ui.button(a.cut_top(34.0), Some('\u{E8B9}'), tr("Choose a photo"), skew_window::Kind::Normal, Act::Photo);
                        a.cut_top(8.0);
                    }
                    _ => {}
                }
                self.slider(ui, &mut a, tr("Size"), &skew_core::i18n::percent((w.scale * 100.0).round()), Rail::Size);
                self.switch(ui, a.cut_top(30.0), tr("On a plate"), w.plate, Act::Plate);
                ui.button(a.cut_bottom(32.0), None, tr("Remove"), skew_window::Kind::Normal, Act::Remove(self.picked));
            }
            return;
        }
        let mut row = a.cut_top(30.0);
        for (t, n) in [(Tab::Look, "Look"), (Tab::Sound, "Sound"), (Tab::Turns, "Taking turns"), (Tab::Rests, "Pauses")] {
            let (n, on) = (tr(n), self.tab == t);
            let w = ui.p.measure(n, 12.5, 600) + 22.0;
            if w > row.w {
                a.cut_top(2.0);
                row = a.cut_top(30.0);
            }
            let r = row.cut_left(w.min(row.w));
            row.cut_left(3.0);
            if on {
                ui.p.fill(r, 15.0, ui.chosen_or_track());
            }
            ui.center(n, r, 12.5, 600, if on { ui.c.text } else { ui.c.dim });
            ui.spot(r, n, Some(15.0), Act::Tab(t));
        }
        a.cut_top(14.0);
        match self.tab {
            Tab::Look => {}
            Tab::Sound => {
                let s = self.cfg.sound;
                self.slider(ui, &mut a, tr("Volume"), &skew_core::i18n::percent((s.volume * 100.0).round()), Rail::Volume);
                a.cut_top(4.0);
                self.switch(ui, a.cut_top(30.0), tr("Quiet when something plays"), s.polite, Act::Polite);
                a.cut_top(10.0);
                self.hint(ui, a, tr("Videos have sound on the main screen. It stops when a window covers them."));
                return;
            }
            Tab::Turns => {
                let t = &self.cfg.turns;
                let every = Turns::EVERY.map(|e| {
                    let n = match e {
                        0 => tr("Never").to_string(),
                        1440 => tr("Every day").to_string(),
                        // "1h", not "1h 0m".
                        e => skew_core::i18n::span(e as i64 * 60).split(' ').next().unwrap_or_default().to_string(),
                    };
                    (n, Act::Every(e), t.every == e)
                });
                let every: Vec<_> = every.iter().map(|e| (e.0.as_str(), e.1.clone(), e.2)).collect();
                self.pick(ui, &mut a, tr("Another one after"), &every);
                self.switch(ui, a.cut_top(30.0), tr("In any order"), t.shuffle, Act::Shuffle);
                a.cut_top(10.0);
                if t.every > 0 && t.items.len() > 1 {
                    ui.button(a.cut_top(32.0), None, tr("Next one now"), skew_window::Kind::Normal, Act::Skip);
                    a.cut_top(14.0);
                }
                self.hint(ui, a, tr("Click the wallpapers that should take turns."));
                return;
            }
            Tab::Rests => {
                let b = [(OnBattery::Pause, "Stand still"), (OnBattery::Less, "Fewer frames"), (OnBattery::Go, "Go on")].map(|(b, n)| (tr(n), Act::Battery(b), self.cfg.play.on_battery == b));
                self.pick(ui, &mut a, tr("On battery"), &b);
                ui.text(tr("Stand still while these are open"), a.cut_top(22.0), 12.5, 500, ui.c.dim);
                let n = self.cfg.rests.len();
                if n > 0 {
                    ui.list("rests", rect(a.x - 8.0, a.y, a.w + 16.0, (n as f32 * 34.0).min(a.h - 160.0)), 34.0, n);
                    a.cut_top((n as f32 * 34.0).min(a.h - 160.0));
                }
                a.cut_top(6.0);
                ui.button(a.cut_top(32.0), Some('\u{E710}'), tr("Add an app"), skew_window::Kind::Normal, Act::Apps);
                a.cut_top(14.0);
                self.hint(ui, a, tr("It also stands still behind windows, next to full-screen apps and while the PC is locked."));
                return;
            }
        }
        let files = self.files();
        if files {
            ui.icon_button(rect(a.right() - 28.0, a.y - 5.0, 28.0, 28.0), '\u{E7AD}', tr("Turn"), Act::Turn);
        }
        let fits = [(Fit::Fill, "Fill"), (Fit::Fit, "Fit"), (Fit::Stretch, "Stretch"), (Fit::Center, "Center")].map(|(f, n)| (tr(n), Act::Fit(f), self.cfg.fit == f));
        self.pick(ui, &mut a, tr("Pictures and videos"), &fits);
        let p = self.cfg.play;
        let part = |v: f32| format!("{:+.0}", v * 100.0).replace("+0", "0").replace("-0", "0");
        self.slider(ui, &mut a, tr("Speed"), &format!("{:.1}×", p.speed), Rail::Speed);
        self.slider(ui, &mut a, tr("Brightness"), &part(p.brightness), Rail::Brightness);
        self.slider(ui, &mut a, tr("Contrast"), &part(p.contrast), Rail::Contrast);
        self.slider(ui, &mut a, tr("Saturation"), &part(p.saturation), Rail::Saturation);
        self.slider(ui, &mut a, tr("Hue"), &part(p.hue), Rail::Hue);
        if files {
            self.slider(ui, &mut a, tr("Sharpness"), &part(p.sharpness), Rail::Sharpness);
        }
        if p != (Play { on_battery: p.on_battery, frames: p.frames, ..Play::default() }) {
            a.cut_top(6.0);
            ui.button(a.cut_top(30.0), None, tr("Back to normal"), skew_window::Kind::Normal, Act::Plain);
        }
    }
    fn hint(&self, ui: &Ui<Act>, a: Rect, s: &str) {
        let h = ui.p.height(s, 12.5, 400, a.w);
        ui.p.text(s, rect(a.x, a.y, a.w, h), skew_compose::TextStyle { size: 12.5, weight: 400, align: skew_compose::Align::Left, color: ui.c.dim, wrap: true });
    }
    /// Put into the fields what belongs to the chosen widget.
    fn fields(&self, cx: &mut Cx<Self>) {
        if let Some(w) = self.cfg.widgets.get(self.picked) {
            cx.set_text(TEXT, &w.text);
            cx.set_text(UNTIL, &w.until);
        }
    }
    fn card(&self, ui: &mut Ui<Act>, r: Rect, label: &str, on: bool, act: Act, draw: impl FnOnce(&mut Ui<Act>, Rect)) {
        let mut a = r;
        let mut foot = a.cut_bottom(28.0);
        if on {
            ui.p.stroke(a.inset(-3.0, -3.0), round() + if ui.classic() { 2.0 } else { 3.0 }, 2.0, ui.c.accent);
        }
        if on && ui.classic() {
            ui.p.fill(rect(foot.x + 5.0, foot.cy() - 6.0, 4.0, 13.0), 2.0, ui.c.accent);
            foot.cut_left(16.0);
        } else {
            foot.cut_left(4.0);
        }
        draw(ui, a);
        if on && !ui.classic() && !matches!(act, Act::Choose(_) if self.tab == Tab::Turns) {
            let r = rect(a.x + 9.0, a.bottom() - 33.0, 24.0, 24.0);
            ui.p.circle(r.cx(), r.cy(), 12.0, ui.c.accent);
            ui.p.icon('\u{E73E}', r, 13.0, ui.c.on_accent);
        }
        ui.text(label, foot, 12.5, if on { 600 } else { 500 }, if on { ui.c.text } else { ui.c.dim });
        ui.spot(r, label, Some(round()), act);
    }
    fn go(&mut self, x: f32) {
        if let Some(r) = self.sliding {
            self.slide(r, x);
        }
    }
}

/// Among the wallpapers, what SkewPlay draws over the chosen one.
const SONG: &str = "skewplay";
/// Its card: a cover, and lines of which one is sung.
fn song(ui: &mut Ui<Act>, a: Rect) {
    use skew_core::color::{rgb, Color};
    ui.p.fill_gradient(a, round(), &[(0.0, rgb(0x1d2b4a)), (1.0, rgb(0x6a3d6e))], true);
    let s = a.h * 0.5;
    let cover = rect(a.x + a.w * 0.13, a.cy() - s / 2.0, s, s);
    ui.p.fill_gradient(cover, 8.0, &[(0.0, rgb(0xf2a65a)), (1.0, rgb(0xc8487a))], true);
    ui.p.icon('\u{E8D6}', cover, 20.0, Color::WHITE);
    let x = cover.right() + a.w * 0.08;
    for (i, (w, alpha)) in [(0.62, 0.35), (1.0, 1.0), (0.8, 0.35)].into_iter().enumerate() {
        ui.p.fill(rect(x, a.cy() - 18.0 + i as f32 * 15.0, (a.right() - x - a.w * 0.1) * w, 6.0), 3.0, Color::WHITE.alpha(alpha));
    }
}
/// In front of the names of skins, among those of wallpapers.
const SKIN: &str = "skin:";
/// Where new skins go, one after the other.
const PLACES: [(f32, f32); 8] = [(0.96, 0.06), (0.96, 0.45), (0.96, 0.84), (0.6, 0.06), (0.6, 0.45), (0.2, 0.06), (0.2, 0.45), (0.2, 0.84)];
const TEXT: skew_window::Id = "text";
const UNTIL: skew_window::Id = "until";
/// How many cards lie next to each other in this width.
const COLS: usize = 3;

impl App for Studio {
    type Act = Act;
    type Msg = Msg;

    fn title(&self) -> String {
        tr("Wallpaper").into()
    }
    fn draw(&self, ui: &mut Ui<Act>) {
        let mut a = ui.area();
        let mut top = ui.top(a.cut_top(head()));
        top.cut_left(ui.pad());
        let pages = [("Wallpaper", Page::Walls), ("Widgets", Page::Widgets), ("Skins", Page::Skins)];
        if !ui.classic() {
            ui.name(&mut top, tr("Desktop"));
            let all = pages.map(|(n, w)| (tr(n), self.page == w, Act::Page(w)));
            let (w, high) = (ui.choice_width(&all), ui.kit().button);
            top.cut_right(14.0);
            ui.choice(top.cut_right(w).center(w, high), &all);
        }
        let classic = ui.classic();
        for (n, w) in pages.into_iter().filter(|_| classic) {
            let (n, on) = (tr(n), self.page == w);
            let r = top.cut_left(ui.p.measure(n, 14.0, 600) + 32.0).inset(0.0, 10.0);
            if on {
                ui.p.fill(r, r.h / 2.0, ui.c.track);
            }
            ui.center(n, r, 14.0, 600, if on { ui.c.text } else { ui.c.dim });
            ui.spot(r, n, Some(r.h / 2.0), Act::Page(w));
            top.cut_left(6.0);
        }
        let side = a.cut_right(SIDE + 40.0);
        if ui.classic() {
            ui.p.fill(rect(side.x, side.y + 8.0, 1.0, side.h - 28.0), 0.0, ui.c.track);
        } else {
            ui.p.fill(rect(side.x, side.y, 1.0, side.h), 0.0, ui.c.line);
        }
        self.side(ui, side.inset(22.0, if head() == 52.0 && !ui.classic() { 14.0 } else { 6.0 }));
        a.cut_left(12.0);
        a.cut_right(8.0);
        if !ui.classic() && head() == 52.0 {
            a.cut_top(8.0);
        }
        let (list, n) = match self.page {
            Page::Walls => ("walls", self.choices().len() + 1),
            Page::Widgets => ("kinds", Kind::ALL.len()),
            Page::Skins => ("skins", self.skins.len() + 1),
        };
        ui.list(list, a, CARD, n.div_ceil(COLS));
    }
    fn row(&self, list: skew_window::Id, i: usize, r: Rect, ui: &mut Ui<Act>) {
        if list == "placed" {
            let Some(w) = self.cfg.widgets.get(i) else { return };
            let q = r.inset(2.0, 1.0);
            if i == self.picked {
                ui.p.fill(q, if ui.classic() { 11.0 } else { ui.kit().row }, ui.chosen_or_track());
            }
            ui.text(tr(w.kind.name()), q.inset(16.0, 0.0), 13.0, if i == self.picked { 600 } else { 500 }, ui.c.text);
            ui.spot(q, tr(w.kind.name()), Some(11.0), Act::Pick(i));
            return;
        }
        if list == "worn" {
            let Some(w) = self.cfg.skins.get(i) else { return };
            let (q, name) = (r.inset(2.0, 1.0), skins::name(&w.file));
            if i == self.picked {
                ui.p.fill(q, if ui.classic() { 11.0 } else { ui.kit().row }, ui.chosen_or_track());
            }
            ui.text(&name, q.inset(16.0, 0.0), 13.0, if i == self.picked { 600 } else { 500 }, ui.c.text);
            ui.spot(q, &name, Some(11.0), Act::Pick(i));
            return;
        }
        if list == "rests" {
            let Some(e) = self.cfg.rests.get(i) else { return };
            let mut q = r.inset(8.0, 1.0);
            ui.icon_button(q.cut_right(32.0), '\u{E711}', &format!("{} {}", tr("Remove"), e.name), Act::Unrest(i));
            ui.text(&e.name, q, 13.0, 500, ui.c.text);
            return;
        }
        let cells = r.inset(8.0, 0.0).columns(COLS, 16.0);
        let choices = if list == "walls" { self.choices() } else { vec![] };
        for (n, mut c) in cells.into_iter().enumerate().map(|(n, c)| (i * COLS + n, c)) {
            c.cut_top(5.0);
            c.cut_bottom(3.0);
            if list == "kinds" {
                let Some(k) = Kind::ALL.get(n) else { break };
                let on = self.cfg.widgets.iter().any(|w| w.kind == *k);
                self.card(ui, c, tr(k.name()), on, Act::Put(*k), |ui, a| {
                    // Always dark behind them, because that is how they are drawn here.
                    ui.p.fill_gradient(a, round(), &[(0.0, skew_core::color::rgb(0x3a3350)), (1.0, skew_core::color::rgb(0x6d4a5e))], true);
                    if let Some(b) = self.cards.get(k) {
                        ui.p.image_fit(b, a.inset(12.0, 9.0), 1.0);
                    }
                });
                continue;
            }
            if list == "skins" {
                let Some(f) = self.skins.get(n) else {
                    if n == self.skins.len() {
                        self.card(ui, c, tr("Add a skin"), false, Act::Pack, |ui, a| {
                            ui.p.fill(a, round(), ui.soft());
                            ui.p.icon('\u{E710}', a, 20.0, ui.c.text);
                        });
                    }
                    break;
                };
                let on = self.cfg.skins.iter().any(|w| w.file == *f);
                self.card(ui, c, &skins::name(f), on, Act::Wear(f.clone()), |ui, a| {
                    ui.p.fill_gradient(a, round(), &[(0.0, skew_core::color::rgb(0x3a3350)), (1.0, skew_core::color::rgb(0x6d4a5e))], true);
                    match self.thumbs.get(&format!("{SKIN}{f}")) {
                        Some(Some(b)) => ui.p.image_fit(b, a.inset(12.0, 9.0), 1.0),
                        Some(None) => ui.p.icon('\u{E783}', a, 20.0, skew_core::color::Color::WHITE),
                        None => {}
                    }
                });
                continue;
            }
            let Some(w) = choices.get(n) else {
                if n == choices.len() {
                    self.card(ui, c, tr("Add a file"), false, Act::Add, |ui, a| {
                        ui.p.fill(a, round(), ui.soft());
                        ui.p.icon('\u{E710}', a, 20.0, ui.c.text);
                    });
                }
                break;
            };
            if w == SONG {
                self.card(ui, c, tr("While SkewPlay plays"), self.cfg.on && self.cfg.song, Act::Choose(w.clone()), song);
                continue;
            }
            let turns = self.tab == Tab::Turns;
            let chosen = self.cfg.turns.items.contains(w);
            let on = if turns || self.cfg.turns.every > 0 { chosen } else { self.cfg.wallpaper == *w && self.cfg.screens.is_empty() || self.cfg.screens.values().any(|v| v == w) };
            let on = on && (self.cfg.on || turns);
            self.card(ui, c, &shots::name(w), on, Act::Choose(w.clone()), |ui, a| {
                ui.p.fill(a, round(), ui.soft());
                match self.thumbs.get(w) {
                    Some(Some(b)) => ui.p.image(b, a, round(), 1.0),
                    Some(None) => ui.p.icon('\u{E783}', a, 20.0, ui.c.faint),
                    None => {}
                }
                let badge = |ui: &Ui<Act>, r: Rect, g, full: bool| {
                    ui.p.fill(r, 11.0, if full { ui.c.accent } else { skew_core::color::Color::BLACK.alpha(0.45) });
                    ui.p.icon(g, r, 11.0, if full { ui.c.on_accent } else { skew_core::color::Color::WHITE });
                };
                if turns {
                    badge(ui, rect(a.x + 8.0, a.y + 8.0, 22.0, 22.0), if chosen { '\u{E73E}' } else { '\u{E710}' }, chosen);
                }
                if !self.cfg.dark.is_empty() && self.cfg.dark == *w {
                    badge(ui, rect(a.right() - 30.0, a.y + 8.0, 22.0, 22.0), '\u{E708}', false);
                }
                if let Source::Video(_) | Source::Gif(_) = Source::parse(w) {
                    ui.p.icon('\u{E768}', rect(a.right() - 26.0, a.bottom() - 26.0, 20.0, 20.0), 12.0, skew_core::color::Color::WHITE);
                }
            });
        }
    }
    fn act(&mut self, act: Act, how: How, cx: &mut Cx<Self>) {
        match act {
            Act::Page(w) => {
                self.page = w;
                self.picked = 0;
                self.news.clear();
                self.dress(cx.link());
                self.find(cx.link());
                self.fields(cx);
                return;
            }
            Act::Choose(w) if w == SONG => {
                self.cfg.song = !(self.cfg.song && self.cfg.on);
                self.cfg.on |= self.cfg.song;
            }
            Act::Choose(w) if how.button == Button::Right => {
                let mut items = vec![];
                if !w.is_empty() {
                    let is = self.cfg.dark == w;
                    items.push(Item::new('\u{E708}', if is { tr("No longer in dark mode") } else { tr("Use in dark mode") }, Act::Dark(w.clone())));
                }
                if self.monitors.len() > 1 {
                    for (i, m) in self.monitors.iter().enumerate() {
                        items.push(Item::new('\u{E7F4}', &format!("{} {}", tr("Screen"), i + 1), Act::ChooseOn(w.clone(), m.name.clone())));
                    }
                }
                if self.cfg.library.contains(&w) {
                    if !items.is_empty() {
                        items.push(Item::Line);
                    }
                    items.push(Item::new('\u{E74D}', tr("Remove from this list"), Act::Forget(w)));
                }
                if !items.is_empty() {
                    cx.menu(how.at, items);
                }
                return;
            }
            Act::Choose(w) if self.tab == Tab::Turns => {
                let v = &mut self.cfg.turns.items;
                match v.iter().position(|i| *i == w) {
                    Some(i) => drop(v.remove(i)),
                    None if !w.is_empty() => v.push(w),
                    None => return,
                }
            }
            Act::Choose(w) => self.cfg.choose(&w, None),
            Act::Dark(w) => self.cfg.dark = if self.cfg.dark == w { String::new() } else { w },
            Act::Tab(t) => {
                self.tab = t;
                return;
            }
            Act::Polite => self.cfg.sound.polite = !self.cfg.sound.polite,
            Act::Shuffle => self.cfg.turns.shuffle = !self.cfg.turns.shuffle,
            Act::Every(n) => {
                let t = &mut self.cfg.turns;
                t.every = n;
                if n > 0 {
                    if t.items.is_empty() {
                        t.items = SCENES.iter().map(|s| format!("scene:{}", s.0)).collect();
                    }
                    self.cfg.on = true;
                    // Screens with one of their own would not take part.
                    self.cfg.screens.clear();
                }
            }
            Act::Skip => {
                host::tell(host::NEXT);
                return;
            }
            Act::Photo => {
                let owner = cx.window();
                let what = if self.cfg.widgets.get(self.picked).is_some_and(|w| w.kind == Kind::Folder) { Pick::Folder } else { Pick::Photo };
                cx.link().work(move |l| {
                    if let Some(f) = files(owner, what).pop() {
                        l.send(Msg::Photo(f));
                    }
                });
                return;
            }
            Act::ChooseOn(w, s) => self.cfg.choose(&w, Some(&s)),
            Act::Forget(w) => {
                self.cfg.library.retain(|l| *l != w);
                self.cfg.turns.items.retain(|l| *l != w);
            }
            Act::Add => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    let v = files(owner, Pick::Walls);
                    if !v.is_empty() {
                        l.send(Msg::Added(v));
                    }
                });
                return;
            }
            Act::On => self.cfg.on = !self.cfg.on,
            Act::Fit(f) => self.cfg.fit = f,
            Act::Battery(b) => self.cfg.play.on_battery = b,
            // The mouse does that while it is held.
            Act::Slide(r) => self.slide(r, how.at.0),
            Act::Plain => self.cfg.play = Play { on_battery: self.cfg.play.on_battery, frames: self.cfg.play.frames, ..Play::default() },
            Act::Put(k) => {
                let mut w = self.cfg.free(k, self.room());
                if k == Kind::Until {
                    // The next new year, until somebody has a better idea.
                    let y = Date::of(util::local_now()).y + 1;
                    (w.text, w.until) = (y.to_string(), Date::new(y, 1, 1).key());
                }
                if k == Kind::World {
                    w.text = "London, New York, Tokyo".into();
                }
                self.cfg.widgets.push(w);
                self.cfg.on = true;
                self.picked = self.cfg.widgets.len() - 1;
                cx.see("placed", self.picked);
                self.fields(cx);
                match k {
                    Kind::Note | Kind::Habit | Kind::Until | Kind::World => cx.focus(Some(TEXT)),
                    Kind::Photo | Kind::Folder => self.act(Act::Photo, how, cx),
                    _ => {}
                }
            }
            Act::Pick(i) => {
                self.picked = i;
                self.fields(cx);
                return;
            }
            Act::Remove(i) => {
                if i < self.cfg.widgets.len() {
                    self.cfg.widgets.remove(i);
                }
                self.picked = self.picked.min(self.cfg.widgets.len().saturating_sub(1));
                self.fields(cx);
            }
            Act::Plate => {
                if let Some(w) = self.cfg.widgets.get_mut(self.picked) {
                    w.plate = !w.plate;
                }
            }
            Act::Lock => self.cfg.locked = !self.cfg.locked,
            Act::Turn => self.cfg.play.turn = (self.cfg.play.turn + 1) % 4,
            Act::Apps => {
                // Names come from the files of the programs, which can take a moment.
                let has = self.cfg.rests.clone();
                cx.link().work(move |l| {
                    l.send(Msg::Open(how.at, open_apps(&has)));
                });
                return;
            }
            Act::Program => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    if let Some(f) = files(owner, Pick::Program).pop() {
                        l.send(Msg::Program(rest(&f)));
                    }
                });
                return;
            }
            Act::Wear(f) if how.button == Button::Right => {
                cx.menu(how.at, vec![Item::new('\u{E8B7}', tr("Show in folder"), Act::Show(f))]);
                return;
            }
            Act::Wear(f) => {
                let all = &mut self.cfg.skins;
                match all.iter().position(|w| w.file == f) {
                    Some(i) => {
                        all.remove(i);
                        self.picked = self.picked.min(all.len().saturating_sub(1));
                    }
                    None => {
                        let at = PLACES.into_iter().find(|p| !all.iter().any(|w| w.screen.is_empty() && (w.x, w.y) == *p)).unwrap_or((0.5, 0.5));
                        all.push(Worn { file: f, x: at.0, y: at.1, ..Worn::default() });
                        self.picked = all.len() - 1;
                        self.cfg.on = true;
                        cx.see("worn", self.picked);
                    }
                }
            }
            Act::Show(f) => {
                util::reveal(&pc::folder().join(f).display().to_string());
                return;
            }
            Act::Pack => {
                let owner = cx.window();
                cx.link().work(move |l| {
                    if let Some(f) = files(owner, Pick::Skin).pop() {
                        unpack(&l, &f);
                    }
                });
                return;
            }
            Act::Rest(r) => self.cfg.rests.push(r),
            Act::Unrest(i) => {
                if i < self.cfg.rests.len() {
                    self.cfg.rests.remove(i);
                }
            }
        }
        self.save();
    }
    fn drag(&mut self, d: Drag<Act>, _: &mut Cx<Self>) {
        match d.phase {
            Phase::Begin => {
                self.sliding = match d.act {
                    Some(Act::Slide(r)) => Some(r),
                    _ => None,
                };
                self.go(d.at.0);
            }
            Phase::Move => {
                self.go(d.at.0);
                // A photo has to be worked out again as a whole, so that waits for the end.
                if self.sliding.is_some() && self.sent.elapsed() > FOLLOW && Source::parse(&self.cfg.wallpaper).moves() {
                    self.save();
                }
            }
            Phase::End(_) => {
                self.go(d.at.0);
                if self.sliding.take().is_some() {
                    self.save();
                }
            }
        }
    }
    fn key(&mut self, k: Key, cx: &mut Cx<Self>) -> bool {
        match k.code {
            0x2E if self.page == Page::Widgets && cx.focused().is_none() => self.act(Act::Remove(self.picked), How::default(), cx),
            _ => return false,
        }
        true
    }
    fn typed(&mut self, field: skew_window::Id, text: &str, cx: &mut Cx<Self>) {
        let Some(w) = self.cfg.widgets.get_mut(self.picked) else { return };
        if field == TEXT {
            w.text = text.chars().take(400).collect();
        } else {
            let today = Date::of(util::local_now());
            w.until = day(text, today).map_or(String::new(), |d| d.key());
        }
        // The desktop follows once the fingers rest.
        self.typed += 1;
        cx.after(450, Msg::Typed(self.typed));
    }
    fn message(&mut self, m: Msg, cx: &mut Cx<Self>) {
        match m {
            Msg::Thumb(w, p) => {
                self.thumbs.insert(w, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                cx.only_rows("walls");
            }
            Msg::Cards(v) => {
                self.cards = v.into_iter().map(|(k, p)| (k, Bitmap::new(p.w, p.h, p.bgra))).collect();
                cx.only_rows("kinds");
            }
            Msg::Added(v) => self.add(v, cx),
            Msg::Typed(n) => {
                if n == self.typed {
                    self.save();
                }
            }
            Msg::Photo(f) => {
                if let Some(w) = self.cfg.widgets.get_mut(self.picked).filter(|w| matches!(w.kind, Kind::Photo | Kind::Folder)) {
                    w.text = f;
                    self.save();
                }
            }
            Msg::Another => {
                self.asked.retain(|c| !c.is_empty());
                self.look(cx.link());
            }
            Msg::Open(at, apps) => {
                let mut items: Vec<_> = apps.into_iter().map(|r| Item::new('\u{E737}', &r.name.clone(), Act::Rest(r))).collect();
                if !items.is_empty() {
                    items.push(Item::Line);
                }
                items.push(Item::new('\u{E8B7}', tr("Choose a program"), Act::Program));
                cx.menu(at, items);
            }
            Msg::Program(r) => {
                if !self.cfg.rests.iter().any(|o| o.is(&r.exe)) {
                    self.cfg.rests.push(r);
                    self.save();
                }
            }
            Msg::Found(all) => {
                self.asked.extend(all.iter().map(|f| format!("{SKIN}{f}")).filter(|f| !self.asked.contains(f)).collect::<Vec<_>>());
                self.skins = all;
            }
            Msg::Skin(f, p) => {
                self.thumbs.insert(format!("{SKIN}{f}"), p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                cx.only_rows("skins");
            }
            Msg::Package(p) => {
                // Windows moves no folder out of which a font is shown.
                let new = |w: &Worn| p.about.folders.iter().any(|f| w.file.split('\\').next().is_some_and(|o| o.eq_ignore_ascii_case(f)));
                let (away, stay): (Vec<_>, Vec<_>) = self.cfg.skins.drain(..).partition(new);
                self.cfg.skins = stay;
                let wait = !away.is_empty();
                if wait {
                    self.away.extend(away);
                    self.save();
                }
                cx.link().work(move |l| {
                    if wait {
                        std::thread::sleep(Duration::from_millis(800));
                    }
                    l.send(Msg::Installed(p.install(&pc::folder(), &util::data_dir().join("skins-before"))));
                });
            }
            Msg::Installed(done) => {
                if !self.away.is_empty() {
                    let away = std::mem::take(&mut self.away);
                    self.cfg.skins.extend(away);
                    self.save();
                }
                self.news = match done {
                    Ok(p) => {
                        // Drawn again, since they may look different.
                        let old = |f: &str| f.strip_prefix(SKIN).is_some_and(|f| p.skins.iter().any(|s| s.eq_ignore_ascii_case(f)));
                        self.asked.retain(|a| !old(a));
                        self.page = Page::Skins;
                        self.find(cx.link());
                        // Those it was made for see it at once.
                        if let Some(f) = p.first.filter(|f| !self.cfg.skins.iter().any(|w| w.file == *f)) {
                            self.act(Act::Wear(f), How::default(), cx);
                        }
                        let made = if p.author.is_empty() { p.name } else { format!("{} · {}", p.name, p.author) };
                        if p.programs > 0 {
                            format!("{made}\n{}", tr("Programs in it were left out, so some of it may not work."))
                        } else {
                            made
                        }
                    }
                    Err(Trouble::Broken | Trouble::Empty | Trouble::Outside) => tr("This is not a skin that can be used here.").into(),
                    Err(Trouble::TooLarge) => tr("This file is too large.").into(),
                    Err(Trouble::Disk(why)) => why,
                };
            }
            Msg::Front => {
                util::foreground(hwnd(cx.window()));
                cx.still();
            }
        }
    }
    fn active(&mut self, on: bool, cx: &mut Cx<Self>) {
        // Widgets are moved on the desktop itself.
        if on && !self.dry {
            self.cfg = Desktop::load(&Desktop::path(&util::data_dir()));
            self.picked = self.picked.min(self.cfg.widgets.len().saturating_sub(1));
            self.song = guest::program().is_some();
            self.monitors = util::monitors();
            // The one of Windows may be another one by now.
            self.asked.retain(|c| !c.is_empty());
            self.look(cx.link());
            self.dress(cx.link());
            self.find(cx.link());
            self.fields(cx);
        }
    }
    fn dropped(&mut self, files: Vec<String>, _: Option<Act>, cx: &mut Cx<Self>) {
        let (skins, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| packed(f));
        // One after the other: each may have to take others off the desktop.
        if !skins.is_empty() {
            self.page = Page::Skins;
            cx.link().work(move |l| skins.iter().for_each(|f| unpack(&l, f)));
        }
        self.add(files, cx);
    }
}
impl Studio {
    fn add(&mut self, files: Vec<String>, cx: &mut Cx<Self>) {
        let good: Vec<_> = files.into_iter().filter(|f| Source::parse(f) != Source::Windows).collect();
        if good.is_empty() {
            return;
        }
        for f in good.iter().rev() {
            if self.tab == Tab::Turns {
                self.cfg.remember(f);
                if !self.cfg.turns.items.contains(f) {
                    self.cfg.turns.items.push(f.clone());
                }
            } else {
                self.cfg.choose(f, None);
            }
        }
        self.look(cx.link());
        self.save();
    }
}

fn packed(f: &str) -> bool {
    f.rsplit('.').next().is_some_and(|e| ["rmskin", "zip"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}
/// Look into a package. Blocks.
fn unpack(l: &Link<Msg>, file: &str) {
    l.send(match Package::open(file.as_ref()) {
        Ok(p) => Msg::Package(Box::new(p)),
        Err(e) => Msg::Installed(Err(e)),
    });
}
fn rest(path: &str) -> Rest {
    Rest { exe: path.rsplit('\\').next().unwrap_or(path).into(), name: wins::describe(path) }
}
/// The programs with a window, without ours and those in `has`, by name.
fn open_apps(has: &[Rest]) -> Vec<Rest> {
    let own = std::env::current_exe().map_or(String::new(), |p| p.to_string_lossy().to_lowercase());
    let mut v: Vec<Rest> = vec![];
    for w in wins::Lister::default().list() {
        if !w.exe.is_empty() && w.exe.to_lowercase() != own && !has.iter().chain(&v).any(|r| r.is(&w.exe)) {
            v.push(rest(&w.exe));
        }
    }
    v.sort_by_key(|r| r.name.to_lowercase());
    v
}
/// Call back whenever Windows has written down another wallpaper or colour. Blocks until `f` says that is enough.
fn wallpapers(f: impl Fn() -> bool) {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel"), None, KEY_NOTIFY, &mut key).is_err() {
            return;
        }
        while RegNotifyChangeKeyValue(key, true, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_ok() {
            // It writes several things, and then makes its own copy of the picture.
            std::thread::sleep(Duration::from_millis(700));
            if !f() {
                return;
            }
        }
    }
}

/// What somebody is asked to choose.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Walls,
    Photo,
    Folder,
    Program,
    Skin,
}
/// Let somebody choose files. Blocks.
fn files(owner: isize, what: Pick) -> Vec<String> {
    let ask = || -> Result<Vec<String>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            if what == Pick::Folder {
                d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
                d.Show(Some(hwnd(owner)))?;
                return Ok(vec![util::take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)]);
            }
            if let Pick::Program | Pick::Skin = what {
                let ends = if what == Pick::Skin { w!("*.rmskin;*.zip") } else { w!("*.exe") };
                d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: ends, pszSpec: ends }])?;
                d.SetOptions(FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
                d.Show(Some(hwnd(owner)))?;
                return Ok(vec![util::take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)]);
            }
            let name = HSTRING::from(tr("Pictures and videos"));
            let films: &[&str] = if what == Pick::Photo { &[] } else { &VIDEOS };
            let ends: Vec<_> = films.iter().chain(&PICTURES).chain(&["gif"]).map(|e| format!("*.{e}")).collect();
            let ends = HSTRING::from(ends.join(";"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(ends.as_ptr()) }])?;
            d.SetOptions(if what == Pick::Photo { FILEOPENDIALOGOPTIONS(0) } else { FOS_ALLOWMULTISELECT } | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            d.Show(Some(hwnd(owner)))?;
            let all = d.GetResults()?;
            (0..all.GetCount()?).map(|i| all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH).map(util::take)).collect()
        }
    };
    ask().unwrap_or_default()
}

/// `skew --wallpaper`, on the page for widgets with `widgets`, and on the one for skins with `skins`, behind
/// which packages to install can stand.
pub fn open(args: &[String]) -> Result<()> {
    let page = match args.first().map(String::as_str) {
        Some("widgets") => Page::Widgets,
        Some("skins") => Page::Skins,
        _ => Page::Walls,
    };
    let packs: Vec<_> = args.iter().skip(1).filter(|a| packed(a)).cloned().collect();
    unsafe {
        let front = CreateEventW(None, false, false, w!("Local\\SkewWallpaper-Show"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return SetEvent(front);
        }
        let front = front.0 as isize;
        run(Options { name: "Skew.Wallpaper", size: SIZE, least: (760.0, 600.0) }, move |l| {
            let mut s = Studio::new(Desktop::load(&Desktop::path(&util::data_dir())), page, false);
            s.look(l.clone());
            s.dress(l.clone());
            s.find(l.clone());
            if !packs.is_empty() {
                l.work(move |l| packs.iter().for_each(|f| unpack(&l, f)));
            }
            l.work(|l| wallpapers(|| l.send(Msg::Another)));
            l.work(move |l| while WaitForSingleObject(HANDLE(front as _), INFINITE) == WAIT_OBJECT_0 && l.send(Msg::Front) {});
            s
        })
    }
}
/// How that window looks, without one.
pub fn picture(page: Page, tab: Tab, dark: bool) -> Result<Pixels> {
    let mut s = Studio::new(shots::full("folds"), page, true);
    s.tab = tab;
    (s.song, s.cfg.song) = (true, true);
    if tab == Tab::Look {
        // With what is there for files.
        s.cfg.dark = "beach.jpg".into();
    } else {
        s.cfg.rests = [("blender.exe", "Blender"), ("obs64.exe", "OBS Studio")].map(|(e, n)| Rest { exe: e.into(), name: n.into() }).to_vec();
        s.cfg.sound.volume = 0.4;
        s.cfg.turns = Turns { every: 60, shuffle: true, items: vec!["scene:folds".into(), "scene:snow".into(), "scene:ink".into()] };
        s.cfg.dark = "scene:ink".into();
    }
    if page == Page::Widgets {
        s.cards = shots::cards(1.0, shots::usual())?.into_iter().map(|(k, p)| (k, Bitmap::new(p.w, p.h, p.bgra))).collect();
    }
    for c in s.choices().into_iter().filter(|c| c != SONG) {
        let of = c.clone();
        let p = shots::apart(move || shots::wallpaper(&Source::parse(&of), (512, 288), Fit::Fill, &Play::default())).ok();
        s.thumbs.insert(c, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
    }
    if page == Page::Skins {
        // Those of the tests, as if somebody had them.
        let folder = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/skins"));
        s.skins = skins::all(folder);
        for f in &s.skins {
            let p = skins::small(folder, f, 3);
            s.thumbs.insert(format!("{SKIN}{f}"), p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
        }
        s.cfg.skins = s.skins.iter().map(|f| Worn { file: f.clone(), ..Worn::default() }).collect();
    }
    s.picked = if page == Page::Skins { 0 } else { 1 };
    s.cfg.play.saturation = 0.2;
    snapshot(&s, size(SIZE), 2.0, dark, 0.0)
}
