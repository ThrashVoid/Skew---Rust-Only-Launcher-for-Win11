//! Videos on screen, for every part of Skew that shows them.
//!
//! [`Player`] plays a file with its sound. Windows unpacks the pictures on the graphics card and hands them straight to the
//! compositor, so none of them passes through the program. [`pictures`] takes single small ones out, for a strip or a list.
//! [`recode`] packs a few pictures again where a video is cut between two key pictures.
//! There is no format in here: what plays is what Windows can play.
#![cfg(windows)]
mod player;
mod recode;
mod still;

pub use player::{News, Player};
pub use recode::recode;
pub use still::pictures;

use std::path::Path;
use windows::core::{h, Result, HSTRING};
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::System::WinRT::CreateRandomAccessStreamOnFile;

/// Only for reading, whatever happens.
fn file(path: &Path) -> Result<IRandomAccessStream> {
    unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(path), 0) }
}
fn kind(path: &Path) -> &'static HSTRING {
    match path.extension().map(|e| e.to_ascii_lowercase()).and_then(|e| e.into_string().ok()).as_deref() {
        Some("mov" | "qt") => h!("video/quicktime"),
        Some("mkv") => h!("video/x-matroska"),
        Some("webm") => h!("video/webm"),
        Some("avi") => h!("video/avi"),
        Some("wmv" | "asf") => h!("video/x-ms-wmv"),
        Some("mpg" | "mpeg" | "m2v") => h!("video/mpeg"),
        Some("ts" | "m2ts" | "mts") => h!("video/vnd.dlna.mpeg-tts"),
        Some("3gp" | "3gpp" | "3g2") => h!("video/3gpp"),
        _ => h!("video/mp4"),
    }
}
