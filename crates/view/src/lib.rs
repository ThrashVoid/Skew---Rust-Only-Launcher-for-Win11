//! The picture viewer and the video player, one window for both: `skew --view [files]`.
//!
//! It is a process of its own, so it costs the dock nothing, and all of its memory is gone when it is closed.
//! What is decided is in [`frame`], [`words`] and [`left`]; [`kinds`] tells Windows which files it can open.
pub mod frame;
pub mod kinds;
pub mod left;
#[cfg(windows)]
mod photo;
#[cfg(windows)]
mod show;
#[cfg(windows)]
mod view;
pub mod words;

#[cfg(windows)]
pub use view::run;
