//! Turning off what is annoying in Windows, removing apps nobody asked for, and taking all of that back.
//!
//! What can be changed, and how it is undone, is in `skew_core::debloat`. The window never has the rights of an
//! administrator. What needs them is done by a second copy, which only knows the names of the changes on the list.
pub mod model;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod work;

#[cfg(windows)]
pub use work::{changed, run};
