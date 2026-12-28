//! Cuts and joins videos without encoding them again.
//!
//! A video file is a table of contents and a heap of packed pictures and sound. This crate reads the table
//! ([`Source::open`]), works out which packets a piece needs ([`Source::snap`]), and writes a new file with those very
//! packets and a table of its own ([`export`]). So nothing gets worse, and it is as fast as copying.
//!
//! The price: a piece can only begin at a picture that stands on its own, a *key picture*. The others only say what
//! changed since. Where that is not good enough, [`Source::exact`] has the few pictures up to the next key picture packed
//! anew, and only those. The files that are read are never written to, and a file that exists is never replaced.
mod avc;
mod exact;
mod mkv;
mod plan;
mod read;
mod write;

pub use exact::{Exact, Job, Recode};
pub use read::{Source, Track};
pub use write::{export, free_name, Report, Rest, Steps};

use std::fmt;
use std::sync::Arc;

/// From here to there in a source, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub from: f64,
    pub to: f64,
}
impl Piece {
    pub fn length(&self) -> f64 {
        (self.to - self.from).max(0.0)
    }
}

/// A piece on its way into a file, with new pictures at its ends if it has some.
#[derive(Clone, Debug)]
pub struct Cut {
    pub source: usize,
    pub piece: Piece,
    pub exact: Option<Arc<Exact>>,
}
impl From<(usize, Piece)> for Cut {
    fn from((source, piece): (usize, Piece)) -> Cut {
        Cut { source, piece, exact: None }
    }
}

/// Why something did not work.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// It cannot be opened or read: the words of the system.
    Read(String),
    /// Not a kind of file this crate knows.
    Unknown,
    /// It contradicts itself, or its end is missing.
    Broken,
    /// Bought or rented, and locked.
    Locked,
    /// A rare way to build such a file, which would come out wrong.
    Unusual,
    /// The files cannot be joined, because they were recorded differently.
    Different,
    /// The file is not the one that was opened any more.
    Changed,
    /// No piece, or nothing in it.
    Nothing,
    Full,
    Write(String),
    Stopped,
}
impl Fault {
    pub fn text(&self) -> &'static str {
        match self {
            Fault::Read(_) => "This file could not be read",
            Fault::Unknown => "Only MP4, MOV, MKV and WebM videos can be cut so far",
            Fault::Broken => "This video is damaged or not complete",
            Fault::Locked => "This video is copy-protected",
            Fault::Unusual => "This video is built in a way Skew cannot cut yet",
            Fault::Different => "These videos were recorded differently, so they cannot be joined. Save them as separate files.",
            Fault::Changed => "The video was changed by another program. Open it again.",
            Fault::Nothing => "There is nothing to save",
            Fault::Full => "The disk is full",
            Fault::Write(_) => "The new video could not be saved",
            Fault::Stopped => "Stopped",
        }
    }
    pub(crate) fn read(e: std::io::Error) -> Fault {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            Fault::Broken
        } else {
            Fault::Read(e.to_string())
        }
    }
    pub(crate) fn write(e: std::io::Error) -> Fault {
        if e.kind() == std::io::ErrorKind::StorageFull {
            Fault::Full
        } else {
            Fault::Write(e.to_string())
        }
    }
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Fault::Read(e) | Fault::Write(e) => write!(f, "{}: {e}", self.text()),
            _ => f.write_str(self.text()),
        }
    }
}
impl std::error::Error for Fault {}
