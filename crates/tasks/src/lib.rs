//! The task manager: what runs, what it costs, and how to end it.
//!
//! It is a process of its own, so it comes up when the dock does not answer. [`open`] is for the dock: it starts the
//! task manager, and the one of Windows if that does not work out.
pub mod model;
#[cfg(windows)]
mod open;
#[cfg(windows)]
mod view;

#[cfg(windows)]
pub use open::{open, run};
