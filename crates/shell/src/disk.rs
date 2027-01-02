//! Writing what has changed. A disk can take half a second to say that a file is safe, so the interface only
//! says what the files are to hold, and one thread writes them, in the order in which they came.
use crate::app::Unsaved;
use skew_core::color::Color;
use skew_core::store::write_atomic;
use skew_platform::util::thread;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

enum Job {
    /// The files, and what they are should it not work.
    Write(Vec<(PathBuf, String)>, Unsaved),
    /// The colour taken from the wallpaper.
    Accent(PathBuf, String),
    /// Everything before this is done.
    Done(Sender<()>),
}

pub struct Disk(Sender<Job>);
impl Disk {
    /// `failed` hears what could not be written.
    pub fn new(failed: impl Fn(Unsaved) + Send + 'static) -> Disk {
        let (tx, rx) = channel();
        thread("disk", move || {
            for job in rx {
                match job {
                    Job::Write(files, what) => {
                        // Try each, also after one did not work.
                        let bad = files.iter().filter(|(path, text)| write_atomic(path, text.as_bytes()).is_err()).count();
                        if bad > 0 {
                            failed(what);
                        }
                    }
                    // The windows look only when it is another one, and find it written.
                    Job::Accent(path, hex) => {
                        if std::fs::read_to_string(&path).is_ok_and(|old| old == hex) {
                            continue;
                        }
                        if write_atomic(&path, hex.as_bytes()).is_ok() {
                            skew_platform::wallpaper::tell_look();
                        }
                    }
                    Job::Done(tell) => {
                        let _ = tell.send(());
                    }
                }
            }
        });
        Disk(tx)
    }
    pub fn write(&self, files: Vec<(PathBuf, String)>, what: Unsaved) {
        let _ = self.0.send(Job::Write(files, what));
    }
    /// Every window of Skew takes this one, and is told when it has changed.
    pub fn accent(&self, path: PathBuf, c: Color) {
        let _ = self.0.send(Job::Accent(path, c.hex()));
    }
    /// Wait until everything is written, before the program or the computer goes. A disk that never answers
    /// must not keep it forever.
    pub fn finish(&self) {
        let (tx, rx) = channel();
        if self.0.send(Job::Done(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(10));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_last_word_is_what_stays() {
        let dir = std::env::temp_dir().join(format!("skew-disk-{}", std::process::id()));
        let path = dir.join("a.json");
        let d = Disk::new(|_| panic!("it can be written"));
        for i in 0..20 {
            d.write(vec![(path.clone(), i.to_string())], Unsaved::default());
        }
        d.finish();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "19");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn what_cannot_be_written_is_not_forgotten() {
        let file = std::env::temp_dir().join(format!("skew-disk-file-{}", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let (tx, rx) = channel();
        let d = Disk::new(move |u: Unsaved| tx.send(u).unwrap());
        // A file is where the folder would have to be.
        d.write(vec![(file.join("a.json"), "1".into())], Unsaved { todos: true, ..Default::default() });
        let u = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(u.todos && !u.config);
        let _ = std::fs::remove_file(file);
    }
}
