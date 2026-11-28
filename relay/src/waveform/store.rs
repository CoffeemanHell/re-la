//! `<dir>/<id>.wf`: a song's levels and the key (size, suffix) they were made from; `<dir>/<id>.snd`: its sound
//! (tempo, key, energy), one line of text with the key and the analysis version. Written to a temp file and
//! renamed, so a crash never leaves half a file.
use super::sound::{self, Sound};
use super::{BINS, Levels};
use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

const MAGIC: &[u8; 4] = b"RWF1";

/// What a song's file looked like when its levels were made: a new size or type means a new file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub size: u64,
    pub suffix: String,
}

/// Ids become file names: letters, digits, `_` and `-` only.
pub fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn encode(key: &Key, l: &Levels) -> Vec<u8> {
    let suffix = &key.suffix.as_bytes()[..key.suffix.len().min(255)];
    let mut b = Vec::with_capacity(16 + suffix.len() + 2 * l.peaks.len());
    b.extend_from_slice(MAGIC);
    b.extend_from_slice(&key.size.to_le_bytes());
    b.push(suffix.len() as u8);
    b.extend_from_slice(suffix);
    b.extend_from_slice(&(l.peaks.len() as u16).to_le_bytes());
    b.extend_from_slice(&l.peaks);
    b.extend_from_slice(&l.rms);
    b
}

/// The key and where the body (`bins` u16 LE, peaks, RMS) starts.
fn header(b: &[u8]) -> Option<(Key, usize)> {
    if b.get(..4)? != MAGIC {
        return None;
    }
    let size = u64::from_le_bytes(b.get(4..12)?.try_into().ok()?);
    let len = *b.get(12)? as usize;
    let suffix = String::from_utf8(b.get(13..13 + len)?.to_vec()).ok()?;
    Some((Key { size, suffix }, 13 + len))
}

/// The part the clients get, checked to be whole.
pub fn body(b: &[u8]) -> Option<&[u8]> {
    let (_, at) = header(b)?;
    let body = b.get(at..)?;
    let bins = u16::from_le_bytes(body.get(..2)?.try_into().ok()?) as usize;
    (bins > 0 && body.len() == 2 + 2 * bins).then_some(body)
}

pub fn decode(b: &[u8]) -> Option<(Key, Levels)> {
    let (key, _) = header(b)?;
    let body = body(b)?;
    let bins = (body.len() - 2) / 2;
    Some((key, Levels { peaks: body[2..2 + bins].to_vec(), rms: body[2 + bins..].to_vec() }))
}

/// A file's key from its first bytes, if the file is as long as its header says (a cut file is made again).
fn peek(path: &std::path::Path) -> Option<Key> {
    use std::io::Read;
    let f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut b = Vec::with_capacity(4 + 8 + 1 + 255 + 2);
    f.take(4 + 8 + 1 + 255 + 2).read_to_end(&mut b).ok()?;
    let (key, at) = header(&b)?;
    let bins = u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as u64;
    (bins > 0 && len == at as u64 + 2 + 2 * bins).then_some(key)
}

/// A `.snd` line: `version size suffix bpm key energy intro outro lufs steady print…`; None when broken or of another
/// version.
fn parse_sound(line: &str) -> Option<(Key, Sound)> {
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() != 10 + sound::PRINT || f[0].parse::<u8>().ok()? != sound::VERSION {
        return None;
    }
    let n = |i: usize| f[i].parse::<f32>().ok().filter(|v| v.is_finite());
    let key = Key { size: f[1].parse().ok()?, suffix: f[2].to_string() };
    let mut print = [0f32; sound::PRINT];
    for (i, p) in print.iter_mut().enumerate() {
        *p = n(10 + i)?;
    }
    Some((key, Sound { bpm: n(3)?, key: f[4].parse().ok()?, energy: n(5)?, intro: n(6)?, outro: n(7)?, lufs: n(8)?, steady: n(9)?, print }))
}

/// A suffix as a `.snd` line keeps it: one word.
fn clean_suffix(s: &str) -> String {
    let c: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if c.is_empty() { "-".into() } else { c }
}

/// The folder of `.wf` and `.snd` files, with every waveform's key and every sound in memory.
pub struct Store {
    dir: PathBuf,
    keys: HashMap<String, Key>,
    sounds: HashMap<String, (Key, Sound)>,
}

impl Store {
    /// Makes the folder (and `.work/`), empties `.work/`, drops half-written files and reads every key.
    pub fn open(dir: PathBuf) -> io::Result<Store> {
        let work = dir.join(".work");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work)?;
        let (mut keys, mut sounds) = (HashMap::new(), HashMap::new());
        for e in std::fs::read_dir(&dir)? {
            let path = e?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            if name.ends_with(".wf.tmp") || name.ends_with(".snd.tmp") {
                let _ = std::fs::remove_file(&path);
            } else if let Some(id) = name.strip_suffix(".wf")
                && safe_id(id)
                && let Some(key) = peek(&path)
            {
                keys.insert(id.to_string(), key);
            } else if let Some(id) = name.strip_suffix(".snd")
                && safe_id(id)
            {
                match std::fs::read_to_string(&path).ok().as_deref().and_then(parse_sound) {
                    Some(s) => {
                        sounds.insert(id.to_string(), s);
                    }
                    None => {
                        let _ = std::fs::remove_file(&path); // broken or an older analysis: made again
                    }
                }
            }
        }
        Ok(Store { dir, keys, sounds })
    }

    pub fn work_dir(&self) -> PathBuf {
        self.dir.join(".work")
    }

    pub fn key(&self, id: &str) -> Option<&Key> {
        self.keys.get(id)
    }

    /// Every song with a waveform or a sound.
    pub fn ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.keys.keys().chain(self.sounds.keys()).cloned().collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// (waveforms, sounds, sounds with nothing to hear)
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.keys.len(), self.sounds.len(), self.sounds.values().filter(|(_, s)| s.energy < 0.0).count())
    }

    /// The key the song's sound was made from.
    pub fn sound_key(&self, id: &str) -> Option<&Key> {
        self.sounds.get(id).map(|(k, _)| k)
    }

    /// The song's sound was made from a file with this key (by this analysis: older ones are not loaded).
    pub fn sound_current(&self, id: &str, key: &Key) -> bool {
        self.sound_key(id).is_some_and(|k| k.size == key.size && k.suffix == clean_suffix(&key.suffix))
    }

    pub fn sound(&self, id: &str) -> Option<Sound> {
        self.sounds.get(id).map(|(_, s)| *s)
    }

    /// Forgets the song's sound (made from a file that has changed since), so it is not served for the new one.
    pub fn forget_sound(&mut self, id: &str) {
        if self.sounds.remove(id).is_some()
            && let Some(p) = self.path(id)
        {
            let _ = std::fs::remove_file(p.with_extension("snd"));
        }
    }

    pub fn save_sound(&mut self, id: &str, key: &Key, s: &Sound) -> io::Result<()> {
        let path = self.path(id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unsafe id"))?.with_extension("snd");
        let suffix = clean_suffix(&key.suffix);
        let print: Vec<String> = s.print.iter().map(f32::to_string).collect();
        let line = format!("{} {} {suffix} {} {} {} {} {} {} {} {}\n", sound::VERSION, key.size, s.bpm, s.key, s.energy, s.intro, s.outro, s.lufs, s.steady, print.join(" "));
        let tmp = path.with_extension("snd.tmp");
        std::fs::write(&tmp, line)?;
        std::fs::rename(&tmp, &path)?;
        self.sounds.insert(id.to_string(), (Key { size: key.size, suffix }, *s));
        Ok(())
    }

    fn path(&self, id: &str) -> Option<PathBuf> {
        safe_id(id).then(|| self.dir.join(format!("{id}.wf")))
    }

    pub fn save(&mut self, id: &str, key: &Key, l: &Levels) -> io::Result<()> {
        let path = self.path(id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unsafe id"))?;
        debug_assert_eq!(l.peaks.len(), BINS);
        let tmp = path.with_extension("wf.tmp");
        std::fs::write(&tmp, encode(key, l))?;
        std::fs::rename(&tmp, &path)?;
        self.keys.insert(id.to_string(), key.clone());
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(p) = self.path(id) {
            let _ = std::fs::remove_file(p.with_extension("snd"));
            let _ = std::fs::remove_file(p);
        }
        self.keys.remove(id);
        self.sounds.remove(id);
    }

    pub fn read(&self, id: &str) -> Option<Vec<u8>> {
        self.keys.contains_key(id).then(|| std::fs::read(self.path(id)?).ok()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::waveform::{BINS, Levels};

    fn levels(v: u8) -> Levels {
        Levels { peaks: vec![v; BINS], rms: vec![v / 2; BINS] }
    }

    fn key(size: u64) -> Key {
        Key { size, suffix: "flac".into() }
    }

    #[test]
    fn encode_decode_round_trip() {
        let b = encode(&key(42), &levels(200));
        let (k, l) = decode(&b).unwrap();
        assert_eq!(k, key(42));
        assert_eq!(l.peaks, levels(200).peaks);
        assert_eq!(l.rms, levels(200).rms);
        let body = body(&b).unwrap();
        assert_eq!(body.len(), 2 + 2 * BINS);
        assert_eq!(u16::from_le_bytes([body[0], body[1]]) as usize, BINS);
    }

    #[test]
    fn decode_rejects_bad_magic_and_short() {
        let mut b = encode(&key(1), &levels(1));
        assert!(decode(&b[..b.len() - 1]).is_none());
        assert!(decode(&[]).is_none());
        b[0] = b'X';
        assert!(decode(&b).is_none());
        assert!(body(&b).is_none());
    }

    #[test]
    fn a_cut_file_is_not_kept() {
        let dir = std::env::temp_dir().join(format!("rwf-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone()).unwrap();
        s.save("a", &key(1), &levels(10)).unwrap();
        let full = std::fs::read(dir.join("a.wf")).unwrap();
        std::fs::write(dir.join("a.wf"), &full[..full.len() - 100]).unwrap(); // power cut: header whole, body short
        let s = Store::open(dir.clone()).unwrap();
        assert_eq!(s.key("a"), None, "a cut file must be made again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sounds_round_trip_and_versions() {
        let dir = std::env::temp_dir().join(format!("rwf-snd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone()).unwrap();
        let mut print = [0.5f32; sound::PRINT];
        print[3] = -2.25;
        let snd = Sound { bpm: 123.4, key: 20, energy: 0.61, intro: 0.3, outro: 0.7, lufs: -9.2, steady: 0.75, print };
        s.save_sound("a", &key(5), &snd).unwrap();
        std::fs::write(dir.join("old.snd"), "0 1 flac 120 1 0.5 0.5 0.5 -9\n").unwrap(); // another version
        std::fs::write(dir.join("bad.snd"), "garbage").unwrap();
        let mut s = Store::open(dir.clone()).unwrap();
        assert_eq!((s.sound("a"), s.sound_key("a")), (Some(snd), Some(&key(5))));
        assert!(s.sound_current("a", &key(5)) && !s.sound_current("a", &key(6)));
        assert!(s.sound("old").is_none() && !dir.join("old.snd").exists() && !dir.join("bad.snd").exists());
        assert_eq!(s.ids(), ["a"]);
        s.remove("a");
        assert!(s.sound("a").is_none() && !dir.join("a.snd").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_id_cases() {
        assert!(safe_id("a1_B-2"));
        for bad in ["", "../x", "a/b", "a.b", "a b"] {
            assert!(!safe_id(bad), "{bad}");
        }
    }

    #[test]
    fn store_reopens_and_cleans() {
        let dir = std::env::temp_dir().join(format!("rwf-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone()).unwrap();
        s.save("a", &key(1), &levels(10)).unwrap();
        s.save("b", &key(2), &levels(20)).unwrap();
        std::fs::write(dir.join("x.wf.tmp"), b"half").unwrap();
        std::fs::write(s.work_dir().join("junk"), b"song").unwrap();
        drop(s);
        let s = Store::open(dir.clone()).unwrap();
        assert_eq!(s.key("a"), Some(&key(1)));
        assert_eq!(s.key("b"), Some(&key(2)));
        let mut ids = s.ids();
        ids.sort();
        assert_eq!(ids, ["a", "b"]);
        assert!(!dir.join("x.wf.tmp").exists());
        assert!(!s.work_dir().join("junk").exists());
        assert_eq!(decode(&s.read("a").unwrap()).unwrap().1.peaks[0], 10);
        let mut s = s;
        s.remove("a");
        assert!(s.key("a").is_none() && !dir.join("a.wf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
