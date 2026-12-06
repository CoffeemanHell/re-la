//! `<dir>/<id>.wf`: a song's levels and the key (size, suffix) they were made from; `<dir>/<id>.snd`: its sound
//! (tempo, key, energy), one line of text with the key and the analysis version; `<dir>/<id>.lu`: its loudness, the
//! same way. Written to a temp file and renamed, so a crash never leaves half a file.
use super::loudness::{self, Loudness};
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

/// A waveform body's name in the manifest: the first 8 bytes of its SHA-256, as 16 hex digits. The apps check what they
/// download against it.
pub fn hash(body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(body).iter().take(8).map(|b| format!("{b:02x}")).collect()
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

/// A `.lu` line: `version size suffix peak i:count…`; None when broken or of another version.
fn parse_loud(line: &str) -> Option<(Key, Loudness)> {
    let mut f = line.split_whitespace();
    if f.next()?.parse::<u8>().ok()? != loudness::VERSION {
        return None;
    }
    let key = Key { size: f.next()?.parse().ok()?, suffix: f.next()?.to_string() };
    Some((key, Loudness::from_text(f)?))
}

/// The folder of `.wf`, `.snd` and `.lu` files, with every waveform's key, every sound and every song's own gain in
/// memory (not the loudness histograms: an album's are read from disk when its gain is first asked for).
pub struct Store {
    dir: PathBuf,
    keys: HashMap<String, Key>,
    sounds: HashMap<String, (Key, Sound)>,
    /// The key the loudness was made from and the song's own gain (None: nothing to measure).
    louds: HashMap<String, (Key, Option<f32>)>,
    /// song -> album and album -> songs, from the last song list.
    album_of: HashMap<String, String>,
    members: HashMap<String, Vec<String>>,
    /// Albums whose gain was worked out (None: a song of it has no loudness yet, or nothing to measure).
    album_gains: HashMap<String, Option<f32>>,
    /// Each waveform body's `hash`, worked out when first asked for and dropped when the song's levels change.
    hashes: HashMap<String, String>,
}

impl Store {
    /// Makes the folder (and `.work/`), empties `.work/`, drops half-written files and reads every key.
    pub fn open(dir: PathBuf) -> io::Result<Store> {
        let work = dir.join(".work");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work)?;
        let (mut keys, mut sounds, mut louds) = (HashMap::new(), HashMap::new(), HashMap::new());
        for e in std::fs::read_dir(&dir)? {
            let path = e?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            if name.ends_with(".wf.tmp") || name.ends_with(".snd.tmp") || name.ends_with(".lu.tmp") {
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
            } else if let Some(id) = name.strip_suffix(".lu")
                && safe_id(id)
            {
                match std::fs::read_to_string(&path).ok().as_deref().and_then(parse_loud) {
                    Some((k, l)) => {
                        louds.insert(id.to_string(), (k, Loudness::gain([&l]).map(|g| g as f32)));
                    }
                    None => {
                        let _ = std::fs::remove_file(&path); // broken or an older measurement: made again
                    }
                }
            }
        }
        let (album_of, members, album_gains) = Default::default();
        Ok(Store { dir, keys, sounds, louds, album_of, members, album_gains, hashes: HashMap::new() })
    }

    pub fn work_dir(&self) -> PathBuf {
        self.dir.join(".work")
    }

    pub fn key(&self, id: &str) -> Option<&Key> {
        self.keys.get(id)
    }

    /// Every song with a waveform, a sound or a loudness.
    pub fn ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.keys.keys().chain(self.sounds.keys()).chain(self.louds.keys()).cloned().collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// (waveforms, sounds, sounds with nothing to hear, loudness measurements)
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        (self.keys.len(), self.sounds.len(), self.sounds.values().filter(|(_, s)| s.energy < 0.0).count(), self.louds.len())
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

    /// The song's loudness was made from a file with this key (by this measurement).
    pub fn loud_current(&self, id: &str, key: &Key) -> bool {
        self.louds.get(id).is_some_and(|(k, _)| k.size == key.size && k.suffix == clean_suffix(&key.suffix))
    }

    /// Forgets the song's loudness (made from a file that has changed since).
    pub fn forget_loud(&mut self, id: &str) {
        if self.louds.remove(id).is_some()
            && let Some(p) = self.path(id)
        {
            let _ = std::fs::remove_file(p.with_extension("lu"));
        }
        self.album_changed(id);
    }

    pub fn save_loud(&mut self, id: &str, key: &Key, l: &Loudness) -> io::Result<()> {
        let path = self.path(id).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "unsafe id"))?.with_extension("lu");
        let suffix = clean_suffix(&key.suffix);
        let tmp = path.with_extension("lu.tmp");
        std::fs::write(&tmp, format!("{} {} {suffix} {}\n", loudness::VERSION, key.size, l.to_text()))?;
        std::fs::rename(&tmp, &path)?;
        self.louds.insert(id.to_string(), (Key { size: key.size, suffix }, Loudness::gain([l]).map(|g| g as f32)));
        self.album_changed(id);
        Ok(())
    }

    fn album_changed(&mut self, id: &str) {
        if let Some(a) = self.album_of.get(id) {
            self.album_gains.remove(a);
        }
    }

    /// Which album each song is on, from a whole song list (songs without an album are albums of their own).
    pub fn set_albums<'a>(&mut self, songs: impl IntoIterator<Item = (&'a str, &'a str)>) {
        self.album_of.clear();
        self.members.clear();
        self.album_gains.clear();
        for (id, album) in songs.into_iter().filter(|(_, a)| !a.is_empty()) {
            self.album_of.insert(id.to_string(), album.to_string());
            self.members.entry(album.to_string()).or_default().push(id.to_string());
        }
    }

    /// (the song's own gain, its album's gain) in dB; None when it has no loudness to go by. A measured song too
    /// short or quiet for its own (an interlude) plays at 0 dB alone, and with its album's gain among the album.
    pub fn gains(&mut self, id: &str) -> Option<(f32, Option<f32>)> {
        let own = self.louds.get(id)?.1;
        let album = match self.album_of.get(id) {
            Some(a) if self.members.get(a).is_some_and(|m| m.len() > 1) => {
                let a = a.clone();
                match self.album_gains.get(&a) {
                    Some(g) => *g,
                    None => {
                        let g = self.album_gain(&a);
                        self.album_gains.insert(a, g);
                        g
                    }
                }
            }
            _ => None,
        };
        if own.is_none() && album.is_none() {
            return None;
        }
        Some((own.unwrap_or(0.0), album))
    }

    /// Every song of the album measured, their blocks gated together; None if one is missing.
    fn album_gain(&self, album: &str) -> Option<f32> {
        let mut all = vec![];
        for id in self.members.get(album)? {
            self.louds.get(id)?;
            let line = std::fs::read_to_string(self.path(id)?.with_extension("lu")).ok()?;
            all.push(parse_loud(&line)?.1);
        }
        Loudness::gain(&all).map(|g| g as f32)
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
        self.hashes.remove(id);
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        if let Some(p) = self.path(id) {
            let _ = std::fs::remove_file(p.with_extension("snd"));
            let _ = std::fs::remove_file(p.with_extension("lu"));
            let _ = std::fs::remove_file(p);
        }
        self.keys.remove(id);
        self.hashes.remove(id);
        self.sounds.remove(id);
        self.louds.remove(id);
        self.album_changed(id);
    }

    /// The `hash` of the body `/waveform/{id}` gives; None without a whole waveform.
    pub fn wave_hash(&mut self, id: &str) -> Option<String> {
        if let Some(h) = self.hashes.get(id) {
            return Some(h.clone());
        }
        let h = hash(body(&self.read(id)?)?);
        self.hashes.insert(id.to_string(), h.clone());
        Some(h)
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
    fn wave_hash_follows_the_levels() {
        let dir = std::env::temp_dir().join(format!("re-with-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = Store::open(dir).unwrap();
        let key = Key { size: 1, suffix: "mp3".into() };
        assert_eq!(st.wave_hash("a"), None);
        st.save("a", &key, &levels(10)).unwrap();
        let first = st.wave_hash("a").unwrap();
        assert_eq!(first.len(), 16);
        assert_eq!(st.wave_hash("a").as_deref(), Some(first.as_str()));
        st.save("a", &key, &levels(20)).unwrap();
        assert_ne!(st.wave_hash("a").unwrap(), first, "new levels, new hash");
        st.remove("a");
        assert_eq!(st.wave_hash("a"), None);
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
    fn loudness_and_album_gains() {
        let dir = std::env::temp_dir().join(format!("rwf-lu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(dir.clone()).unwrap();
        let at = |lufs: f64, peak: f32| {
            let mut hist = vec![0; loudness::HIST];
            hist[((lufs + 70.0) * 10.0) as usize] = 100;
            Loudness { hist, peak }
        };
        s.save_loud("a", &key(1), &at(-10.0, 0.5)).unwrap();
        s.set_albums([("a", "x"), ("b", "x"), ("c", "")]);
        assert_eq!(s.gains("a").map(|g| g.1), Some(None), "b is not measured yet: no album gain");
        s.save_loud("b", &key(2), &at(-30.0, 0.1)).unwrap();
        let s = &mut Store::open(dir.clone()).unwrap(); // from disk
        s.set_albums([("a", "x"), ("b", "x"), ("c", "")]);
        assert!(s.loud_current("a", &key(1)) && !s.loud_current("a", &key(9)));
        let (own, album) = s.gains("b").unwrap();
        assert!((own - 12.0).abs() < 0.1, "{own}");
        // the album reads as the loud song (the quiet one is gated out): -8 dB for both
        assert!((album.unwrap() + 8.0).abs() < 0.1, "{album:?}");
        assert_eq!(s.gains("a").unwrap().1, album);
        // an interlude with no loudness of its own: 0 dB alone, the album's gain among the album
        s.save_loud("i", &key(3), &Loudness { hist: vec![], peak: 0.3 }).unwrap();
        s.set_albums([("a", "x"), ("b", "x"), ("i", "x"), ("c", "")]);
        let (own, with) = s.gains("i").unwrap();
        assert!(own == 0.0 && (with.unwrap() - album.unwrap()).abs() < 0.01, "{own} {with:?}");
        s.forget_loud("a");
        assert!(s.gains("a").is_none() && s.gains("b").unwrap().1.is_none() && !dir.join("a.lu").exists());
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
