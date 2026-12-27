//! Pictures of what is not on the desktop: for the cards in the window where it is chosen, and for people to look at.
use crate::faces::{self, Facts};
use crate::{gpu, media, wall};
use skew_compose::{Bitmap, Gfx};
use skew_core::color::{Color, Palette};
use skew_core::config::Look;
use skew_core::date::Date;
use skew_core::desktop::{Desktop, Fit, Kind, Play, Source, Widget};
use skew_core::feeds::{Sky, Weather};
use skew_core::i18n::tr;
use skew_core::store::Todo;
use skew_core::{color, rect, Rect};
use skew_platform::image::Pixels;
use skew_platform::media::Track;
use skew_platform::power::Battery;
use skew_platform::stats::Stats;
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

/// Something for every widget to show.
pub fn sample() -> Facts {
    let cover = wallpaper(&Source::Scene("folds".into()), (220, 220), Fit::Fill, &Play { hue: 0.45, ..Play::default() });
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
        weather: Some(Weather { temp: 21.0, sky: Sky::Partly, day: true, days, feels: 21.0, wind: 8.0, humidity: 60.0, hours: vec![] }),
        track: Some(Track {
            title: "Slow Light".into(),
            artist: "Paper Harbour".into(),
            playing: true,
            can_prev: true,
            can_next: true,
            app: String::new(),
            cover: None,
            position: 0.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_seek: false,
            sources: 1,
        }),
        todos: vec![todo("Water the plants", false), todo("Send the photos", false), todo("Book the train", false), todo("Call the bank", true)],
        battery: Some(Battery { percent: 72, plugged: false, charging: false, saver: false, minutes: Some(214) }),
        stats: Stats { cpu: 0.23, mem_used: 9, mem_total: 16, ..Default::default() },
        cover: cover.ok().map(|p| Bitmap::new(p.w, p.h, p.bgra)),
        ..Default::default()
    }
}
fn colours(dark: bool, accent: Option<Color>) -> Palette {
    Palette::new(dark, accent.or_else(|| Color::parse(Look::OWN)).unwrap_or(Color::WHITE), 0.55)
}

/// Every widget at a size that fits a card, over nothing.
pub fn cards(scale: f32) -> Result<Vec<(Kind, Pixels)>> {
    apart(move || {
        let gfx = Gfx::new()?;
        let facts = sample();
        Kind::ALL
            .into_iter()
            .map(|k| {
                let (w, h) = k.size();
                let px = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
                let plate = Widget::new(k, 0.0, 0.0).plate;
                let bgra = gfx.offscreen(px.0, px.1, scale, |p| {
                    faces::draw(p, k, plate, colours(true, None), &facts);
                })?;
                Ok((k, Pixels { w: px.0, h: px.1, bgra }))
            })
            .collect()
    })
}

/// A whole desktop, without its icons.
pub fn desktop(cfg: Desktop, size: (u32, u32), scale: f32, dark: bool) -> Result<Pixels> {
    apart(move || {
        let behind = wallpaper(&cfg.source(""), size, cfg.fit, &cfg.play)?;
        let accent = color::accent(&behind.shrink(256, 256 * size.1 / size.0).rgba()).map(|c| color::readable(color::vivid(c)));
        let behind = Bitmap::new(behind.w, behind.h, behind.bgra);
        let gfx = Gfx::new()?;
        let facts = sample();
        let bgra = gfx.offscreen(size.0, size.1, scale, |p| {
            let a: Rect = p.area();
            p.image(&behind, a, 0.0, 1.0);
            let room = rect(20.0, 20.0, a.w - 40.0, a.h - 116.0);
            for w in &cfg.widgets {
                p.inner(w.place(room), |p| {
                    faces::draw(p, w.kind, w.plate, colours(dark || !w.plate, accent), &facts);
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
