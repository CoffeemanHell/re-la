//! The desktop's settings file, in the INI format of Qt's QSettings: the file of earlier versions reads on, and a theme
//! of someone's own may keep its values in it with QML's `Settings`. Nothing is held in memory: each call reads the
//! file, and a write changes one line of it, so whoever else writes to it loses nothing and what is not understood
//! here (typed values, comments) stays as it is.
use crate::settings::{Settings, write_private};
use serde_json::Value;
use std::borrow::Cow;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

const BLANK: [char; 3] = [' ', '\t', '\r'];

/// shortcut: a value over several lines (a backslash at the line's end) reads as its first line; Qt writes none.
pub struct IniSettings {
    path: PathBuf,
}

impl IniSettings {
    pub fn open(path: PathBuf) -> IniSettings {
        IniSettings { path }
    }

    /// None: it is there but cannot be read.
    fn lines(&self) -> Option<Vec<String>> {
        match std::fs::read(&self.path) {
            Ok(b) => Some(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines().map(str::to_string).collect()),
            Err(e) if e.kind() == ErrorKind::NotFound => Some(vec![]),
            Err(_) => None,
        }
    }

    /// One change at a time, in the whole process.
    fn edit(&self, change: impl FnOnce(&mut Vec<String>)) {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(old) = self.lines() else { return }; // written anew, it would lose the login and all else
        let mut new = old.clone();
        change(&mut new);
        if new != old {
            let file = std::fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone()); // a link stays a link
            write_private(&file, (new.join("\n") + "\n").as_bytes());
        }
    }
}

impl Settings for IniSettings {
    fn get(&self, key: &str) -> Option<Value> {
        let lines = self.lines()?;
        let at = *places(&lines, key).last()?; // as Qt: the last one counts
        unescape_value(lines[at].split_once('=')?.1).map(Value::String)
    }
    fn set(&self, key: &str, value: Value) {
        // as text, as the file holds it: a value reads back the same before and after a restart
        let text = match value {
            Value::String(s) => s,
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        let (section, name) = key.split_once('/').unwrap_or(("", key));
        let line = format!("{}={}", escape_key(name), escape_value(&text));
        self.edit(|lines| {
            if let Some(at) = places(lines, key).last() {
                lines[*at] = line;
            } else if let Some(at) = section_end(lines, section) {
                lines.insert(at, line);
            } else {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(match section {
                    "" => "[General]".into(),
                    "General" => "[%General]".into(), // a section of that name, not the keys without one
                    s => format!("[{}]", escape_key(s)),
                });
                lines.push(line);
            }
        });
    }
    fn remove(&self, key: &str) {
        self.edit(|lines| {
            for at in places(lines, key).into_iter().rev() {
                lines.remove(at);
            }
        });
    }
}

/// The section a line opens; "" for the keys without one.
fn header(line: &str) -> Option<String> {
    let name = line.trim_matches(BLANK).strip_prefix('[')?.split(']').next()?.trim_matches(BLANK);
    Some(match name {
        n if n.eq_ignore_ascii_case("General") => String::new(),
        n if n.eq_ignore_ascii_case("%General") => "General".into(),
        n => unescape_key(n),
    })
}

/// The lines that hold the key.
fn places(lines: &[String], key: &str) -> Vec<usize> {
    let mut section = String::new();
    let mut found = vec![];
    for (i, line) in lines.iter().enumerate() {
        if let Some(name) = header(line) {
            section = name;
        } else if let Some((name, _)) = line.split_once('=').filter(|_| !line.trim_start_matches(BLANK).starts_with(';')) {
            let name = unescape_key(name.trim_matches(BLANK));
            if key == if section.is_empty() { name } else { format!("{section}/{name}") } {
                found.push(i);
            }
        }
    }
    found
}

/// Where a new line of the section goes: after its last one.
fn section_end(lines: &[String], section: &str) -> Option<usize> {
    let mut inside = false;
    let mut end = None;
    for (i, line) in lines.iter().enumerate() {
        if let Some(name) = header(line) {
            inside = name == section;
        }
        if inside && !line.trim_matches(BLANK).is_empty() {
            end = Some(i + 1);
        }
    }
    end
}

/// Letters, digits and `_-.` as they are, a slash as a backslash, the rest as %XX (%UXXXX above 0xFF).
fn escape_key(k: &str) -> String {
    let mut out = String::new();
    for u in k.encode_utf16() {
        match char::from_u32(u32::from(u)) {
            Some('/') => out.push('\\'),
            Some(c) if c.is_ascii_alphanumeric() || "_-.".contains(c) => out.push(c),
            _ if u <= 0xFF => out += &format!("%{u:02X}"),
            _ => out += &format!("%U{u:04X}"),
        }
    }
    out
}

fn unescape_key(k: &str) -> String {
    let mut units: Vec<u16> = vec![];
    let mut rest = k;
    while let Some(c) = rest.chars().next() {
        let digits = rest.strip_prefix("%U").and_then(|r| r.get(..4)).or_else(|| rest.strip_prefix('%').and_then(|r| r.get(..2)));
        if let Some((d, u)) = digits.and_then(|d| Some((d, u16::from_str_radix(d, 16).ok()?))) {
            units.push(u);
            rest = &rest[if d.len() == 4 { 6 } else { 3 }..];
            continue;
        }
        units.extend_from_slice(if c == '\\' { '/' } else { c }.encode_utf16(&mut [0; 2]));
        rest = &rest[c.len_utf8()..];
    }
    String::from_utf16_lossy(&units)
}

fn escape_value(s: &str) -> String {
    let mut out = String::from(if s.starts_with('@') { "@" } else { "" }); // one @ alone starts a typed value
    let mut hex_before = false; // a hex digit after \x1 would read as a part of it
    for c in s.chars() {
        let code = |c: char| Cow::Owned(format!("\\x{:x}", c as u32));
        let part: Cow<str> = match c {
            '\u{7}' => "\\a".into(),
            '\u{8}' => "\\b".into(),
            '\u{c}' => "\\f".into(),
            '\n' => "\\n".into(),
            '\r' => "\\r".into(),
            '\t' => "\\t".into(),
            '\u{b}' => "\\v".into(),
            '"' => "\\\"".into(),
            '\\' => "\\\\".into(),
            c if c < ' ' || hex_before && c.is_ascii_hexdigit() => code(c),
            c => c.to_string().into(),
        };
        hex_before = part.starts_with("\\x");
        out += &part;
    }
    if s.contains([';', ',', '=']) || s.starts_with(' ') || s.ends_with(' ') { format!("\"{out}\"") } else { out }
}

/// None: a value QSettings stored with its type (`@Variant(…)`, `@ByteArray(…)`), nothing of re-la's.
fn unescape_value(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut quoted = false;
    let mut kept = 0; // blanks after this are not the value's: those before a comment
    let mut chars = raw.trim_matches(BLANK).chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.truncate(kept);
                break;
            }
            '\\' => match chars.next()? {
                'a' => out.push('\u{7}'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'v' => out.push('\u{b}'),
                '0' => out.push('\0'),
                'x' => {
                    let mut hex = String::new();
                    while let Some(h) = chars.next_if(char::is_ascii_hexdigit) {
                        hex.push(h);
                    }
                    out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
        if quoted || !BLANK.contains(&c) {
            kept = out.len();
        }
    }
    match out.strip_prefix('@') {
        Some(rest) if rest.starts_with('@') => Some(rest.to_string()),
        Some(_) => None,
        None => Some(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn file(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("re-la-ini-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("re-la.conf")
    }

    fn text(f: &Path) -> String {
        std::fs::read_to_string(f).unwrap()
    }

    // QSettings wrote it: the login and the rest are there, also after a write
    #[test]
    fn a_file_of_qsettings_reads_back() {
        let f = file("older");
        std::fs::write(&f, include_str!("../tests/fixtures/settings.conf")).unwrap();
        let s = IniSettings::open(f);
        for _ in 0..2 {
            for (key, text) in [
                ("crossfade", "5"),
                ("odd key ü/é", "x\u{1}f"),
                ("options/autoContinue", "false"),
                ("options/columns", "artist,album,duration"),
                ("options/relayUrl", "ws://h:4534/"),
                ("path", "C:\\back\\slash"),
                ("salt", "f00d"),
                ("shuffle", "true"),
                ("sync/hidden", "true"),
                ("tabs", "a\tb\nc"),
                ("theme", "Şık tema ü"),
                ("token", "abc123"),
                ("url", "https://music.example.com"),
                ("user", " ali, veli = x; \"q\" "),
                ("volume", "0.75"),
                ("weird", "@leading at"),
            ] {
                assert_eq!(s.get_string(key), text, "{key}");
            }
            assert!(s.get_bool("shuffle", false) && !s.get_bool("options/autoContinue", true));
            assert_eq!((s.get_i64("crossfade", 0), s.get_f64("volume", 0.0)), (5, 0.75));
            assert!(!s.contains("nothing") && s.get_string("nothing").is_empty());
            s.set("dj", json!(true));
        }
    }

    #[test]
    fn values_are_in_the_file_at_once_and_go_when_removed() {
        let f = file("values");
        let s = IniSettings::open(f.clone());
        s.set("options/autoContinue", json!(false));
        s.set("url", json!("https://music.example.com"));
        s.set("volume", json!(0.75));
        s.set("options/relayUrl", json!(""));
        s.set("user", json!(" ali, veli = x; \"q\" "));
        s.set("volume", json!(0.5));
        assert_eq!(
            text(&f),
            "[options]\nautoContinue=false\nrelayUrl=\n\n[General]\nurl=https://music.example.com\nvolume=0.5\nuser=\" ali, veli = x; \\\"q\\\" \"\n"
        );
        assert_eq!(s.get_string("user"), " ali, veli = x; \"q\" ");
        assert!(s.contains("options/relayUrl"), "empty is not missing");
        s.remove("user");
        assert!(!s.contains("user") && !text(&f).contains("ali"));
    }

    #[test]
    fn any_text_reads_back() {
        let s = IniSettings::open(file("any"));
        for v in ["", " ", "@", "@@x", "@Variant(x)", "\u{1}1f\u{1}", "\0a", "a\\", "\"", "a ; b", "tail \t", "\u{a0}ş\u{a0}", "[x]", "😀%20", "a\r\nb", ";c"] {
            for key in ["k", "s/k", "General/k", "General", "a b/c/d=[é]😀"] {
                s.set(key, json!(v));
                assert_eq!(s.get(key), Some(json!(v)), "{key}");
            }
        }
    }

    // QML's Settings in a theme writes to the same file; a person edits it by hand
    #[test]
    fn what_others_wrote_stays() {
        let f = file("others");
        let s = IniSettings::open(f.clone());
        s.set("volume", json!(50));
        let theirs = "[General]\r\nvolume=50\r\n; mine\r\npos=@Point(1 2)\r\n\r\n[window]\r\nw=1500 ; wide\r\n";
        std::fs::write(&f, theirs).unwrap();
        s.set("volume", json!(60));
        s.set("dj", json!(true));
        assert_eq!(text(&f), "[General]\nvolume=60\n; mine\npos=@Point(1 2)\ndj=true\n\n[window]\nw=1500 ; wide\n");
        assert_eq!((s.get_i64("window/w", 0), s.get("pos")), (1500, None));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_written_over() {
        let f = file("unread");
        std::fs::create_dir(&f).unwrap(); // reading a folder fails, for root too
        IniSettings::open(f.clone()).set("volume", json!(1));
        assert!(f.is_dir());
    }

    #[test]
    fn threads_share_it() {
        let f = file("threads");
        std::thread::scope(|all| {
            for t in 0..8 {
                let s = IniSettings::open(f.clone());
                all.spawn(move || (0..20).for_each(|i| s.set(&format!("t{t}/k{i}"), json!(i))));
            }
        });
        let s = IniSettings::open(f);
        for (t, i) in (0..8).flat_map(|t| (0..20).map(move |i| (t, i))) {
            assert_eq!(s.get_i64(&format!("t{t}/k{i}"), -1), i, "t{t}/k{i}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_and_a_link_stays() {
        use std::os::unix::fs::PermissionsExt;
        let f = file("private");
        let real = f.with_file_name("dotfiles.conf");
        std::fs::write(&real, "[window]\nw=1\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&real, &f).unwrap();
        IniSettings::open(f.clone()).set("token", json!("abc"));
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(std::fs::symlink_metadata(&f).unwrap().is_symlink() && text(&real).contains("token=abc"));
    }
}
