//! The file manager. What can be decided without Windows is decided here without it, and tested everywhere:
//! names, order, what is selected, and above all what happens to people's files.
pub mod list;
pub mod names;
pub mod ops;
pub mod takeover;
pub mod trail;
pub mod undo;

#[cfg(windows)]
mod app;
#[cfg(windows)]
pub mod disk;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod window;
#[cfg(windows)]
pub use window::{picture, run};
