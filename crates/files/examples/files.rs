//! The file manager on its own: `files [path]` opens it, `files --picture list out.png [light]` draws it.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args[..] {
        [p, what, out, rest @ ..] if p == "--picture" => {
            let made = skew_files::picture(what, !rest.iter().any(|a| a == "light"));
            skew_platform::image::save_png(out.as_ref(), &made.unwrap()).unwrap();
        }
        [t, how] if t == "--take-over" => skew_files::takeover::set(how == "on").unwrap(),
        _ => skew_files::run(&args),
    }
}
#[cfg(not(windows))]
fn main() {}
