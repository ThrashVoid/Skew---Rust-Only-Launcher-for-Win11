//! What Skew can change about Windows itself, and how every one of these changes is taken back.
//!
//! The order is always the same: what is there now is written down and flushed to the disk, and only then something is
//! changed. The program may die on any line, and the computer may lose power: what was written down is enough to go back.
//! It lies in the registry beside the values it is about, not in the settings of Skew, so it outlives those.
use serde::{Deserialize, Serialize};
use std::fmt::Debug;

/// Whose settings these are, and with them who may change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hive {
    /// The person's own: `HKEY_CURRENT_USER`.
    User,
    /// The person's own policies, which only an administrator can write. Paths are the same as for `User`.
    Policy,
    /// The whole computer: `HKEY_LOCAL_MACHINE`.
    Machine,
}
impl Hive {
    pub const ALL: [Hive; 3] = [Hive::User, Hive::Policy, Hive::Machine];
    pub fn admin(self) -> bool {
        self != Hive::User
    }
    pub fn short(self) -> &'static str {
        if self == Hive::Machine {
            "HKLM"
        } else {
            "HKCU"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Ads,
    Privacy,
    Ai,
    Background,
    Explorer,
    Input,
}
impl Group {
    pub const ALL: [Group; 6] = [Group::Ads, Group::Privacy, Group::Ai, Group::Background, Group::Explorer, Group::Input];
    pub fn name(self) -> &'static str {
        match self {
            Group::Ads => "Ads and suggestions",
            Group::Privacy => "Privacy",
            Group::Ai => "AI features",
            Group::Background => "Running in the background",
            Group::Explorer => "Files and taskbar",
            Group::Input => "Mouse and keyboard",
        }
    }
}

/// When a change can be noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Now,
    /// After signing out and in again.
    SignIn,
    Restart,
}

/// What a value should be. `Gone`: there should be none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Num(u32),
    Text(&'static str),
    Gone,
}
use Want::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub path: &'static str,
    /// Empty for the default value of the key.
    pub name: &'static str,
    pub on: Want,
    /// What a fresh Windows has. Only used to turn off what somebody other than Skew has turned on.
    pub usual: Want,
}
const fn v(path: &'static str, name: &'static str, on: Want, usual: Want) -> Value {
    Value { path, name, on, usual }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tweak {
    /// Never change or reuse one: it is the name under which the earlier values are kept.
    pub id: &'static str,
    pub group: Group,
    pub hive: Hive,
    pub when: When,
    /// Part of the suggestion: nobody is likely to miss anything.
    pub good: bool,
    pub name: &'static str,
    /// What it does.
    pub what: &'static str,
    /// What will be missed, or what else to know.
    pub but: &'static str,
    /// Something is lost that undoing does not bring back. `but` says what.
    pub loses: bool,
    /// Only offered where this key exists.
    pub needs: &'static str,
    pub values: &'static [Value],
}

const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const EDGE: &str = r"SOFTWARE\Policies\Microsoft\Edge";
const PAINT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint";
const AI: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI";
const INK: &str = r"Software\Microsoft\InputPersonalization";
const MOUSE: &str = r"Control Panel\Mouse";

const BASE: Tweak = Tweak { id: "", group: Group::Ads, hive: Hive::User, when: When::Now, good: false, name: "", what: "", but: "", loses: false, needs: "", values: &[] };

/// The list. Which values do what was learned from Win11Debloat (MIT, © Raphire) and the documentation of Microsoft.
///
/// What will never be in it: Windows Update, Defender, SmartScreen, the firewall, User Account Control, and everything else
/// that keeps a computer safe. A test looks for those.
///
/// Missing on purpose: the widgets of Windows. Windows 11 guards their setting against every program but its own, also
/// against administrators, and getting around a guard is not what Skew is for.
pub const TWEAKS: &[Tweak] = &[
    Tweak {
        id: "start-ads",
        when: When::SignIn,
        good: true,
        name: "No suggestions in Start",
        what: "The Start menu of Windows no longer recommends apps, tips and websites.",
        values: &[v(ADVANCED, "Start_IrisRecommendations", Num(0), Num(1)), v(CDM, "SubscribedContent-338388Enabled", Num(0), Num(1)), v(CDM, "SystemPaneSuggestionsEnabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "app-installs",
        good: true,
        name: "No apps you did not ask for",
        what: "Windows no longer installs suggested apps by itself.",
        values: &[v(CDM, "SilentInstalledAppsEnabled", Num(0), Num(1)), v(CDM, "PreInstalledAppsEnabled", Num(0), Num(1)), v(CDM, "OemPreInstalledAppsEnabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "tips",
        good: true,
        name: "No tips and welcome pages",
        what: "No tips while you work, no page about what is new after an update, no reminder to finish setting up.",
        values: &[
            v(CDM, "SubscribedContent-338389Enabled", Num(0), Num(1)),
            v(CDM, "SoftLandingEnabled", Num(0), Num(1)),
            v(CDM, "SubscribedContent-310093Enabled", Num(0), Num(1)),
            v(r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", Num(0), Num(1)),
        ],
        ..BASE
    },
    Tweak {
        id: "settings-ads",
        good: true,
        name: "No suggestions in Settings",
        what: "The Settings app of Windows no longer shows suggested content.",
        values: &[v(CDM, "SubscribedContent-338393Enabled", Num(0), Num(1)), v(CDM, "SubscribedContent-353694Enabled", Num(0), Num(1)), v(CDM, "SubscribedContent-353696Enabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "lock-ads",
        good: true,
        name: "No facts and tips on the lock screen",
        what: "The lock screen shows its picture without texts and links on it.",
        values: &[v(CDM, "SubscribedContent-338387Enabled", Num(0), Num(1)), v(CDM, "RotatingLockScreenOverlayEnabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "folder-ads",
        good: true,
        name: "No ads in folders",
        what: "File Explorer no longer shows offers for OneDrive and Microsoft 365.",
        but: "Other programs that keep files in the cloud cannot show messages there either.",
        values: &[v(ADVANCED, "ShowSyncProviderNotifications", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "web-search",
        hive: Hive::Policy,
        when: When::SignIn,
        good: true,
        name: "No web results in the search of Windows",
        what: "The search of Windows finds your apps, files and settings, and no longer sends what you type to Bing.",
        values: &[v(r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "edge-ads",
        hive: Hive::Machine,
        name: "Less advertising in Edge",
        what: "Edge no longer shows news on a new tab, shopping offers, rewards and recommendations.",
        but: "Edge will say that it is managed by an organization. That is how it calls such settings.",
        values: &[
            v(EDGE, "NewTabPageContentEnabled", Num(0), Gone),
            v(EDGE, "EdgeShoppingAssistantEnabled", Num(0), Gone),
            v(EDGE, "ShowRecommendationsEnabled", Num(0), Gone),
            v(EDGE, "ShowMicrosoftRewards", Num(0), Gone),
            v(EDGE, "SpotlightExperiencesAndRecommendationsEnabled", Num(0), Gone),
        ],
        ..BASE
    },
    Tweak {
        id: "ad-id",
        group: Group::Privacy,
        good: true,
        name: "No advertising ID",
        what: "Apps no longer get a number that recognizes you for advertising.",
        values: &[v(r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "tailored",
        group: Group::Privacy,
        good: true,
        name: "No offers made from your usage data",
        what: "Microsoft no longer uses the diagnostic data of this computer for tips, ads and recommendations.",
        values: &[v(r"Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "diagnostics",
        group: Group::Privacy,
        hive: Hive::Machine,
        when: When::Restart,
        good: true,
        name: "Only the required diagnostic data",
        what: "Windows sends Microsoft the least it can: whether it works and is up to date. Nothing about how you use it.",
        but: "Settings will say that your organization manages this. Preview versions of Windows need the optional data.",
        values: &[v(r"SOFTWARE\Policies\Microsoft\Windows\DataCollection", "AllowTelemetry", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "diagtrack",
        group: Group::Privacy,
        hive: Hive::Machine,
        when: When::Restart,
        name: "No service for diagnostic data",
        what: "The service that collects and sends diagnostic data no longer starts with Windows.",
        but: "Computers of a company or school may need it for their reports.",
        needs: r"SYSTEM\CurrentControlSet\Services\DiagTrack",
        values: &[v(r"SYSTEM\CurrentControlSet\Services\DiagTrack", "Start", Num(4), Num(2))],
        ..BASE
    },
    Tweak {
        id: "typing",
        group: Group::Privacy,
        when: When::SignIn,
        name: "Do not learn from what I type",
        what: "Windows no longer collects your words and handwriting for a dictionary of your own.",
        but: "Suggestions while typing on the touch keyboard and handwriting get worse.",
        values: &[
            v(INK, "RestrictImplicitInkCollection", Num(1), Num(0)),
            v(INK, "RestrictImplicitTextCollection", Num(1), Num(0)),
            v(r"Software\Microsoft\InputPersonalization\TrainedDataStore", "HarvestContacts", Num(0), Num(1)),
            v(r"Software\Microsoft\Personalization\Settings", "AcceptedPrivacyPolicy", Num(0), Num(1)),
            v(r"Software\Microsoft\Input\TIPC", "Enabled", Num(0), Num(1)),
        ],
        ..BASE
    },
    Tweak {
        id: "activity",
        group: Group::Privacy,
        hive: Hive::Machine,
        when: When::Restart,
        good: true,
        name: "No activity history",
        what: "Windows no longer keeps or sends a list of the apps, files and websites you opened.",
        values: &[v(r"SOFTWARE\Policies\Microsoft\Windows\System", "PublishUserActivities", Num(0), Gone), v(r"SOFTWARE\Policies\Microsoft\Windows\System", "UploadUserActivities", Num(0), Gone)],
        ..BASE
    },
    Tweak {
        id: "launches",
        group: Group::Privacy,
        name: "Do not remember which apps I start",
        what: "Windows no longer counts how often you start each app.",
        but: "The Start menu of Windows cannot show your most used apps, and Win+R forgets what you typed there.",
        values: &[v(ADVANCED, "Start_TrackProgs", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "feedback",
        group: Group::Privacy,
        good: true,
        name: "No questions for feedback",
        what: "Windows never asks how you like it.",
        values: &[v(r"Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", Num(0), Gone), v(r"Software\Microsoft\Siuf\Rules", "PeriodInNanoSeconds", Gone, Gone)],
        ..BASE
    },
    Tweak {
        id: "recall",
        group: Group::Ai,
        hive: Hive::Machine,
        when: When::Restart,
        name: "No Recall",
        what: "Recall cannot take pictures of your screen, whoever turns it on.",
        but: "Windows deletes the pictures Recall has already taken. Undoing does not bring them back.",
        loses: true,
        values: &[v(AI, "DisableAIDataAnalysis", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "click-to-do",
        group: Group::Ai,
        hive: Hive::Machine,
        when: When::Restart,
        name: "No Click to Do",
        what: "Win+click no longer looks through what is on the screen for things to do with it.",
        but: "Microsoft promises this only for Windows Pro and larger editions.",
        values: &[v(AI, "DisableClickToDo", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "paint-ai",
        group: Group::Ai,
        hive: Hive::Machine,
        name: "No AI in Paint",
        what: "Paint loses its buttons for made-up pictures and fillings.",
        but: "Microsoft promises this only for Windows Pro and larger editions.",
        values: &[v(PAINT, "DisableCocreator", Num(1), Gone), v(PAINT, "DisableGenerativeFill", Num(1), Gone), v(PAINT, "DisableImageCreator", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "notepad-ai",
        group: Group::Ai,
        hive: Hive::Machine,
        name: "No AI in Notepad",
        what: "Notepad loses its buttons for writing and rewriting text.",
        values: &[v(r"SOFTWARE\Policies\WindowsNotepad", "DisableAIFeatures", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "edge-background",
        group: Group::Background,
        hive: Hive::Machine,
        when: When::Restart,
        good: true,
        name: "Edge only when it is open",
        what: "Edge no longer starts with Windows and ends when you close it.",
        but: "It opens a little later the first time. Edge will say that it is managed by an organization.",
        values: &[v(EDGE, "StartupBoostEnabled", Num(0), Gone), v(EDGE, "BackgroundModeEnabled", Num(0), Gone)],
        ..BASE
    },
    Tweak {
        id: "game-capture",
        group: Group::Background,
        when: When::SignIn,
        name: "No recording of games in the background",
        what: "Windows no longer records while you play. Games get that power back.",
        but: "The Game Bar (Win+G) cannot record or save the last moments.",
        values: &[v(r"System\GameConfigStore", "GameDVR_Enabled", Num(0), Num(1)), v(r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "startup-delay",
        group: Group::Background,
        when: When::SignIn,
        name: "Start my startup apps at once",
        what: "Windows no longer waits a while before it opens the apps that start with it.",
        but: "On a computer with a hard disk the desktop may take longer to answer.",
        values: &[
            v(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "Startupdelayinmsec", Num(0), Gone),
            v(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "WaitForIdleState", Num(0), Gone),
        ],
        ..BASE
    },
    Tweak {
        id: "extensions",
        group: Group::Explorer,
        name: "Show file name extensions",
        what: "You see that a file is really called invoice.pdf.exe. It is also safer.",
        values: &[v(ADVANCED, "HideFileExt", Num(0), Num(1))],
        ..BASE
    },
    Tweak {
        id: "hidden-files",
        group: Group::Explorer,
        name: "Show hidden files",
        what: "File Explorer shows files and folders that are marked as hidden. The protected ones of Windows stay hidden.",
        values: &[v(ADVANCED, "Hidden", Num(1), Num(2))],
        ..BASE
    },
    Tweak {
        id: "this-pc",
        group: Group::Explorer,
        name: "Open File Explorer at This PC",
        what: "New windows of File Explorer start with your drives, not with Home.",
        values: &[v(ADVANCED, "LaunchTo", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "old-menu",
        group: Group::Explorer,
        when: When::SignIn,
        name: "The full menu on a right click",
        what: "A right click in File Explorer opens the whole menu at once, without Show more options.",
        values: &[v(r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32", "", Text(""), Gone)],
        ..BASE
    },
    Tweak {
        id: "end-task",
        group: Group::Explorer,
        when: When::SignIn,
        name: "End task on the Windows taskbar",
        what: "A right click on an app in the taskbar of Windows can end it.",
        values: &[v(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarDeveloperSettings", "TaskbarEndTask", Num(1), Gone)],
        ..BASE
    },
    Tweak {
        id: "mouse",
        group: Group::Input,
        when: When::SignIn,
        name: "No mouse acceleration",
        what: "The pointer goes as far as your hand, no matter how fast. Many players prefer that.",
        but: "The mouse will feel different, and touchpads slower.",
        values: &[v(MOUSE, "MouseSpeed", Text("0"), Text("1")), v(MOUSE, "MouseThreshold1", Text("0"), Text("6")), v(MOUSE, "MouseThreshold2", Text("0"), Text("10"))],
        ..BASE
    },
    Tweak {
        id: "sticky-keys",
        group: Group::Input,
        when: When::SignIn,
        name: "Shift five times does nothing",
        what: "Pressing Shift five times no longer asks whether to turn on Sticky Keys.",
        but: "Sticky Keys can still be turned on in the settings of Windows.",
        values: &[v(r"Control Panel\Accessibility\StickyKeys", "Flags", Text("506"), Text("510"))],
        ..BASE
    },
];

pub fn find(id: &str) -> Option<&'static Tweak> {
    TWEAKS.iter().find(|t| t.id == id)
}

/// A value just as the registry has it: the number of its type, and its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Raw {
    pub kind: u32,
    pub data: Vec<u8>,
}
impl Want {
    pub fn raw(self) -> Option<Raw> {
        match self {
            Num(n) => Some(Raw { kind: 4, data: n.to_le_bytes().to_vec() }),
            Text(s) => Some(Raw { kind: 1, data: s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }),
            Gone => None,
        }
    }
}
/// For people to read.
pub fn shown(r: &Option<Raw>) -> String {
    match r {
        None => "—".into(),
        Some(Raw { kind: 4, data }) if data.len() == 4 => u32::from_le_bytes([data[0], data[1], data[2], data[3]]).to_string(),
        Some(Raw { kind: 1 | 2, data }) => {
            let t: Vec<u16> = data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
            format!("\"{}\"", String::from_utf16_lossy(&t))
        }
        Some(Raw { data, .. }) => data.iter().take(12).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
    }
}

/// What the registry has to be able to do. Whatever goes wrong is an error: a value that could not be read is not
/// a value that does not exist.
pub trait Registry {
    type Error: Debug;
    fn read(&self, h: Hive, path: &str, name: &str) -> Result<Option<Raw>, Self::Error>;
    /// `None` deletes the value, which may be gone already. Keys on the way are made.
    fn write(&mut self, h: Hive, path: &str, name: &str, v: Option<&Raw>) -> Result<(), Self::Error>;
    fn has_key(&self, h: Hive, path: &str) -> Result<bool, Self::Error>;
    /// Delete a key if there is nothing in it.
    fn prune(&mut self, h: Hive, path: &str) -> Result<(), Self::Error>;
    /// The notes about earlier values. They are on the disk when this returns.
    fn note(&self, h: Hive, id: &str) -> Result<Option<String>, Self::Error>;
    fn set_note(&mut self, h: Hive, id: &str, text: Option<&str>) -> Result<(), Self::Error>;
    /// Everything written so far is on the disk when this returns.
    fn flush(&mut self, h: Hive) -> Result<(), Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub path: String,
    pub name: String,
    pub was: Option<Raw>,
    pub now: Option<Raw>,
    /// Keys that did not exist, the outermost first.
    #[serde(default)]
    pub made: Vec<String>,
}
/// What was there before Skew changed something.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    /// Whether it was turned on or off.
    pub on: bool,
    /// Seconds since 1970.
    pub at: i64,
    pub list: Vec<Saved>,
}

#[derive(Debug, PartialEq)]
pub enum Fail<E> {
    /// Windows said no. Everything is as it was before.
    Windows(E),
    /// The note is not readable, so nothing was touched.
    Note,
    /// It went wrong halfway and could not be taken back at once. The note is there, so it can be undone later.
    Half(E),
}
impl<E> From<E> for Fail<E> {
    fn from(e: E) -> Self {
        Fail::Windows(e)
    }
}

pub fn note<R: Registry>(r: &R, h: Hive, id: &str) -> Result<Option<Note>, Fail<R::Error>> {
    match r.note(h, id)? {
        None => Ok(None),
        Some(t) => serde_json::from_str(&t).map(Some).map_err(|_| Fail::Note),
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct State {
    pub on: bool,
    /// Skew changed it, and at least one value still is what Skew made it.
    pub ours: Option<Note>,
    /// Only a part of it is in place: Skew was interrupted, or somebody else has changed it since.
    pub partly: bool,
    /// What is there now, in the order of `Tweak::values`.
    pub now: Vec<Option<Raw>>,
}
pub fn state<R: Registry>(r: &R, t: &Tweak) -> Result<State, Fail<R::Error>> {
    let now = t.values.iter().map(|v| r.read(t.hive, v.path, v.name)).collect::<Result<Vec<_>, _>>()?;
    let on = t.values.iter().zip(&now).all(|(v, n)| v.on.raw() == *n);
    let mut ours = None;
    let mut partly = false;
    if let Some(n) = note(r, t.hive, t.id)? {
        let mut held = (0, 0);
        for s in n.list.iter().filter(|s| s.was != s.now) {
            held.0 += 1;
            held.1 += (r.read(t.hive, &s.path, &s.name)? == s.now) as usize;
        }
        if held.1 > 0 {
            partly = held.1 < held.0;
            ours = Some(n);
        }
    }
    Ok(State { on, ours, partly, now })
}
pub fn offered<R: Registry>(r: &R, t: &Tweak) -> bool {
    t.needs.is_empty() || r.has_key(t.hive, t.needs).unwrap_or(false)
}

/// Turn something on or off, after writing down what was there. Doing it twice is no harm: what is known to be
/// Skew's own doing never takes the place of what was there before.
pub fn apply<R: Registry>(r: &mut R, t: &Tweak, on: bool, at: i64) -> Result<(), Fail<R::Error>> {
    let old = note(r, t.hive, t.id)?;
    // Keys that are only there because of another change. Whichever of the two is undone last takes them away.
    let mut skews: Vec<String> = vec![];
    for o in TWEAKS.iter().filter(|o| o.hive == t.hive && o.id != t.id) {
        skews.extend(note(r, o.hive, o.id).ok().flatten().into_iter().flat_map(|n| n.list).flat_map(|s| s.made));
    }
    let mut list = vec![];
    for v in t.values {
        let cur = r.read(t.hive, v.path, v.name)?;
        let before = old.as_ref().and_then(|o| o.list.iter().find(|s| s.path == v.path && s.name == v.name));
        let was = before.filter(|b| b.now == cur).map_or(cur, |b| b.was.clone());
        let mut made = before.map_or(vec![], |b| b.made.clone());
        for (i, _) in v.path.match_indices('\\').chain([(v.path.len(), "")]) {
            let k = &v.path[..i];
            if !made.iter().any(|m| m == k) && (skews.iter().any(|m| m == k) || !r.has_key(t.hive, k)?) {
                made.push(k.into());
            }
        }
        made.sort_by_key(|k| k.len());
        list.push(Saved { path: v.path.into(), name: v.name.into(), was, now: if on { v.on } else { v.usual }.raw(), made });
    }
    // What an older version of Skew changed and this one does not know.
    for s in old.iter().flat_map(|o| &o.list) {
        if !list.iter().any(|l| l.path == s.path && l.name == s.name) {
            list.push(s.clone());
        }
    }
    let n = Note { id: t.id.into(), on, at, list };
    let text = serde_json::to_string(&n).map_err(|_| Fail::Note)?;
    r.set_note(t.hive, t.id, Some(&text))?;
    if r.note(t.hive, t.id)?.as_deref() != Some(&text) {
        return Err(Fail::Note);
    }
    let known = &n.list[..t.values.len()];
    for s in known {
        if let Err(e) = r.write(t.hive, &s.path, &s.name, s.now.as_ref()) {
            return Err(if undo(r, t.hive, t.id).is_ok() { Fail::Windows(e) } else { Fail::Half(e) });
        }
    }
    r.flush(t.hive).map_err(Fail::Half)
}

/// Put back what was there. Returns how many values were left alone, because somebody has changed them since.
/// Until the last one is back the note stays, so an interrupted undo is simply done again.
pub fn undo<R: Registry>(r: &mut R, h: Hive, id: &str) -> Result<usize, Fail<R::Error>> {
    let Some(n) = note(r, h, id)? else { return Ok(0) };
    let mut left = 0;
    for s in &n.list {
        let cur = r.read(h, &s.path, &s.name)?;
        if cur == s.was {
            continue;
        }
        if cur == s.now {
            r.write(h, &s.path, &s.name, s.was.as_ref())?;
        } else {
            left += 1;
        }
    }
    let mut made: Vec<&String> = n.list.iter().flat_map(|s| &s.made).collect();
    made.sort_by_key(|k| std::cmp::Reverse(k.len()));
    made.dedup();
    for k in made {
        // All values are back. Where Windows keeps an empty key for itself, that is no reason to try forever.
        let _ = r.prune(h, k);
    }
    r.flush(h)?;
    r.set_note(h, id, None)?;
    Ok(left)
}

/// Apps that come with Windows or a new computer and that many people never open. Skew offers to remove them, nothing
/// else: an app that is not here was chosen by somebody. The names are those of the packages, without the publisher's number.
/// `true`: few people miss it, so it stands at the top.
pub const APPS: &[(&str, bool)] = &[
    ("Clipchamp.Clipchamp", true),
    ("Microsoft.549981C3F5F10", true),
    ("Microsoft.BingFinance", true),
    ("Microsoft.BingNews", true),
    ("Microsoft.BingSports", true),
    ("Microsoft.BingTravel", true),
    ("Microsoft.BingWeather", true),
    ("Microsoft.Copilot", true),
    ("Microsoft.Getstarted", true),
    ("Microsoft.Microsoft3DViewer", true),
    ("Microsoft.MicrosoftJournal", true),
    ("Microsoft.MicrosoftOfficeHub", true),
    ("Microsoft.MicrosoftPCManager", true),
    ("Microsoft.MicrosoftSolitaireCollection", true),
    ("Microsoft.MixedReality.Portal", true),
    ("Microsoft.PowerAutomateDesktop", true),
    ("Microsoft.Print3D", true),
    ("Microsoft.SkypeApp", true),
    ("Microsoft.Windows.DevHome", true),
    ("Microsoft.WindowsFeedbackHub", true),
    ("Microsoft.WindowsMaps", true),
    ("Microsoft.ZuneVideo", true),
    ("MicrosoftCorporationII.MicrosoftFamily", true),
    ("MicrosoftTeams", true),
    ("MSTeams", true),
    ("4DF9E0F8.Netflix", true),
    ("7EE7776C.LinkedInforWindows", true),
    ("Amazon.com.Amazon", true),
    ("AmazonVideo.PrimeVideo", true),
    ("BytedancePte.Ltd.TikTok", true),
    ("Disney.37853FC22B2CE", true),
    ("FACEBOOK.FACEBOOK", true),
    ("Facebook.InstagramBeta", true),
    ("king.com.CandyCrushSaga", true),
    ("king.com.CandyCrushSodaSaga", true),
    ("SpotifyAB.SpotifyMusic", false),
    ("5319275A.WhatsAppDesktop", false),
    ("Microsoft.GamingApp", false),
    ("Microsoft.MicrosoftStickyNotes", false),
    ("Microsoft.MSPaint", false),
    ("Microsoft.OutlookForWindows", false),
    ("Microsoft.Paint", false),
    ("Microsoft.People", false),
    ("Microsoft.ScreenSketch", false),
    ("Microsoft.Todos", false),
    ("Microsoft.Whiteboard", false),
    ("Microsoft.Windows.Photos", false),
    ("Microsoft.WindowsAlarms", false),
    ("Microsoft.WindowsCalculator", false),
    ("Microsoft.WindowsCamera", false),
    ("Microsoft.windowscommunicationsapps", false),
    ("Microsoft.WindowsNotepad", false),
    ("Microsoft.WindowsSoundRecorder", false),
    ("Microsoft.XboxGamingOverlay", false),
    ("Microsoft.YourPhone", false),
    ("Microsoft.ZuneMusic", false),
    ("MicrosoftCorporationII.QuickAssist", false),
];
/// Whether an app is on the list, from the full name of its package: `Name_Version_Architecture_Resource_Publisher`.
pub fn app(full: &str) -> Option<bool> {
    let name = full.split('_').next()?;
    APPS.iter().find(|a| a.0.eq_ignore_ascii_case(name)).map(|a| a.1)
}
/// `Name_Publisher`, by which the store finds an app again.
pub fn family(full: &str) -> Option<String> {
    let (name, rest) = full.split_once('_')?;
    Some(format!("{name}_{}", rest.rsplit('_').next()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};

    /// A registry that loses power after some number of changes.
    #[derive(Clone, Default, PartialEq, Debug)]
    struct Fake {
        keys: HashSet<(u8, String)>,
        values: BTreeMap<(u8, String, String), Raw>,
        notes: BTreeMap<(u8, String), String>,
        /// Changes until the end.
        left: Option<usize>,
        /// Windows makes the key, but not this value in it.
        refuse: Option<&'static str>,
        /// Windows does not give keys back.
        keeps: bool,
    }
    impl Fake {
        fn step(&mut self) -> Result<(), &'static str> {
            match &mut self.left {
                Some(0) => Err("no power"),
                Some(n) => {
                    *n -= 1;
                    Ok(())
                }
                None => Ok(()),
            }
        }
        fn same(&self, o: &Fake) -> bool {
            self.keys == o.keys && self.values == o.values && self.notes == o.notes
        }
    }
    impl Registry for Fake {
        type Error = &'static str;
        fn read(&self, h: Hive, p: &str, n: &str) -> Result<Option<Raw>, &'static str> {
            Ok(self.values.get(&(h as u8, p.into(), n.into())).cloned())
        }
        fn write(&mut self, h: Hive, p: &str, n: &str, v: Option<&Raw>) -> Result<(), &'static str> {
            self.step()?;
            let k = (h as u8, p.to_string(), n.to_string());
            match v {
                None => {
                    self.values.remove(&k);
                }
                Some(v) => {
                    for (i, _) in p.match_indices('\\').chain([(p.len(), "")]) {
                        self.keys.insert((h as u8, p[..i].into()));
                    }
                    if self.refuse == Some(n) {
                        return Err("refused");
                    }
                    self.values.insert(k, v.clone());
                }
            }
            Ok(())
        }
        fn has_key(&self, h: Hive, p: &str) -> Result<bool, &'static str> {
            Ok(self.keys.contains(&(h as u8, p.into())))
        }
        fn prune(&mut self, h: Hive, p: &str) -> Result<(), &'static str> {
            self.step()?;
            if self.keeps {
                return Err("refused");
            }
            let below = format!("{p}\\");
            if !self.keys.iter().any(|k| k.0 == h as u8 && k.1.starts_with(&below)) && !self.values.keys().any(|k| k.0 == h as u8 && k.1 == p) {
                self.keys.remove(&(h as u8, p.into()));
            }
            Ok(())
        }
        fn note(&self, h: Hive, id: &str) -> Result<Option<String>, &'static str> {
            Ok(self.notes.get(&(h as u8, id.into())).cloned())
        }
        fn set_note(&mut self, h: Hive, id: &str, t: Option<&str>) -> Result<(), &'static str> {
            self.step()?;
            match t {
                Some(t) => self.notes.insert((h as u8, id.into()), t.into()),
                None => self.notes.remove(&(h as u8, id.into())),
            };
            Ok(())
        }
        fn flush(&mut self, _: Hive) -> Result<(), &'static str> {
            self.step()
        }
    }
    /// Three computers: a fresh one without any of the values, one with what Windows usually has, one with something odd.
    fn computers() -> Vec<Fake> {
        let mut usual = Fake::default();
        let mut odd = Fake::default();
        for t in TWEAKS {
            for (i, v) in t.values.iter().enumerate() {
                if let Some(r) = v.usual.raw() {
                    usual.write(t.hive, v.path, v.name, Some(&r)).unwrap();
                }
                if i % 2 == 0 {
                    odd.write(t.hive, v.path, v.name, Some(&Raw { kind: 3, data: vec![i as u8, 7, 9] })).unwrap();
                }
            }
        }
        vec![Fake::default(), usual, odd]
    }

    #[test]
    fn everything_comes_back_exactly() {
        for first in computers() {
            let mut r = first.clone();
            for t in TWEAKS {
                apply(&mut r, t, true, 1).unwrap();
                let s = state(&r, t).unwrap();
                assert!(s.on && s.ours.is_some() && !s.partly, "{}", t.id);
            }
            for t in TWEAKS {
                assert_eq!(undo(&mut r, t.hive, t.id), Ok(0));
                assert!(state(&r, t).unwrap().ours.is_none());
            }
            assert!(r.same(&first));
        }
    }
    #[test]
    fn it_comes_back_from_an_end_at_any_moment() {
        for first in computers() {
            for t in TWEAKS {
                for cut in 0.. {
                    let mut r = first.clone();
                    r.left = Some(cut);
                    let whole = apply(&mut r, t, true, 1).is_ok();
                    // A new start of the program knows nothing but the registry. The next end comes while undoing.
                    for again in 0.. {
                        let mut u = r.clone();
                        u.left = Some(again);
                        let done = undo(&mut u, t.hive, t.id).is_ok();
                        u.left = None;
                        assert_eq!(undo(&mut u, t.hive, t.id), Ok(0));
                        assert!(u.same(&Fake { left: None, ..first.clone() }), "{} after {cut} and {again}", t.id);
                        if done {
                            break;
                        }
                    }
                    // Or it is applied once more, and undone after that.
                    r.left = None;
                    apply(&mut r, t, true, 2).unwrap();
                    apply(&mut r, t, true, 3).unwrap();
                    assert_eq!(undo(&mut r, t.hive, t.id), Ok(0));
                    assert!(r.same(&first), "{} after {cut}, twice", t.id);
                    if whole {
                        break;
                    }
                }
            }
        }
    }
    #[test]
    fn what_others_changed_since_is_theirs() {
        let t = find("tips").unwrap();
        let mut r = computers().remove(1);
        apply(&mut r, t, true, 1).unwrap();
        let theirs = Num(5).raw();
        r.write(t.hive, t.values[0].path, t.values[0].name, theirs.as_ref()).unwrap();
        assert!(state(&r, t).unwrap().partly);
        assert_eq!(undo(&mut r, t.hive, t.id), Ok(1));
        assert_eq!(r.read(t.hive, t.values[0].path, t.values[0].name).unwrap(), theirs);
        assert_eq!(r.read(t.hive, t.values[1].path, t.values[1].name).unwrap(), Num(1).raw());
    }
    #[test]
    fn when_windows_says_no_nothing_is_left_behind() {
        let t = find("tips").unwrap();
        for first in computers() {
            let mut r = Fake { refuse: Some(t.values[2].name), ..first.clone() };
            assert_eq!(apply(&mut r, t, true, 1), Err(Fail::Windows("refused")));
            assert!(r.same(&first));
            // At worst an empty key. No note stays for something that never happened.
            let mut r = Fake { refuse: Some(t.values[2].name), keeps: true, ..first.clone() };
            assert_eq!(apply(&mut r, t, true, 1), Err(Fail::Windows("refused")));
            assert!(r.values == first.values && r.notes.is_empty());
        }
    }
    #[test]
    fn a_broken_note_stops_everything() {
        let t = &TWEAKS[0];
        let mut r = Fake::default();
        r.set_note(t.hive, t.id, Some("{")).unwrap();
        let before = r.clone();
        assert_eq!((apply(&mut r, t, true, 1), undo(&mut r, t.hive, t.id), state(&r, t).is_err()), (Err(Fail::Note), Err(Fail::Note), true));
        assert!(r.same(&before));
    }
    #[test]
    fn what_somebody_else_turned_on_can_be_turned_off_and_back() {
        for t in TWEAKS {
            let mut r = Fake::default();
            for v in t.values {
                r.write(t.hive, v.path, v.name, v.on.raw().as_ref()).unwrap();
            }
            let first = r.clone();
            let s = state(&r, t).unwrap();
            assert!(s.on && s.ours.is_none());
            apply(&mut r, t, false, 1).unwrap();
            let s = state(&r, t).unwrap();
            assert!(!s.on && s.ours.is_some(), "{}", t.id);
            undo(&mut r, t.hive, t.id).unwrap();
            assert_eq!(r.values, first.values);
        }
    }
    #[test]
    fn nothing_that_keeps_a_computer_safe_is_touched() {
        let never = [
            "update",
            "defender",
            "smartscreen",
            "firewall",
            "security",
            "policies\\system",
            "\\lsa",
            "winlogon",
            "wscsvc",
            "windefend",
            "wuauserv",
            "usosvc",
            "bits",
            "deviceguard",
            "bitlocker",
            "crypt",
            "safeboot",
            "enablelua",
            "amsi",
        ];
        for t in TWEAKS {
            for v in t.values {
                let s = format!("{}\\{}", v.path, v.name).to_lowercase();
                assert!(!never.iter().any(|n| s.contains(n)), "{}: {s}", t.id);
            }
        }
        for a in ["Microsoft.SecHealthUI", "Microsoft.WindowsStore", "Microsoft.DesktopAppInstaller", "Microsoft.WindowsTerminal", "Microsoft.Edge", "Microsoft.StorePurchaseApp"] {
            assert_eq!(app(&format!("{a}_1.0_x64__8wekyb3d8bbwe")), None, "{a}");
        }
    }
    #[test]
    fn the_list_is_in_order() {
        let mut ids = HashSet::new();
        let mut values = HashSet::new();
        for t in TWEAKS {
            assert!(ids.insert(t.id), "{} twice", t.id);
            assert!(!t.values.is_empty() && !t.name.is_empty() && !t.what.is_empty(), "{}", t.id);
            assert!(!(t.loses && (t.good || t.but.is_empty())), "{}: what loses something is no suggestion", t.id);
            for v in t.values {
                // Two that share a value could not be undone one by one.
                assert!(values.insert((t.hive.short(), v.path.to_lowercase(), v.name.to_lowercase())), "{}: {} twice", t.id, v.name);
                // Windows would refuse these without an administrator.
                assert!(t.hive != Hive::User || !v.path.to_lowercase().contains("\\policies"), "{}: {}", t.id, v.path);
            }
        }
        assert!(TWEAKS.is_sorted_by_key(|t| Group::ALL.iter().position(|g| *g == t.group)));
    }
    #[test]
    fn names_of_packages() {
        assert_eq!(app("Microsoft.BingNews_4.55.1_x64__8wekyb3d8bbwe"), Some(true));
        assert_eq!(app("Microsoft.BingNewsletter_4.55.1_x64__8wekyb3d8bbwe"), None);
        assert_eq!(family("Microsoft.BingNews_4.55.1_x64__8wekyb3d8bbwe").as_deref(), Some("Microsoft.BingNews_8wekyb3d8bbwe"));
        assert_eq!(app(""), None);
    }
    #[test]
    fn values_for_people() {
        assert_eq!([shown(&Num(4).raw()), shown(&Text("506").raw()), shown(&None)], ["4", "\"506\"", "—"].map(String::from));
    }
}
