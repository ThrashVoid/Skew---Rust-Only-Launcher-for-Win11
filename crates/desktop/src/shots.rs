//! Pictures of what is not on the desktop: for the cards in the window where it is chosen, and for people to look at.
use crate::faces::{self, Facts};
use crate::far::{self, Machine};
use crate::{gpu, media, wall};
use skew_compose::{Bitmap, Gfx};
use skew_core::color::{Color, Palette};
use skew_core::date::Date;
use skew_core::desktop::{Desktop, Fit, Kind, Play, Source, Widget};
use skew_core::feeds::{Rate, Sky, Weather};
use skew_core::i18n::tr;
use skew_core::lyrics::Line;
use skew_core::store::{OwnEvent, Todo};
use skew_core::{color, rect, Rect};
use skew_platform::audio::{Device, Session, Sound};
use skew_platform::image::Pixels;
use skew_platform::media::Track;
use skew_platform::power::Battery;
use skew_platform::stats::{Disk, Process, Stats};
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::*;

/// Drawing needs a thread with a queue of its own. This makes one, and waits for what comes out.
pub fn apart<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let t = std::thread::spawn(move || unsafe {
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        f()
    });
    t.join().map_err(|_| Error::from(E_FAIL))?
}

/// One wallpaper, as large as asked. Call it from a thread that may take its time.
pub fn wallpaper(source: &Source, size: (u32, u32), fit: Fit, play: &Play) -> Result<Pixels> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    match source {
        Source::Windows => {
            use skew_platform::wallpaper;
            Ok(wallpaper::pixels(&wallpaper::current(0, 0), size.0, size.1))
        }
        Source::Picture(p) => media::photo(p, fit, size, play),
        s => wall::still(Rc::new(gpu::Gpu::new(false)?), s, size, fit, play),
    }
}

/// A widget with something in it, for those that show what somebody has written.
pub fn example(kind: Kind) -> Widget {
    let mut w = Widget::new(kind, 0.0, 0.0);
    match kind {
        Kind::Note => w.text = tr("Pick up the parcel and call the plumber").into(),
        Kind::Until => {
            w.text = tr("Holidays").into();
            w.until = Date::of(skew_platform::util::local_now()).add(23).key();
        }
        Kind::Habit => w.text = tr("Read").into(),
        Kind::World => w.text = "London, New York, Tokyo, Delhi".into(),
        Kind::Folder => w.text = tr("Holidays").into(),
        _ => {}
    }
    w
}
/// Something for every widget to show.
pub fn sample() -> Facts {
    let cover = wallpaper(&Source::Scene("folds".into()), (220, 220), Fit::Fill, &Play { hue: 0.45, ..Play::default() });
    let photo = wallpaper(&Source::Scene("ridges".into()), (560, 420), Fit::Fill, &Play::default());
    // Icons that every Windows has.
    let icon = |f: &str| skew_platform::apps::icon(&format!(r"C:\Windows{f}"), 96);
    let pictures = [("Beach", ""), ("Route", ""), ("Packing list", r"\System32\notepad.exe"), ("Camera.ini", r"\win.ini")].map(|(n, f)| (n, icon(f)));
    let now = skew_platform::util::local_now();
    let today = Date::of(now);
    let sky = [Sky::Partly, Sky::Clear, Sky::Clear, Sky::Partly, Sky::Rain, Sky::Cloudy, Sky::Clear];
    let days = sky.iter().enumerate().map(|(i, s)| (today.add(i as i64), 14.0 + (i % 3) as f32, 22.0 + (i * 2 % 5) as f32, *s)).collect();
    let todo = |text: &str, done| Todo { text: text.into(), done, day: today };
    Facts {
        now: now - now.rem_euclid(86400) + 10 * 3600 + 24 * 60,
        h24: true,
        monday: true,
        town: "Lisboa".into(),
        weather: Some(Weather {
            temp: 21.0,
            sky: Sky::Partly,
            day: true,
            days,
            feels: 21.0,
            wind: 8.0,
            humidity: 60.0,
            hours: (0..24).map(|i| ((10 + i as u8) % 24, 21.0 + (i as f32 * 0.5).sin() * 4.0, sky[i / 4 % 7], 0.1)).collect(),
        }),
        track: Some(Track {
            title: "Slow Light".into(),
            artist: "Paper Harbour".into(),
            playing: true,
            can_prev: true,
            can_next: true,
            app: String::new(),
            cover: None,
            position: 6.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_seek: false,
            sources: 1,
        }),
        todos: vec![todo("Water the plants", false), todo("Send the photos", false), todo("Book the train", false), todo("Call the bank", true)],
        cores: [0.42, 0.18, 0.66, 0.09, 0.31, 0.77, 0.12, 0.25].into(),
        traffic: (0..faces::TRAFFIC).map(|i| i as f64 / 4.0).map(|t| (1.9e6 * (1.2 + t.sin() + (t * 2.7).sin() * 0.6).max(0.05), 2.4e5 * (1.1 + (t * 1.7).cos()))).collect(),
        busy: [("Blender", 0.31, 1_900_000_000), ("Firefox", 0.08, 940_000_000), ("Code", 0.04, 610_000_000), ("Explorer", 0.01, 120_000_000)]
            .map(|(n, cpu, memory)| Process { exe: format!("{n}.exe"), cpu, memory })
            .into(),
        sound: Sound {
            volume: 0.62,
            muted: false,
            device: "a".into(),
            devices: [("a", "Speakers", false), ("b", "Headphones", true), ("c", "TV", false)].map(|(id, n, headphones)| Device { id: id.into(), name: n.into(), headphones }).into(),
            sessions: [("SkewPlay", 0.8, true), ("Firefox", 0.45, true), ("Discord", 1.0, false)].map(|(n, volume, playing)| Session { exe: format!("{n}.exe"), volume, muted: false, playing }).into(),
        },
        levels: [0.85, 0.55, 0.95, 0.40, 0.62],
        place: Some((38.72, -9.14)),
        events: [("Dentist", 0, 15 * 60), ("Team lunch", 1, 12 * 60 + 30), ("Flight to Rome", 3, 7 * 60)].map(|(t, d, m)| OwnEvent { title: t.into(), start: today.add(d).at(m) }).into(),
        screen: [("Blender.exe", 9400), ("Firefox.exe", 5200), ("Code.exe", 3100), ("Discord.exe", 1300)].map(|(n, s)| (n.to_string(), s)).into(),
        habits: [(tr("Read").to_string(), [0, 1, 2, 3, 5, 6].map(|n| today.add(-n).key()).into())].into(),
        focus: faces::Focus { left: 17 * 60 + 42, runs: true, rest: false },
        photos: [(String::new(), photo.ok().map(|p| Bitmap::new(p.w, p.h, p.bgra)))].into(),
        // As seen from Lisbon in winter.
        cities: [("London", 0), ("New York", -5), ("Tokyo", 9), ("Delhi", 5)].map(|(c, h)| (c.to_string(), Some(h * 3600 + if c == "Delhi" { 1800 } else { 0 }))).into(),
        words: ["Every window holds a little sky", "Slow light, slow light", "Carry me over the harbour", "Until the morning finds us"]
            .iter()
            .enumerate()
            .map(|(i, t)| Line { at: i as f64 * 5.0, text: (*t).into() })
            .collect(),
        folders: [(tr("Holidays").to_string(), pictures.into_iter().map(|(n, p)| (n.to_string(), p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))).collect())].into(),
        machine: Machine { name: "ATELIER".into(), windows: "Windows 11 25H2".into(), processor: "AMD Ryzen 7 7840U".into(), graphics: "AMD Radeon 780M".into(), memory: 32 << 30 },
        spelled: far::spell(&[10, 24], skew_core::i18n::tag()).unwrap_or_default(),
        clips: ["https://www.rust-lang.org", tr("Pick up the parcel and call the plumber"), "#7aa2f7"].map(String::from).into(),
        radios: (Some(true), Some(false)),
        dark: true,
        apps: [(
            String::new(),
            ["explorer.exe", r"System32\notepad.exe", "regedit.exe", r"System32\mspaint.exe", r"System32\Taskmgr.exe", r"System32\calc.exe"]
                .map(|f| {
                    let p = skew_platform::apps::icon(&format!(r"C:\Windows\{f}"), 96);
                    (f.to_string(), skew_platform::util::file_stem(f), p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))
                })
                .into(),
        )]
        .into(),
        rates: [(
            String::new(),
            Some(
                [("EUR", 0.8492, 0.004), ("GBP", 0.7416, -0.003), ("INR", 89.84, 0.002), ("JPY", 156.3, -0.005)]
                    .map(|(code, now, by)| Rate { code: code.into(), days: (0..22).map(|i| i as f64 - 21.0).map(|d| now * (1.0 + by * d / 4.0 + by * (d * 0.9).sin())).collect() })
                    .into(),
            ),
        )]
        .into(),
        name: "Ada".into(),
        swatches: color::swatches(&folds(), faces::SWATCHES),
        watch: faces::Watch { before: std::time::Duration::from_secs(754), since: None },
        screens: vec![faces::Display { size: (2560, 1440), hertz: 165, scale: 1.25 }],
        github: "ada".into(),
        code: (0..371).map(|i: i64| (today.add(i - 370), [0, 2, 1, 3, 4, 0, 1, 0, 2, 0, 1][(i * i * 7 + i * i / 9 + i / 5) as usize % 11], (i * i) as u32 % 7)).collect(),
        battery: Some(Battery { percent: 72, plugged: false, charging: false, saver: false, minutes: Some(214) }),
        stats: Stats {
            cpu: 0.23,
            mem_used: 9,
            mem_total: 16,
            disks: [('C', 0.61, 1e12), ('D', 0.34, 2e12)]
                .map(|(letter, used, total)| Disk { letter, label: String::new(), free: (total * (1.0 - used)) as u64, total: total as u64, busy: 0.0 })
                .into(),
            ..Default::default()
        },
        cover: cover.ok().map(|p| Bitmap::new(p.w, p.h, p.bgra)),
        ..Default::default()
    }
}
fn colours(dark: bool, accent: Color) -> Palette {
    Palette::new(dark, accent, 0.55)
}
/// A small picture of the scene that the pictures for people go by.
fn folds() -> Vec<u8> {
    wallpaper(&Source::Scene("folds".into()), (256, 144), Fit::Fill, &Play::default()).map(|p| p.rgba()).unwrap_or_default()
}
/// The accent that goes with it.
pub fn usual() -> Color {
    color::theme(&folds())
}

/// Every widget at a size that fits a card, over nothing.
pub fn cards(scale: f32, accent: Color) -> Result<Vec<(Kind, Pixels)>> {
    apart(move || {
        let gfx = Gfx::new()?;
        let facts = sample();
        Kind::ALL
            .into_iter()
            .map(|k| {
                let (w, h) = k.size();
                let px = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
                let w = example(k);
                let bgra = gfx.offscreen(px.0, px.1, scale, |p| {
                    faces::draw(p, &w, colours(true, accent), &facts);
                })?;
                Ok((k, Pixels { w: px.0, h: px.1, bgra }))
            })
            .collect()
    })
}

/// All widgets side by side, for whoever looks after them.
pub fn sheet(dark: bool) -> Result<Pixels> {
    const CELL: (f32, f32) = (440.0, 270.0);
    let (cols, rows) = (6, Kind::ALL.len().div_ceil(6));
    let size = ((CELL.0 as usize * cols) as u32, (CELL.1 as usize * rows) as u32);
    apart(move || {
        let gfx = Gfx::new()?;
        let (facts, accent) = (sample(), usual());
        let bgra = gfx.offscreen(size.0, size.1, 1.0, |p| {
            p.fill(p.area(), 0.0, if dark { color::rgb(0x3a3350) } else { color::rgb(0xcfd6e4) });
            for (i, k) in Kind::ALL.into_iter().enumerate() {
                let cell = rect((i % cols) as f32 * CELL.0, (i / cols) as f32 * CELL.1, CELL.0, CELL.1);
                p.inner(cell.center(k.size().0, k.size().1), |p| drop(faces::draw(p, &example(k), colours(dark, accent), &facts)));
            }
        })?;
        Ok(Pixels { w: size.0, h: size.1, bgra })
    })
}

/// A whole desktop, without its icons.
pub fn desktop(cfg: Desktop, size: (u32, u32), scale: f32, dark: bool) -> Result<Pixels> {
    apart(move || {
        let behind = wallpaper(&cfg.source(""), size, cfg.fit, &cfg.play)?;
        let accent = color::theme(&behind.shrink(256, 256 * size.1 / size.0).rgba());
        let behind = Bitmap::new(behind.w, behind.h, behind.bgra);
        let gfx = Gfx::new()?;
        let facts = sample();
        let bgra = gfx.offscreen(size.0, size.1, scale, |p| {
            let a: Rect = p.area();
            p.image(&behind, a, 0.0, 1.0);
            let room = rect(20.0, 20.0, a.w - 40.0, a.h - 116.0);
            for w in &cfg.widgets {
                p.inner(w.place(room), |p| {
                    faces::draw(p, w, colours(dark || !w.plate, accent), &facts);
                });
            }
        })?;
        Ok(Pixels { w: size.0, h: size.1, bgra })
    })
}
/// A desktop with a bit of everything on it.
pub fn full(scene: &str) -> Desktop {
    let w = Widget::new;
    let widgets = if scene == "ink" {
        vec![w(Kind::Dots, 0.5, 0.2), w(Kind::Year, 0.5, 0.52), w(Kind::System, 1.0, 1.0)]
    } else if scene == "ridges" {
        vec![w(Kind::Dial, 0.0, 0.0), w(Kind::Todo, 0.0, 1.0), w(Kind::Battery, 1.0, 0.0)]
    } else if scene == "snow" {
        let e = |k, x, y| Widget { x, y, ..example(k) };
        vec![
            e(Kind::Tall, 0.5, 0.0),
            e(Kind::Hands, 0.0, 0.0),
            e(Kind::Hours, 1.0, 0.0),
            e(Kind::Record, 0.0, 1.0),
            e(Kind::Levels, 0.24, 1.0),
            e(Kind::Focus, 1.0, 1.0),
            e(Kind::Sky, 1.0, 0.36),
            e(Kind::Habit, 0.0, 0.47),
            e(Kind::Note, 0.62, 1.0),
        ]
    } else {
        vec![w(Kind::Clock, 0.5, 0.1), w(Kind::Weather, 0.0, 0.0), w(Kind::Calendar, 1.0, 0.0), w(Kind::Music, 0.0, 1.0), w(Kind::Todo, 1.0, 1.0)]
    };
    Desktop { on: true, wallpaper: format!("scene:{scene}"), widgets, ..Desktop::default() }
}
/// The name people read for a wallpaper.
pub fn name(what: &str) -> String {
    match Source::parse(what) {
        Source::Scene(n) => skew_core::desktop::SCENES.iter().find(|s| s.0 == n).map_or(n.clone(), |s| tr(s.1).into()),
        Source::Windows => tr("From Windows").into(),
        Source::Video(p) | Source::Gif(p) | Source::Picture(p) => skew_platform::util::file_stem(&p),
    }
}
