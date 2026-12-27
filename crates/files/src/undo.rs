//! What can be taken back, and done again.
use crate::ops::{self, Disk, Done, Report, Watch};

/// What a step was, for its name in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Copy,
    Move,
    Delete,
    Rename,
    NewFolder,
}
#[derive(Clone, Debug)]
pub struct Step {
    pub what: What,
    done: Vec<Done>,
}

/// Older steps than these are forgotten.
const MOST: usize = 50;

#[derive(Default, Debug)]
pub struct History {
    back: Vec<Step>,
    again: Vec<Step>,
}
impl History {
    /// Something was done. Whatever could have been done again no longer fits.
    pub fn add(&mut self, what: What, r: &Report) {
        if r.done.is_empty() {
            return;
        }
        self.again.clear();
        self.back.push(Step { what, done: r.done.clone() });
        if self.back.len() > MOST {
            self.back.remove(0);
        }
    }
    pub fn next_undo(&self) -> Option<What> {
        self.back.last().map(|s| s.what)
    }
    pub fn next_redo(&self) -> Option<What> {
        self.again.last().map(|s| s.what)
    }
    /// The step to take back. It leaves the list, so it cannot run twice; `undone` says how it went.
    pub fn take_undo(&mut self) -> Option<Step> {
        self.back.pop()
    }
    pub fn take_redo(&mut self) -> Option<Step> {
        self.again.pop()
    }
    pub fn undone(&mut self, what: What, r: &Report) {
        if !r.done.is_empty() {
            self.again.push(Step { what, done: r.done.clone() });
        }
    }
    pub fn redone(&mut self, what: What, r: &Report) {
        if !r.done.is_empty() {
            self.back.push(Step { what, done: r.done.clone() });
        }
    }
}
impl Step {
    pub fn run(&self, d: &dyn Disk, watch: Watch) -> Report {
        ops::undo(d, &self.done, watch)
    }
}
