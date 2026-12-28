//! The store: fetching an installer, making sure that it is the one that was checked, and starting it. What is offered and
//! what fits is decided in `core/market.rs`. Nothing here runs unless the store is open or something is being fetched.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::state::*;
use crate::views::topic;
use skew_core::edit::TextBox;
use skew_core::i18n::tr;
use skew_core::market::{self, App as Offer, Group, Pin, Pins, Status};
use skew_platform::trust::{self, Signature};
use skew_platform::util::{data_dir, thread, Sum};
use skew_platform::{apps, web};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How far one of them is.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Fetching(f32),
    Checking,
    /// Its own installer has the word now.
    Installing,
    Failed(String),
}
pub enum News {
    Pins(Option<Pins>),
    Installed(Vec<(String, String)>),
    Step(&'static str, Step),
    /// The installer has ended; whether it has installed anything shows in the list of Windows.
    Ended(&'static str, Vec<(String, String)>),
}

#[derive(Default)]
pub struct Market {
    pub pins: Pins,
    installed: Vec<(String, String)>,
    /// What follows from these two. The store asks for it with every repaint.
    status: BTreeMap<&'static str, Status>,
    pub group: Option<Group>,
    /// The one that is looked at more closely.
    pub open: Option<&'static str>,
    /// Which of its screenshots is shown, counted from 1.
    pub shot: usize,
    /// Whether that one takes all the room.
    pub big: bool,
    pub steps: BTreeMap<&'static str, Step>,
    asked: Option<Instant>,
}
impl Market {
    pub fn status(&self, a: &Offer) -> Status {
        self.status.get(a.id.as_str()).cloned().unwrap_or(Status::Missing)
    }
    fn compare(&mut self) {
        self.status = market::statuses(&self.pins, &self.installed);
    }
    pub fn shown(&self, st: &State) -> Vec<&'static Offer> {
        market::find(st.draft(Field::Market), self.group)
    }
    fn busy(&self) -> bool {
        self.steps.values().any(|s| !matches!(s, Step::Failed(_)))
    }
    /// The pins this program came with, read when they are needed for the first time.
    pub fn ready(&mut self) {
        if self.pins.made == 0 {
            self.pins = Pins::own(market::apps());
            self.compare();
        }
    }
    /// For pictures of the interface.
    pub fn pretend(&mut self, busy: bool) {
        self.ready();
        self.installed = vec![("Zed".into(), "9999".into()), ("Alacritty".into(), "0.1".into())];
        self.compare();
        if busy {
            self.steps = BTreeMap::from([("vectorcraft", Step::Fetching(0.46)), ("filmcraft", Step::Installing), ("effectcraft", Step::Failed(tr("What arrived is not what was published").into()))]);
        }
    }
}

fn folder() -> PathBuf {
    data_dir().join("market")
}

/// What Windows lists as installed.
pub fn installed(link: &Link) {
    let link = link.clone();
    thread("store", move || link.send(Msg::Market(News::Installed(apps::versions()))));
}
fn newer(link: &Link) {
    let link = link.clone();
    thread("store list", move || {
        let pins = web::get(market::NEWER).ok().and_then(|t| Pins::read(&t, market::apps()));
        link.send(Msg::Market(News::Pins(pins)));
    });
}

fn fetch(link: &Link, a: &'static Offer, pin: Pin) {
    let link = link.clone();
    thread("store", move || {
        let tell = |s: Step| link.send(Msg::Market(News::Step(&a.id, s)));
        // A folder of its own, so that nothing else can lie next to an installer and be loaded by it.
        let dir = folder().join(&a.id);
        let done = bring(&dir, &pin, &tell).and_then(|file| {
            tell(Step::Installing);
            // Windows lets one installer work at a time and turns away the second.
            static ONE: Mutex<()> = Mutex::new(());
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            trust::install(&file).map_err(|e| e.message())
        });
        let _ = std::fs::remove_dir_all(&dir);
        match done {
            Ok(_) => link.send(Msg::Market(News::Ended(&a.id, apps::versions()))),
            Err(e) => tell(Step::Failed(e)),
        }
    });
}

/// Fetch the file of a pin. What comes back is that very file, and nobody on this computer objects to it.
fn bring(dir: &Path, pin: &Pin, tell: &dyn Fn(Step)) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // It gets a name that can be started only when it has turned out to be right.
    let part = dir.join("part");
    let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut sum = Sum::new().map_err(|e| e.message())?;
    let (mut size, mut told) = (0u64, 0u64);
    let mut trouble = None;
    web::stream(&pin.url, |b| {
        size += b.len() as u64;
        sum.add(b)?;
        if let Err(e) = f.write_all(b) {
            trouble = Some(e.to_string());
            return Ok(false);
        }
        let p = size * 100 / pin.size.max(1);
        if p > told {
            told = p;
            tell(Step::Fetching((p as f32 / 100.0).min(1.0)));
        }
        Ok(size <= pin.size)
    })
    .map_err(|e| e.message())?;
    if let Some(e) = trouble {
        return Err(e);
    }
    tell(Step::Checking);
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    if size != pin.size || sum.end().map_err(|e| e.message())? != pin.sum {
        return Err(tr("This is not the file that was checked, so it was deleted").into());
    }
    let file = dir.join(pin.file());
    std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
    trust::came_from(&file, &pin.url).map_err(|_| tr("The virus scanner of this computer stopped it").to_string())?;
    // The sum says it is the same file. This says whether its maker is still trusted: certificates get stolen and taken back.
    match trust::signature(&file) {
        Signature::None if pin.signer.is_empty() => Ok(file),
        Signature::Good(who) if who == pin.signer => Ok(file),
        _ => Err(tr("Windows does not trust its signature any more").into()),
    }
}

impl App {
    pub fn open_market(&mut self) {
        let m = &mut self.st.market;
        m.ready();
        if !m.busy() {
            if m.asked.is_none() {
                // Left behind if Skew ended while an installer was open.
                let _ = std::fs::remove_dir_all(folder());
            }
            m.steps.clear();
        }
        let ask = m.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(3600));
        installed(&self.link);
        if ask {
            // Not while the panel comes up: the first request makes Windows load a lot, and everybody else waits.
            self.later(Tick::Newer, 400);
        }
        self.st.drafts.insert(Field::Market, TextBox::default());
        self.set_field(self.st.market.open.is_none().then_some(Field::Market));
        self.dirty |= topic::MARKET;
    }
    /// Ask which versions there are, if somebody still looks at the store.
    pub fn ask_newer(&mut self) {
        if self.panel() == Some(&What::Market) {
            self.st.market.asked = Some(Instant::now());
            newer(&self.link);
        }
    }
    pub fn shelf(&mut self, g: Option<Group>) {
        self.st.market.group = g;
        self.dirty |= topic::MARKET;
    }
    pub fn look_closer(&mut self, a: Option<&'static str>) {
        let m = &mut self.st.market;
        (m.open, m.shot, m.big) = (a, 1, false);
        self.drop_shots();
        if self.panel() != Some(&What::Market) {
            // From the results in Start.
            return self.open(What::Market, None, None);
        }
        self.set_field(a.is_none().then_some(Field::Market));
        self.dirty |= topic::MARKET;
    }
    /// A screenshot takes some megabytes, an icon next to nothing.
    pub fn drop_shots(&mut self) {
        self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(crate::icons::STORE).is_none_or(|k| !k.contains('-')));
    }
    pub fn shot(&mut self, n: usize, big: bool) {
        (self.st.market.shot, self.st.market.big) = (n, big);
        self.dirty |= topic::MARKET;
    }
    pub fn get(&mut self, id: &'static str) {
        let m = &mut self.st.market;
        let Some((a, pin)) = market::apps().iter().find(|a| a.id == id).zip(m.pins.apps.get(id).cloned()) else { return };
        if matches!(m.steps.get(id), None | Some(Step::Failed(_))) {
            m.steps.insert(id, Step::Fetching(0.0));
            fetch(&self.link, a, pin);
            self.dirty |= topic::MARKET;
        }
    }
    pub fn market_news(&mut self, n: News) {
        self.dirty |= topic::MARKET;
        let m = &mut self.st.market;
        let name = |id: &str| market::apps().iter().find(|a| a.id == id).map_or("", |a| a.name.as_str());
        match n {
            News::Pins(p) => {
                if p.is_none() {
                    m.asked = None;
                }
                m.pins = std::mem::take(&mut m.pins).or(p);
                m.compare();
            }
            News::Installed(v) => {
                m.installed = v;
                m.compare();
            }
            News::Step(id, s) => {
                let failed = if let Step::Failed(e) = &s { Some(e.clone()) } else { None };
                m.steps.insert(id, s);
                if let Some(e) = failed.filter(|_| self.panel() != Some(&What::Market)) {
                    self.say(&format!("{}: {}", tr("That did not work"), name(id)), &e);
                }
            }
            News::Ended(id, v) => {
                m.steps.remove(id);
                m.installed = v;
                m.compare();
                // Somebody who closed the installer needs no message about it.
                if market::apps().iter().any(|a| a.id == id && m.status(a) == Status::Installed) {
                    self.say(&tr("{} is installed").replace("{}", name(id)), tr("You find it in Start"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real download from GitHub, of a few kilobytes, once with the right sum and once with a wrong one.
    #[test]
    #[ignore = "needs the network"]
    fn only_the_file_that_was_checked() {
        let dir = std::env::temp_dir().join(format!("skew-market-{}", std::process::id()));
        let url = "https://github.com/wezterm/wezterm/releases/download/20240203-110809-5046fc22/WezTerm-20240203-110809-5046fc22-setup.exe.sha256";
        let b = web::fetch(url, 1000, |_| {}).unwrap();
        let mut pin = Pin { url: url.into(), size: b.len() as u64, sum: skew_platform::util::sha256(&b), ..Default::default() };
        let file = bring(&dir, &pin, &|_| {}).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b);
        pin.sum = "0".repeat(64);
        assert!(bring(&dir, &pin, &|_| {}).is_err());
        assert!(!file.exists());
        pin = Pin { sum: skew_platform::util::sha256(&b), size: 5, ..pin };
        assert!(bring(&dir, &pin, &|_| {}).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
