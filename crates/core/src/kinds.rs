//! What kind of program an app is, for the themes that give every app a sign of the same make.
//! Known are only names that cannot mean anything else; every other app keeps its own picture.

/// The signs lie in our icon font from here on, in the order of `ALL`. See `crates/compose/fonts/make/icons.py`.
const FIRST: u32 = 0xE000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    App,
    Files,
    Web,
    Music,
    Mail,
    Code,
    Chat,
    Notes,
    Pictures,
    Terminal,
    Tasks,
    Store,
    Settings,
    Film,
    Calculator,
    Maps,
    Drawing,
    Sheet,
    Clock,
    Text,
    Slides,
    Games,
    Calendar,
    Meeting,
    Book,
    Cloud,
    Phone,
    Assistant,
    Solid,
    Shield,
    Archive,
    Sound,
}
use Kind::*;
const ALL: [Kind; 32] = [
    App, Files, Web, Music, Mail, Code, Chat, Notes, Pictures, Terminal, Tasks, Store, Settings, Film, Calculator, Maps, Drawing, Sheet, Clock, Text, Slides, Games, Calendar, Meeting, Book, Cloud,
    Phone, Assistant, Solid, Shield, Archive, Sound,
];

impl Kind {
    pub fn sign(self) -> char {
        char::from_u32(FIRST + ALL.iter().position(|k| *k == self).unwrap_or(0) as u32).unwrap_or(' ')
    }
    /// The colours of its plate in Daylight, from the top to the bottom.
    pub fn colours(self) -> (u32, u32) {
        match self {
            Files => (0x6fb4ff, 0x1f6fe5),
            Web => (0x5fe0d2, 0x0a8f9c),
            Music => (0xff8f7a, 0xe23a5f),
            Mail => (0x8da2ff, 0x4a4fe0),
            Code => (0x5a5d68, 0x17181d),
            Chat | Phone => (0x8fe28b, 0x1f9d55),
            Notes | Book => (0xffd978, 0xf09a1a),
            Pictures => (0xf6a6e0, 0xb147d6),
            Terminal => (0x4a4d55, 0x0e0f12),
            Tasks => (0xff9d8a, 0xd9372c),
            Store | Cloud | Text => (0x7fd3ff, 0x1686d9),
            Film | Games => (0xb79bff, 0x6a3fdc),
            Calculator | Slides => (0xffc08a, 0xe8701f),
            Maps => (0xa6e58f, 0x3b9b3f),
            Drawing => (0xff9fc4, 0xd92f78),
            Sheet | Shield => (0x8fe0b4, 0x17885a),
            Clock | Assistant => (0x6a6d77, 0x1b1c21),
            Calendar | Meeting => (0xffb08f, 0xe2567a),
            App | Settings | Solid | Archive | Sound => (0xc3c7cf, 0x747a86),
        }
    }
    /// From the id of an app, which may be the path of its program, and its name.
    pub fn of(id: &str, name: &str) -> Option<Kind> {
        let id = id.to_lowercase();
        let file = id.rsplit(['\\', '/']).next().unwrap_or("");
        let file = file.strip_suffix(".exe").unwrap_or(file);
        let name = name.trim().to_lowercase();
        // Names of files and of apps, whole.
        let whole = |list: &[&str]| list.iter().any(|w| *w == file || *w == name);
        // Parts of the ids of apps from the store.
        let part = |list: &[&str]| !id.contains('\\') && list.iter().any(|w| id.contains(w));
        let rules: [(Kind, &[&str], &[&str]); 31] = [
            (Files, &["explorer", "skewfiles", "file explorer", "files", "skew files", "totalcmd64", "doublecmd"], &["microsoft.windows.explorer"]),
            (
                Web,
                &[
                    "chrome",
                    "google chrome",
                    "msedge",
                    "microsoft edge",
                    "firefox",
                    "mozilla firefox",
                    "brave",
                    "brave browser",
                    "opera",
                    "vivaldi",
                    "zen",
                    "zen browser",
                    "arc",
                    "librewolf",
                    "waterfox",
                    "chromium",
                    "tor browser",
                    "duckduckgo",
                    "helium",
                    "thorium",
                ],
                &["msedge", "microsoft.microsoftedge", "308046b0af4a39cb", "thebrowsercompany"],
            ),
            (
                Music,
                &["skewplay", "spotify", "apple music", "itunes", "foobar2000", "musicbee", "tidal", "deezer", "youtube music", "aimp", "winamp", "amazon music"],
                &["spotifyab", "appleinc.applemusic", "zunemusic"],
            ),
            (Mail, &["thunderbird", "outlook", "olk", "outlook (classic)", "outlook (new)", "mail", "proton mail", "mailspring", "spark"], &["windowscommunicationsapps", "outlookforwindows"]),
            (
                Code,
                &[
                    "code",
                    "visual studio code",
                    "code - insiders",
                    "vscodium",
                    "devenv",
                    "cursor",
                    "zed",
                    "sublime_text",
                    "sublime text",
                    "idea64",
                    "intellij idea",
                    "pycharm64",
                    "pycharm",
                    "webstorm64",
                    "webstorm",
                    "clion64",
                    "rider64",
                    "rustrover64",
                    "goland64",
                    "phpstorm64",
                    "studio64",
                    "android studio",
                    "notepad++",
                    "nvim-qt",
                    "windsurf",
                    "eclipse",
                    "lapce",
                    "t3 code",
                ],
                &["visualstudio.code"],
            ),
            (
                Chat,
                &["whatsapp", "telegram", "telegram desktop", "discord", "signal", "slack", "messenger", "element", "viber", "line", "wechat", "weixin", "instagram", "beeper", "kakaotalk", "zulip"],
                &["whatsappdesktop", "telegram", "discord", "slack", "messenger"],
            ),
            (
                Notes,
                &["notes", "notepad", "obsidian", "onenote", "notion", "sticky notes", "evernote", "joplin", "logseq", "standard notes", "voidpad", "samsung notes"],
                &["windowsnotepad", "stickynotes", "office.onenote"],
            ),
            (
                Pictures,
                &["photos", "i_view64", "irfanview", "xnview", "xnviewmp", "imageglass", "lightroom", "darktable", "google photos", "snippingtool", "snipping tool", "screenclippinghost"],
                &["windows.photos", "screensketch"],
            ),
            (
                Terminal,
                &[
                    "windowsterminal",
                    "wt",
                    "terminal",
                    "windows terminal",
                    "cmd",
                    "command prompt",
                    "powershell",
                    "windows powershell",
                    "pwsh",
                    "powershell 7",
                    "wezterm-gui",
                    "wezterm",
                    "alacritty",
                    "warp",
                    "mintty",
                    "git bash",
                    "wsl",
                    "putty",
                    "termius",
                    "tabby",
                    "hyper",
                ],
                &["windowsterminal"],
            ),
            (Tasks, &["taskmgr", "task manager", "skewtasks", "procexp64", "process explorer", "systeminformer", "perfmon", "resource monitor"], &[]),
            (Store, &["microsoft store", "store"], &["microsoft.windowsstore"]),
            (Settings, &["systemsettings", "settings", "control", "control panel", "mmc"], &["immersivecontrolpanel"]),
            (
                Film,
                &[
                    "vlc",
                    "vlc media player",
                    "mpv",
                    "mpc-hc64",
                    "potplayermini64",
                    "potplayer",
                    "media player",
                    "movies & tv",
                    "netflix",
                    "prime video",
                    "disney+",
                    "plex",
                    "jellyfin media player",
                    "resolve",
                    "davinci resolve",
                    "capcut",
                    "kdenlive",
                    "shotcut",
                    "losslesscut",
                    "adobe premiere pro",
                    "clipchamp",
                ],
                &["zunevideo", "netflix", "clipchamp"],
            ),
            (Calculator, &["calc", "calculator", "calculatorapp", "qalculate-gtk", "speedcrunch"], &["windowscalculator"]),
            (Maps, &["maps", "google maps", "google earth"], &["windowsmaps"]),
            (
                Drawing,
                &[
                    "mspaint",
                    "paint",
                    "krita",
                    "gimp",
                    "photoshop",
                    "illustrator",
                    "figma",
                    "paintdotnet",
                    "paint.net",
                    "inkscape",
                    "affinity designer 2",
                    "affinity photo 2",
                    "clip studio paint",
                    "canva",
                    "excalidraw",
                ],
                &["microsoft.paint", "figma"],
            ),
            (Sheet, &["excel", "scalc", "libreoffice calc"], &[]),
            (Clock, &["clock", "alarms & clock"], &["windowsalarms"]),
            (Text, &["winword", "word", "wordpad", "write", "swriter", "libreoffice writer"], &[]),
            (Slides, &["powerpnt", "powerpoint", "simpress", "libreoffice impress"], &[]),
            (
                Games,
                &[
                    "steam",
                    "steamwebhelper",
                    "epicgameslauncher",
                    "epic games launcher",
                    "xbox",
                    "gog galaxy",
                    "galaxyclient",
                    "battle.net",
                    "riotclientservices",
                    "riot client",
                    "ea app",
                    "ubisoft connect",
                    "minecraft launcher",
                    "roblox",
                    "roblox player",
                    "playnite",
                    "heroic",
                ],
                &["gamingapp", "xbox", "minecraft"],
            ),
            (Calendar, &["calendar", "google calendar", "fantastical"], &[]),
            (Meeting, &["zoom", "zoom workplace", "teams", "ms-teams", "microsoft teams", "webex", "google meet", "camera", "obs64", "obs studio"], &["msteams", "windowscamera"]),
            (Book, &["acrobat", "acrord32", "adobe acrobat", "sumatrapdf", "sumatra pdf", "okular", "kindle", "calibre", "zotero", "foxitpdfreader"], &[]),
            (Cloud, &["onedrive", "dropbox", "googledrivefs", "google drive", "megasync", "nextcloud", "proton drive", "weather"], &["bingweather"]),
            (Phone, &["phoneexperiencehost", "phone link"], &["yourphone"]),
            (Assistant, &["claude", "chatgpt", "copilot", "gemini", "perplexity", "lm studio", "ollama", "ollama app"], &["microsoft.copilot", "openai.chatgpt", "claude"]),
            (Solid, &["blender", "fusion360", "autodesk fusion", "freecad", "unity", "unity hub", "unrealeditor", "sketchup", "acad", "autocad", "sldworks"], &[]),
            (Shield, &["securityhealthsystray", "windows security", "keepassxc", "keepass", "bitwarden", "1password", "proton pass", "proton vpn", "malwarebytes", "nordvpn"], &["sechealthui"]),
            (Archive, &["7zfm", "7-zip file manager", "winrar", "nanazip", "peazip", "bandizip"], &["nanazip"]),
            (Sound, &["soundrecorder", "sound recorder", "voice recorder", "audacity", "fl64", "fl studio", "reaper", "ableton live", "voicemeeter"], &["windowssoundrecorder"]),
        ];
        rules.iter().find(|(_, names, parts)| whole(names) || part(parts)).map(|r| r.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apps_are_known_by_program_id_or_name() {
        for (id, name, kind) in [
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Google Chrome", Some(Web)),
            ("MSEdge", "Microsoft Edge", Some(Web)),
            ("Microsoft.Windows.Explorer", "Explorer", Some(Files)),
            ("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", Some(Terminal)),
            ("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Editor", Some(Notes)),
            (r"C:\Users\a\AppData\Local\Discord\app-1\Discord.exe", "Discord", Some(Chat)),
            ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify", Some(Music)),
            // A folder with the name of an app does not make one of it.
            (r"C:\Steam\steamapps\common\Terraria\Terraria.exe", "Terraria", None),
            (r"C:\Tools\discord-bot\run.exe", "run", None),
            ("", "", None),
        ] {
            assert_eq!(Kind::of(id, name), kind, "{id}");
        }
    }
    #[test]
    fn every_kind_has_a_sign_of_its_own() {
        for (i, k) in ALL.iter().enumerate() {
            assert_eq!(k.sign() as u32, FIRST + i as u32);
        }
        assert_eq!(Files.sign(), '\u{E001}');
    }
}
