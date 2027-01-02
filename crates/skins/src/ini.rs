//! The sections of a skin and of all it includes, as one list in the order in which things are drawn.
use crate::vars::{expand, Known};
use std::collections::HashMap;

/// An include within an include within … is a circle at the latest here.
const DEEP: usize = 24;
/// More than any skin has; a circle that grows sideways ends here.
const FILES: usize = 500;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub name: String,
    /// As written, in order. Names are compared without regard to capitals.
    pub keys: Vec<(String, String)>,
}
impl Section {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys.iter().find(|k| k.0.eq_ignore_ascii_case(key)).map(|k| k.1.as_str())
    }
    pub fn set(&mut self, key: &str, value: &str) {
        match self.keys.iter_mut().find(|k| k.0.eq_ignore_ascii_case(key)) {
            Some(k) => k.1 = value.into(),
            None => self.keys.push((key.into(), value.into())),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ini {
    pub sections: Vec<Section>,
    /// Files that were asked for and could not be read.
    pub missing: Vec<String>,
}
impl Ini {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name.eq_ignore_ascii_case(name))
    }
    /// Read a skin. `given` are the variables that are there before any of its own, with their names in small letters.
    /// `file` gives the text of an included file.
    pub fn read(text: &str, given: &HashMap<String, String>, file: &dyn Fn(&str) -> Option<String>) -> Ini {
        let mut r = Reader { out: Ini::default(), known: given.clone(), given, file, files: 0 };
        r.take(text, 0);
        r.out
    }
}

/// The text of a file: UTF-16 as Rainmeter's own editor saves it, UTF-8, or the letters of Western Europe in old ones.
pub fn decode(b: &[u8]) -> String {
    let wide = |b: &[u8], pair: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| pair(*c)).collect::<Vec<_>>());
    match b {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => {
            let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
            std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| old(*c)).collect(), String::from)
        }
    }
}
/// Windows-1252.
fn old(c: u8) -> char {
    const ODD: [char; 32] =
        ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ'];
    if (0x80..0xa0).contains(&c) {
        ODD[c as usize - 0x80]
    } else {
        c as char
    }
}

/// One file as it is written.
fn parts(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = vec![];
    // Where a line goes: nowhere before the first section, and nowhere in one that is there already.
    let mut on = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.split_once(']')).map(|l| l.0.trim()) {
            on = !name.is_empty() && !out.iter().any(|s| s.name.eq_ignore_ascii_case(name));
            if on {
                out.push(Section { name: name.into(), keys: vec![] });
            }
            continue;
        }
        let (true, Some(s), Some((key, value))) = (on, out.last_mut(), line.split_once('=')) else { continue };
        let (key, value) = (key.trim(), bare(value.trim()));
        // The first one counts, as with everything in Windows that reads such files.
        if !key.is_empty() && s.get(key).is_none() {
            s.keys.push((key.into(), value.into()));
        }
    }
    out
}
/// Without the quotes around it.
fn bare(v: &str) -> &str {
    let inner = |q: char| v.strip_prefix(q).and_then(|v| v.strip_suffix(q));
    inner('"').or_else(|| inner('\'')).unwrap_or(v)
}

struct Reader<'a> {
    out: Ini,
    known: HashMap<String, String>,
    given: &'a HashMap<String, String>,
    file: &'a dyn Fn(&str) -> Option<String>,
    files: usize,
}
impl Reader<'_> {
    fn take(&mut self, text: &str, depth: usize) {
        for s in parts(text) {
            let mut includes = vec![];
            let own = s.name.eq_ignore_ascii_case("variables");
            let at = match self.out.sections.iter().position(|o| o.name.eq_ignore_ascii_case(&s.name)) {
                Some(i) => i,
                None => {
                    self.out.sections.push(Section { name: s.name.clone(), keys: vec![] });
                    self.out.sections.len() - 1
                }
            };
            for (k, v) in s.keys {
                if k.get(..8).is_some_and(|k| k.eq_ignore_ascii_case("@include")) {
                    includes.push(v);
                    continue;
                }
                // What comes later counts more.
                self.out.sections[at].set(&k, &v);
                // The folders stay what they are.
                if own && !self.given.contains_key(&k.to_lowercase()) {
                    self.known.insert(k.to_lowercase(), v);
                }
            }
            for path in includes {
                let path = expand(&path, &Known(&self.known));
                self.files += 1;
                match (self.file)(&path).filter(|_| depth < DEEP && self.files < FILES) {
                    Some(t) => self.take(&t, depth + 1),
                    None => self.out.missing.push(path),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(text: &str, files: &[(&str, &str)]) -> Ini {
        let given = HashMap::from([("@".to_string(), "res\\".to_string())]);
        Ini::read(text, &given, &|p| files.iter().find(|f| f.0 == p).map(|f| f.1.into()))
    }
    fn names(i: &Ini) -> Vec<&str> {
        i.sections.iter().map(|s| s.name.as_str()).collect()
    }
    #[test]
    fn a_file() {
        let i = read("\u{feff}lost=1\r\n[Rainmeter]\r\nUpdate = 1000 \r\n; no\r\n\r\n[A]\r\nText=\"a = b\"\r\ntext=second\r\nOdd\r\n[a]\r\nText=other", &[]);
        assert_eq!(names(&i), ["Rainmeter", "A"]);
        assert_eq!(i.section("rainmeter").unwrap().get("UPDATE"), Some("1000"));
        assert_eq!(i.section("A").unwrap().get("Text"), Some("a = b"));
        assert_eq!(i.section("A").unwrap().keys.len(), 1);
    }
    #[test]
    fn includes_come_after_their_section_and_count_more() {
        let files = [("res\\vars.inc", "[Variables]\nSize=20\nMore=clock\n@Include=#@##More#.inc"), ("res\\clock.inc", "[Clock]\nX=1\n[Style]\nH=9")];
        let i = read("[Variables]\nSize=10\nColor=1,2,3\n@IncludeAll=#@#vars.inc\n[Style]\nW=5\nH=5\n[End]\nX=0", &files);
        assert_eq!(names(&i), ["Variables", "Clock", "Style", "End"]);
        let v = i.section("Variables").unwrap();
        assert_eq!((v.get("Size"), v.get("Color")), (Some("20"), Some("1,2,3")));
        // The style in the skin itself comes later than the included one.
        let s = i.section("Style").unwrap();
        assert_eq!((s.get("H"), s.get("W")), (Some("5"), Some("5")));
        assert!(i.missing.is_empty());
    }
    #[test]
    fn letters() {
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("°C ä".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode(&wide), "°C ä");
        assert_eq!(decode("\u{feff}°C ä".as_bytes()), "°C ä");
        assert_eq!(decode(b"\xb0C \xe4 \x80"), "°C ä €");
        assert_eq!(decode(&[0xff, 0xfe, 1]), "");
    }
    #[test]
    fn circles_and_missing_files_end() {
        let i = read("[A]\n@Include=me\n@Include2=gone\nX=1", &[("me", "[A]\n@Include=me\n@Include2=me")]);
        assert_eq!(i.section("A").unwrap().get("X"), Some("1"));
        assert!(i.missing.contains(&"gone".to_string()));
    }
    #[test]
    fn nonsense_is_no_trouble() {
        for t in ["[", "]", "[]\na=1", "=", "[A\nx=1", "[ä]\n@inclüde=1\n@Include=", "\"", "[a]\nb='"] {
            read(t, &[]);
        }
    }
}
