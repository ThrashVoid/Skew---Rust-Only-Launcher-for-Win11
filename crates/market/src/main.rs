//! Makes `pins.json`: looks for the newest release of every app of the store, fetches its installer and checks it in every way there is.
//! It is meant for throwaway computers in the cloud. Skew itself never runs any of this.
//!
//! ```
//! skew-market pin <part>/<of> <out.json>    check a share of the apps
//! skew-market join <out.json> <in.json>…    put the shares together
//! skew-market try <part>/<of> <pins.json>   install a share of them, and see whether Skew would recognise them
//! ```
use skew_core::market::{self, App, Pin, Pins};
use skew_platform::trust::{self, Signature};
use skew_platform::util::{now, sha256};
use skew_platform::{apps, web};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Res<T> = Result<T, String>;

fn main() -> ExitCode {
    skew_core::i18n::set_language("en");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(|a| a.as_str()).collect();
    let done = match args[..] {
        ["pin", part, out] => share(part).and_then(|s| pin_all(s, out)),
        ["join", out, ref parts @ ..] if !parts.is_empty() => join(out, parts),
        ["try", part, pins] => share(part).and_then(|s| try_all(s, pins)),
        _ => Err("skew-market pin 1/6 out.json | join out.json part.json… | try 1/6 pins.json".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            println!("::error::{e}");
            ExitCode::FAILURE
        }
    }
}

/// `2/6`: every sixth app, beginning with the second.
fn share(part: &str) -> Res<Vec<&'static App>> {
    let n = part.split_once('/').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
    let (a, b) = n.filter(|(a, b)| (1..=*b).contains(a)).ok_or("which part?")?;
    Ok(market::apps().iter().skip(a - 1).step_by(b).collect())
}
fn out(c: &mut Command) -> Res<(bool, String)> {
    let o = c.output().map_err(|e| format!("{c:?}: {e}"))?;
    Ok((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)))
}
/// GitHub's own tool, which signs in with what the job has.
fn gh(path: &str) -> Res<String> {
    match out(Command::new("gh").args(["api", path]))? {
        (true, t) => Ok(t),
        (false, t) => Err(format!("{path}: {t}")),
    }
}

fn pin_all(share: Vec<&'static App>, to: &str) -> Res<()> {
    let scanner = Scanner::new()?;
    let mut pins = Pins { made: now(), ..Default::default() };
    for a in share {
        println!("::group::{}", a.name);
        // One that fails is left out, and so not offered, until somebody has looked into it.
        match pin(a, &scanner) {
            Ok(p) => {
                println!("{p:#?}\n::endgroup::");
                println!("ok    {} {} · {}", a.name, p.version, if p.signer.is_empty() { "not signed" } else { &p.signer });
                pins.apps.insert(a.id.clone(), p);
            }
            Err(e) => println!("::endgroup::\n::warning::{} is left out: {e}", a.name),
        }
    }
    save(to, &pins)
}
fn save(to: &str, pins: &Pins) -> Res<()> {
    let text = serde_json::to_string_pretty(pins).map_err(|e| e.to_string())? + "\n";
    std::fs::write(to, text).map_err(|e| format!("{to}: {e}"))
}

fn pin(a: &App, scanner: &Scanner) -> Res<Pin> {
    let about: serde_json::Value = serde_json::from_str(&gh(&format!("repos/{}", a.repo))?).map_err(|e| e.to_string())?;
    // A repository that has moved to another owner is a reason to look, not to follow.
    if about["full_name"].as_str() != Some(&a.repo) {
        return Err(format!("the repository is now {}", about["full_name"]));
    }
    if about["archived"].as_bool() != Some(false) {
        return Err("the project has ended".into());
    }
    let licence = about["license"]["spdx_id"].as_str().unwrap_or("NOASSERTION");
    if licence != "NOASSERTION" && licence != a.licence {
        return Err(format!("the licence is now {licence}"));
    }
    let mut releases = vec![];
    // Some publish a preview every day, so the last finished one can be far down.
    for page in 1..=3 {
        let v: Vec<serde_json::Value> = serde_json::from_str(&gh(&format!("repos/{}/releases?per_page=60&page={page}", a.repo))?).map_err(|e| e.to_string())?;
        let last = v.len() < 60;
        releases.extend(v);
        if last {
            break;
        }
    }
    let found = market::pick(&serde_json::Value::from(releases).to_string(), a, now()).ok_or("no release that could be offered")?;
    let mut p = found.pin;
    p.stars = about["stargazers_count"].as_u64().unwrap_or(0);

    let b = web::fetch(&p.url, market::LARGEST as usize, |_| {}).map_err(|e| e.message())?;
    if b.len() as u64 != p.size || sha256(&b) != p.sum {
        return Err("the file is not the one GitHub describes".into());
    }
    let file = std::env::temp_dir().join(p.file());
    std::fs::write(&file, b).map_err(|e| e.to_string())?;
    p.signer = match trust::signature(&file) {
        Signature::None => String::new(),
        Signature::Good(who) => who,
        Signature::Bad(e) => return Err(format!("the signature does not hold: {e}")),
    };
    scanner.look(&file)?;
    p.scanned = true;
    p.built = Command::new("gh").args(["attestation", "verify"]).arg(&file).args(["--repo", &a.repo]).output().is_ok_and(|o| o.status.success());
    p.winget = !a.winget.is_empty() && winget(a, &p);
    let _ = std::fs::remove_file(&file);
    Ok(p)
}

/// Whether the list of winget, which Microsoft looks after, has a file with the same sum for this version.
fn winget(a: &App, p: &Pin) -> bool {
    let first = a.winget[..1].to_lowercase();
    let path = format!("repos/microsoft/winget-pkgs/contents/manifests/{first}/{}/{}/{}.installer.yaml", a.winget.replace('.', "/"), p.version, a.winget);
    match out(Command::new("gh").args(["api", "-H", "Accept: application/vnd.github.raw", &path])) {
        Ok((true, t)) => t.to_lowercase().contains(&p.sum),
        _ => false,
    }
}

/// Microsoft Defender, by hand.
struct Scanner(PathBuf);
impl Scanner {
    fn new() -> Res<Scanner> {
        let s = Scanner(PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe"));
        let (_, t) = out(Command::new(&s.0).arg("-SignatureUpdate"))?;
        println!("{}", t.trim());
        // A scanner that is switched off finds nothing either. This text does no harm, and every scanner knows it for that purpose.
        let test = std::env::temp_dir().join("scanner-test.txt");
        std::fs::write(&test, [r"X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR-STANDARD-", "ANTIVIRUS-TEST-FILE!$H+H*"].concat()).map_err(|e| e.to_string())?;
        let found = s.look(&test);
        let _ = std::fs::remove_file(&test);
        match found {
            Err(_) => Ok(s),
            Ok(()) => Err("Microsoft Defender does not work here".into()),
        }
    }
    fn look(&self, file: &Path) -> Res<()> {
        let (ok, t) = out(Command::new(&self.0).args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"]).arg(file))?;
        println!("{}", t.trim());
        if ok {
            Ok(())
        } else {
            Err(format!("Microsoft Defender: {}", t.trim()))
        }
    }
}

fn read(path: &str) -> Res<Pins> {
    let t = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Pins::read(&t, market::apps()).ok_or(format!("{path} cannot be read"))
}
fn join(to: &str, parts: &[&str]) -> Res<()> {
    let mut all = Pins::default();
    for p in parts {
        let p = read(p)?;
        all.made = all.made.max(p.made);
        all.apps.extend(p.apps);
    }
    for a in market::apps() {
        match all.apps.get(&a.id) {
            Some(p) => println!("{:<13} {:<14} {:>4} MB  {:<30} winget {:<5} built {:<5} {} stars", a.name, p.version, p.size >> 20, p.signer, p.winget, p.built, p.stars),
            None => println!("{:<13} left out", a.name),
        }
    }
    save(to, &all)
}

/// Install without questions, and see what Windows lists afterwards.
fn try_all(share: Vec<&'static App>, pins: &str) -> Res<()> {
    let pins = read(pins)?;
    let mut wrong = vec![];
    for a in share {
        let Some(p) = pins.apps.get(&a.id) else { continue };
        let before = apps::versions();
        let file = std::env::temp_dir().join(p.file());
        let b = web::fetch(&p.url, market::LARGEST as usize, |_| {}).map_err(|e| e.message())?;
        if sha256(&b) != p.sum {
            return Err(format!("{}: another file", a.name));
        }
        std::fs::write(&file, b).map_err(|e| e.to_string())?;
        let mut c = if p.file().ends_with(".msi") {
            let mut c = Command::new("msiexec.exe");
            c.arg("/i").arg(&file).args(["/qn", "/norestart"]);
            c
        } else {
            let mut c = Command::new(&file);
            c.args(a.quiet.split_whitespace());
            c
        };
        let code = c.status().map_err(|e| format!("{}: {e}", a.name))?.code();
        let after = apps::versions();
        let new: Vec<_> = after.iter().filter(|e| !before.contains(e)).collect();
        let status = market::status(a, Some(p), &after);
        println!("{:<13} {:<14} ended with {code:?}, {status:?}, listed as {new:?}", a.name, p.version);
        if status != market::Status::Installed {
            wrong.push(a.name.as_str());
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(format!("not recognised once installed: {}", wrong.join(", ")))
    }
}
