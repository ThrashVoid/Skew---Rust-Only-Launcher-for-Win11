//! The desktop on its own, without the dock: `desktop`, or what comes after `skew`, `--desktop` and `--wallpaper`.
//! `desktop --picture out.png skin folder Name\\File.ini` draws a skin, and
//! `desktop --picture out.png folds|ridges|snow|ink|choose|sound|turns|pauses|widgets|sheet [light] [de]` draws how it looks.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use skew_desktop::{shots, skins, studio};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::HiDpi::*;
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (first, rest) = args.split_first().map_or(("", &args[..]), |(f, r)| (f.as_str(), r));
    if matches!(first, "--picture" | "--listen") {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }
    match first {
        "--picture" => {
            let dark = !rest.iter().any(|a| a == "light");
            if let Some(l) = rest.iter().skip(2).find(|a| skew_core::i18n::find(a).is_some()) {
                skew_core::i18n::set_language(l);
            }
            let p = match rest[1].as_str() {
                "choose" => studio::picture(studio::Page::Walls, studio::Tab::Look, dark)?,
                "sound" => studio::picture(studio::Page::Walls, studio::Tab::Sound, dark)?,
                "turns" => studio::picture(studio::Page::Walls, studio::Tab::Turns, dark)?,
                "pauses" => studio::picture(studio::Page::Walls, studio::Tab::Rests, dark)?,
                "skins" => studio::picture(studio::Page::Skins, studio::Tab::Look, dark)?,
                "widgets" => studio::picture(studio::Page::Widgets, studio::Tab::Look, dark)?,
                "sheet" => shots::sheet(dark)?,
                "skin" => skins::picture(rest[2].as_ref(), &rest[3], 2.0, 3)?,
                scene => shots::desktop(shots::full(scene), (1920, 1080), 1.25, dark)?,
            };
            return skew_platform::image::save_png(rest[0].as_ref(), &p);
        }
        // What can be heard in a file: the length, where it was after a jump, and how loud it is. For the tests.
        "--listen" => {
            let mut r = skew_desktop::sound::Reader::open(&rest[0])?;
            let mut part = vec![0f32; r.rate as usize];
            r.seek(1.0)?;
            r.take(&mut part)?;
            let loud = part.iter().fold(0f32, |m, v| m.max(v.abs()));
            // Past the end it begins again.
            let after = r.at;
            for _ in 0..8 {
                r.take(&mut part)?;
            }
            let _ = std::fs::write(&rest[1], format!("length {:.2} after {after:.2} loud {loud:.2} round {:.2}", r.length, r.at));
        }
        "--wallpaper" => skew_desktop::choose(rest),
        "--desktop" => skew_desktop::run(rest),
        _ => skew_desktop::run(&args),
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
