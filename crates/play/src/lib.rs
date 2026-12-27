//! Videos on screen, for every part of Skew that shows them.
//!
//! [`Player`] plays a file with its sound. Windows unpacks the pictures on the graphics card and hands them straight to the
//! compositor, so none of them passes through the program. [`pictures`] takes single small ones out, for a strip or a list.
//! There is no format in here: what plays is what Windows can play.
#![cfg(windows)]
mod player;
mod still;

pub use player::{News, Player};
pub use still::pictures;
