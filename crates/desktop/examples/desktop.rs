//! The desktop on its own, without the dock: `desktop`, or what comes after `skew`, `--desktop` and `--wallpaper`.
//! `desktop --picture out.png folds|ridges|snow|ink|choose|widgets [light] [de]` draws how it looks.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use skew_desktop::{shots, studio};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::HiDpi::*;
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (first, rest) = args.split_first().map_or(("", &args[..]), |(f, r)| (f.as_str(), r));
    match first {
        "--picture" => {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let dark = !rest.iter().any(|a| a == "light");
            if let Some(l) = rest.iter().skip(2).find(|a| skew_core::i18n::find(a).is_some()) {
                skew_core::i18n::set_language(l);
            }
            let p = match rest[1].as_str() {
                "choose" => studio::picture(false, dark)?,
                "widgets" => studio::picture(true, dark)?,
                scene => shots::desktop(shots::full(scene), (1920, 1080), 1.25, dark)?,
            };
            return skew_platform::image::save_png(rest[0].as_ref(), &p);
        }
        "--wallpaper" => skew_desktop::choose(rest),
        "--desktop" => skew_desktop::run(rest),
        _ => skew_desktop::run(&args),
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
