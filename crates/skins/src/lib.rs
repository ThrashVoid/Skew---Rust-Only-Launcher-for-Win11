//! Desktop skins as people write them for Rainmeter: what is in the files, what the variables and formulas in them
//! come to, and where everything lies. Written from the public documentation at docs.rainmeter.net; none of its code
//! was used, whose licence does not go with ours.
//!
//! Nothing in here touches Windows. Whoever shows a skin says what a file holds, how wide a text is and what is measured.
pub mod ini;
pub mod live;
pub mod math;
pub mod pack;
pub mod run;
pub mod scene;
pub mod shape;
pub mod skin;
pub mod time;
pub mod vars;

pub use ini::{Ini, Section};
pub use live::Host;
pub use run::{Press, Running, Wish};
pub use skin::Skin;
