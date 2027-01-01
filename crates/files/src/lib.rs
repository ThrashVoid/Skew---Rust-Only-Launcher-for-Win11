//! Folders open in Skew. The file explorer itself is a program of its own, `skewfiles.exe` (`explorer/` in the repository).
//! Everything asks for it through `skew.exe --files`, also Windows: so a folder still opens when that file is missing.
pub mod takeover;

#[cfg(windows)]
mod open;
#[cfg(windows)]
mod ready;
#[cfg(windows)]
pub use {open::run, ready::ready};
