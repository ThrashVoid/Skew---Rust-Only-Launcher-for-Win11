//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bubble;
pub mod calc;
pub mod clutter;
pub mod codes;
pub mod config;
pub mod date;
pub mod debloat;
pub mod desktop;
pub mod edit;
pub mod feeds;
pub mod i18n;
pub mod ics;
pub mod kinds;
pub mod laptop;
pub mod layout;
pub mod looks;
pub mod lyrics;
pub mod market;
pub mod media;
pub mod mono;
pub mod procs;
pub mod profile;
pub mod quickadd;
pub mod quotes;
pub mod release;
pub mod removal;
pub mod search;
pub mod seats;
pub mod shortcut;
pub mod stash;
pub mod store;
pub mod swipes;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod zones;

pub use skew_shapes::{color, design, geom, lens, pixel, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Skew";
/// Who makes Skew.
pub const MAKER: &str = "ThrashVoid";
