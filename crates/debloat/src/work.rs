//! Everything that asks something of Windows, and what can be asked of this part from outside.
use crate::model::{pack, unpack, Job, Package, Removed};
use skew_core::debloat::{self, State, TWEAKS};
use skew_core::i18n::tr;
use skew_core::removal::Remove;
use skew_platform::debloat::{account, announce, as_admin, Windows};
use skew_platform::{apps, util, wins};
use std::collections::HashMap;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

/// Apps that Skew has removed: the name of the package family, and what people call it.
const REMOVED: &str = r"Software\Skew\Removed";

fn mine() -> Option<Windows> {
    Windows::new(&account()?)
}
/// What cannot be read is not offered.
pub fn states() -> HashMap<&'static str, State> {
    let Some(r) = mine() else { return HashMap::new() };
    TWEAKS.iter().filter(|t| debloat::offered(&r, t)).filter_map(|t| Some((t.id, debloat::state(&r, t).ok()?))).collect()
}

/// Whether something is still the way Skew made it.
pub fn changed() -> bool {
    states().values().any(|s| s.ours.is_some())
}

/// `false`: something did not work. What came before it stays done; its earlier values are written down.
fn carry_out(r: &mut Windows, jobs: &[(&'static str, Job)], admin: bool) -> bool {
    let mut fine = true;
    for (id, j) in jobs {
        let Some(t) = debloat::find(id).filter(|t| t.hive.admin() == admin) else { continue };
        let done = match j {
            Job::On => debloat::offered(r, t) && debloat::apply(r, t, true, util::now()).is_ok(),
            Job::Off => debloat::offered(r, t) && debloat::apply(r, t, false, util::now()).is_ok(),
            Job::Undo => debloat::undo(r, t.hive, t.id).is_ok(),
        };
        fine &= done;
    }
    fine
}
/// Do the jobs, those for an administrator in a copy that Windows asks about. `true`: the answer was no.
pub fn work(owner: isize, jobs: &[(&'static str, Job)]) -> bool {
    let Some(me) = account() else { return false };
    if let Some(mut r) = Windows::new(&me) {
        carry_out(&mut r, jobs, false);
    }
    let rest: Vec<_> = jobs.iter().filter(|j| debloat::find(j.0).is_some_and(|t| t.hive.admin())).copied().collect();
    let declined = !rest.is_empty() && matches!(as_admin(owner, &format!("--debloat --admin {me} {}", pack(&rest))), Ok(None));
    announce();
    declined
}
/// Whether somebody has changed one of these since Skew did.
pub fn strayed(jobs: &[(&'static str, Job)], before: &HashMap<&'static str, State>) -> bool {
    jobs.iter().any(|(id, j)| *j == Job::Undo && before.get(id).is_some_and(|s| s.partly))
}

/// The apps that Skew offers to remove, of those that are here.
pub fn packages() -> Vec<Package> {
    let mut out: Vec<Package> = vec![];
    for a in apps::installed() {
        let Remove::Package(full) = a.remove else { continue };
        // Some packages have several entries in Start.
        if let Some(rarely) = debloat::app(&full).filter(|_| !out.iter().any(|p| p.full == full)) {
            out.push(Package { full, name: a.name, id: a.id, rarely });
        }
    }
    out
}
pub fn removed() -> Vec<Removed> {
    let here = packages();
    let mut v: Vec<Removed> = util::reg_values(HKEY_CURRENT_USER, REMOVED)
        .into_iter()
        // It may have been installed again.
        .filter(|f| !here.iter().any(|p| debloat::family(&p.full).as_ref() == Some(f)))
        .filter_map(|family| Some(Removed { name: util::reg_text(HKEY_CURRENT_USER, REMOVED, &family)?, family }))
        .collect();
    v.sort_by_key(|r| r.name.to_lowercase());
    v
}
/// Remove apps for this account. `true` when all of them are gone.
pub fn remove(list: &[(String, String)]) -> bool {
    let mut fine = true;
    for (full, name) in list {
        // Whoever asks: only what is on the list.
        let Some(family) = debloat::app(full).and(debloat::family(full)) else { continue };
        let ok = apps::uninstall(&Remove::Package(full.clone())) == Ok(true);
        if ok {
            let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVED, &family, name);
        }
        fine &= ok;
    }
    fine
}
pub fn get(family: &str) {
    util::open(&format!("ms-windows-store://pdp/?PFN={family}"));
}

/// One window is enough. Brings the one that is there to the front.
fn already_there() -> bool {
    unsafe {
        // Held until the process ends.
        let mine = CreateMutexW(None, false, w!("Local\\SkewDebloat"));
        if mine.is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let title = HSTRING::from(tr(crate::view::TITLE));
        let Ok(h) = FindWindowW(None, &title) else { return false };
        wins::activate(util::id(h));
        true
    }
}

/// Names of changes, `all`, or `suggested`.
fn chosen(s: &str, j: Job) -> Vec<(&'static str, Job)> {
    TWEAKS.iter().filter(|t| s == "all" || s == "suggested" && t.good || s.split(',').any(|x| x == t.id)).map(|t| (t.id, j)).collect()
}

/// `skew --debloat`, with the options after that.
/// `--apply` and `--undo` with names, `suggested` or `all` do without the window what it would do.
/// `--list file` writes every value that can be changed, for tests: they read it without our help.
/// `--packages file` writes the apps it would offer to remove. Removing needs the window, except in tests.
/// `--picture file.png [light] [language] [review|apps|undo]` draws the window with made-up contents.
/// `--admin account jobs` is how the window asks for the rights of an administrator.
pub fn run(args: &[String]) {
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let end = |fine: bool| std::process::exit(!fine as i32);
    match arg(0) {
        "--admin" => {
            let Some(mut r) = Windows::new(arg(1)) else { end(false) };
            end(carry_out(&mut r, &unpack(&args[2.min(args.len())..]), true));
        }
        w @ ("--apply" | "--undo") => {
            let j = if w == "--apply" { Job::On } else { Job::Undo };
            let here = states();
            let jobs: Vec<_> = chosen(arg(1), j).into_iter().filter(|j| here.contains_key(j.0)).collect();
            work(0, &jobs);
            let now = states();
            end(!jobs.is_empty() && jobs.iter().all(|(id, _)| now.get(id).is_some_and(|s| if j == Job::On { s.on } else { s.ours.is_none() })));
        }
        "--list" => {
            let Some(r) = mine() else { end(false) };
            let lines: String = TWEAKS
                .iter()
                .filter(|t| debloat::offered(&r, t))
                .flat_map(|t| t.values.iter().map(move |v| format!("{}\t{}\t{}\t{}\t{}\n", t.id, t.hive.short(), v.path, v.name, debloat::shown(&v.on.raw()))))
                .collect();
            end(std::fs::write(arg(1), lines).is_ok());
        }
        "--packages" => {
            // The window asks from threads that have COM already.
            util::hold_com();
            let lines: String = packages().iter().map(|p| format!("{}\t{}\t{}\n", p.full, p.name, p.rarely)).collect();
            end(std::fs::write(arg(1), lines).is_ok());
        }
        "--remove" if std::env::var_os("SKEW_TEST").is_some() => {
            util::hold_com();
            let list: Vec<_> = packages().into_iter().filter(|p| p.full == arg(1)).map(|p| (p.full, p.name)).collect();
            end(!list.is_empty() && remove(&list));
        }
        "--picture" => {
            if let Err(e) = crate::view::picture(&args[1..]) {
                eprintln!("{e}");
                end(false);
            }
        }
        o if !o.is_empty() => end(false),
        _ => {
            if already_there() {
                return;
            }
            if crate::view::show().is_err() {
                end(false);
            }
        }
    }
}
