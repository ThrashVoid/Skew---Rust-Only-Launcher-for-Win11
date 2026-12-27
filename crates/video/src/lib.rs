//! The video editor: mark pieces of videos, put them in order, save them as a new one.
//!
//! It is a process of its own, `skew --video [files]`, so it costs the dock nothing and takes nothing down with it.
//! [`model`] knows the pieces and what every button does to them, `skew-cut` does the cutting, `skew-play` the showing.
pub mod model;
#[cfg(windows)]
mod view;

#[cfg(windows)]
pub use view::run;
