//! Pictures of files. They are asked for while a row is drawn, and arrive a moment later from a thread.
use crate::list::Entry;
use skew_compose::Bitmap;
use skew_platform::image::Pixels;
use skew_platform::{apps, disk};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a file with such an ending looks like is inside of it.
const OWN: [&str; 8] = ["exe", "lnk", "ico", "msi", "url", "cur", "scr", "appref-ms"];
const SEEN: [&str; 22] = ["png", "jpg", "jpeg", "jfif", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "svg", "mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "pdf", "psd", "raw"];
/// Previews are the only thing here that takes much room, so there are never more of them than this.
const MOST: usize = 300;

pub struct Got {
    pub key: String,
    pub picture: Option<Pixels>,
    /// What Windows calls files of this kind, when the picture is for all of them.
    pub kind: Option<String>,
}
struct Want {
    key: String,
    path: String,
    turn: u64,
}

#[derive(Default)]
pub struct Icons {
    have: HashMap<String, Option<Rc<Bitmap>>>,
    kinds: HashMap<String, String>,
    asked: RefCell<HashSet<String>>,
    to: Option<Sender<Want>>,
    turn: Arc<AtomicU64>,
}

/// Which picture stands for a file.
fn key(e: &Entry, path: &Path, big: bool) -> String {
    let end = e.ending();
    // A preview would download what is only in the cloud.
    if big && !e.cloud && SEEN.contains(&end.as_str()) {
        format!("preview:{}:{}", e.modified, path.display())
    } else if OWN.contains(&end.as_str()) && !e.cloud {
        format!("own:{}", path.display())
    } else {
        format!("kind:{end}")
    }
}

impl Icons {
    /// `send` gets what has arrived, several at a time, and says whether anybody still listens.
    pub fn start(&mut self, send: impl Fn(Vec<Got>) -> bool + Send + 'static) {
        let (to, from) = channel::<Want>();
        self.to = Some(to);
        let turn = self.turn.clone();
        disk::shell_thread("icons", move || {
            let (mut wants, mut got, mut since) = (vec![], vec![], Instant::now());
            loop {
                if wants.is_empty() {
                    if !got.is_empty() && !send(std::mem::take(&mut got)) {
                        return;
                    }
                    let Ok(w) = from.recv() else { return };
                    since = Instant::now();
                    wants.push(w);
                }
                wants.extend(from.try_iter());
                // The last ones asked for are the ones in sight.
                let Some(w) = wants.pop() else { continue };
                if w.turn != turn.load(Relaxed) && !w.key.starts_with("kind:") {
                    continue;
                }
                let picture = if w.key.starts_with("preview:") { apps::preview(&w.path, 192) } else { apps::icon(&w.path, 64) };
                let kind = w.key.strip_prefix("kind:").map(|end| disk::kind_name(&format!("x.{end}"), false));
                got.push(Got { key: w.key, picture, kind });
                if since.elapsed() > Duration::from_millis(60) {
                    since = Instant::now();
                    if !send(std::mem::take(&mut got)) {
                        return;
                    }
                }
            }
        });
    }
    /// Another folder: what is still on its way is no longer wanted.
    pub fn turn(&mut self) {
        self.turn.fetch_add(1, Relaxed);
        self.asked.borrow_mut().retain(|k| self.have.contains_key(k) || k.starts_with("kind:"));
        if self.have.len() > MOST {
            self.have.retain(|k, _| k.starts_with("kind:"));
            self.asked.borrow_mut().retain(|k| k.starts_with("kind:"));
        }
    }
    pub fn take(&mut self, l: Vec<Got>) {
        for g in l {
            if let Some(k) = g.kind {
                self.kinds.insert(g.key.clone(), k);
            }
            self.have.insert(g.key, g.picture.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
        }
        if self.have.len() > MOST * 2 {
            // Rows in sight ask again when they are drawn.
            self.have.retain(|k, _| k.starts_with("kind:"));
            self.asked.borrow_mut().retain(|k| k.starts_with("kind:"));
        }
    }
    pub fn get(&self, e: &Entry, path: &Path, big: bool) -> Option<Rc<Bitmap>> {
        let k = key(e, path, big);
        if let Some(b) = self.have.get(&k) {
            return b.clone();
        }
        self.ask(k, path);
        // Until the preview is there, the icon of its kind does.
        if big {
            return self.have.get(&key(e, path, false)).cloned().flatten();
        }
        None
    }
    fn ask(&self, key: String, path: &Path) {
        if let Some(to) = &self.to {
            if self.asked.borrow_mut().insert(key.clone()) {
                let _ = to.send(Want { key, path: path.to_string_lossy().into_owned(), turn: self.turn.load(Relaxed) });
            }
        }
    }
    pub fn kind(&self, e: &Entry, path: &Path) -> String {
        let end = e.ending();
        let k = format!("kind:{end}");
        self.kinds.get(&k).cloned().unwrap_or_else(|| {
            self.ask(k, path);
            end.to_uppercase()
        })
    }
}
