//! A song's waveform from the relay (re-with works it out once on the server): peaks and RMS, 0..1, its colours (as a
//! moodbar's) and the cutoff of its spectrum. Kept on disk as it came.
use crate::disk;
use crate::subsonic::Login;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// About 16000 songs: a whole library of 8000 and its growth fit, so a prefetch does not trim what it just fetched.
const CACHE_BYTES: u64 = 128 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub peaks: Vec<f32>,
    pub rms: Vec<f32>, // each <= its peak
    /// Along the song: the power of its low (under 250 Hz), middle and high (over 2.5 kHz) band, each 0..255 as the
    /// song itself ranges; empty from a relay before colours.
    pub mood: Vec<[u8; 3]>,
    /// Hz where the spectrum falls off a cliff, as a lossy encoder's low-pass or upsampling leaves it; 0: none (or
    /// not known).
    pub cutoff: u32,
}

/// The relay's body: `bins` u16 LE, `bins` peak bytes, `bins` RMS bytes; then (asked for with `v=2`) the colours'
/// count u16 LE, the colours (low, middle, high) and the cutoff u32 LE.
pub fn parse(b: &[u8]) -> Option<Waveform> {
    let bins = u16::from_le_bytes(b.get(..2)?.try_into().ok()?) as usize;
    let levels = 2 + 2 * bins;
    if bins == 0 || b.len() < levels {
        return None;
    }
    let (mood, cutoff) = if b.len() == levels {
        (vec![], 0)
    } else {
        let n = u16::from_le_bytes(b.get(levels..levels + 2)?.try_into().ok()?) as usize;
        let at = levels + 2 + 3 * n;
        if b.len() != at + 4 {
            return None;
        }
        (b[levels + 2..at].as_chunks::<3>().0.to_vec(), u32::from_le_bytes(b[at..].try_into().ok()?))
    };
    let f = |x: &[u8]| x.iter().map(|&v| f32::from(v) / 255.0).collect();
    Some(Waveform { peaks: f(&b[2..2 + bins]), rms: f(&b[2 + bins..levels]), mood, cutoff })
}

/// A moodbar colour to draw: low, middle and high band as red, green and blue, brightened until the strongest is full,
/// so a quiet part keeps its hue and stays visible; None for silence.
pub fn bright([r, g, b]: [u8; 3]) -> Option<[u8; 3]> {
    let top = r.max(g).max(b);
    let up = |v: u8| (u32::from(v) * 255 / u32::from(top)) as u8;
    (top > 0).then(|| [up(r), up(g), up(b)])
}

fn file(dir: &Path, server: &str, id: &str) -> PathBuf {
    dir.join(disk::hashed(&format!("{server}\n{id}")))
}

/// From the disk cache. shortcut: an entry is never asked for again; a song file replaced under the same id keeps its
/// old waveform until the cache drops it.
pub fn cached(dir: &Path, server: &str, id: &str) -> Option<Waveform> {
    let f = file(dir, server, id);
    let w = parse(&std::fs::read(&f).ok()?)?;
    disk::touch(&f);
    Some(w)
}

/// From the relay, into the disk cache.
pub async fn fetch(http: &reqwest::Client, url: url::Url, login: &Login, dir: &Path, id: &str) -> Option<Waveform> {
    let body = crate::relay::get(http, url, login).await?;
    let w = parse(&body)?;
    let _ = std::fs::create_dir_all(dir);
    if disk::write_atomic(&file(dir, &login.server, id), &body).is_ok() {
        disk::trim(dir, CACHE_BYTES, &HashSet::new());
    }
    Some(w)
}

/// A waveform body's name in the relay's manifest: the first 8 bytes of its SHA-256, as 16 hex digits.
pub fn hash(body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(body).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A song's name in the manifest: the hash of its waveform's hash ("" without one), its sound's and its gain's text. As
/// the relay works it out, from what it gave.
pub fn entry_hash(wave_hash: &str, sound: &str, gain: &str) -> String {
    hash(format!("{wave_hash}\n{sound}\n{gain}").as_bytes())
}

/// One song of a relay's `/package` answer.
pub struct Part<'a> {
    pub id: String,
    pub wave: &'a [u8],
    pub sound: String,
    pub gain: String,
}

/// The songs of a `/package` answer: per song `id length` u8, the id, then the waveform body, the sound's and the gain's
/// text, each with a u32 LE length; the answer ends with the SHA-256 of all before it. None: not whole (cut, damaged or
/// not such an answer).
pub fn open_package(b: &[u8]) -> Option<Vec<Part<'_>>> {
    use sha2::{Digest, Sha256};
    let (mut rest, digest) = b.split_at(b.len().checked_sub(32)?);
    if Sha256::digest(rest).as_slice() != digest {
        return None;
    }
    let mut out = vec![];
    while let Some(&n) = rest.first() {
        let id = std::str::from_utf8(rest.get(1..1 + n as usize)?).ok()?.to_string();
        rest = &rest[1 + n as usize..];
        let mut parts = [&[][..]; 3];
        for part in &mut parts {
            let len = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
            *part = rest.get(4..4 + len)?;
            rest = &rest[4 + len..];
        }
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
        out.push(Part { id, wave: parts[0], sound: text(parts[1])?, gain: text(parts[2])? });
    }
    Some(out)
}

/// A song's sound and gain as the relay gave them (JSON text, "": none), checked against the manifest.
pub struct Record {
    pub id: String,
    pub sound: String,
    pub gain: String,
}

/// What a sync brought.
pub struct Package {
    /// The manifest's etag.
    pub etag: String,
    /// The hash of every song this login now holds whole (the waveform is on disk), as the manifest says.
    pub have: HashMap<String, String>,
    /// The songs the manifest no longer lists.
    pub removed: Vec<String>,
    /// What came this time, each checked.
    pub records: Vec<Record>,
    /// Everything the manifest lists is held.
    pub complete: bool,
}

/// This login's songs brought up to the relay's: `manifest` (`POST /manifest`) says which songs it has, each with the
/// hash of what it gives; the songs this disk has not synced, or holds in another version (`have`: hash by id, as the
/// last sync left it), come from `package` (`POST /package`) 500 a request, each answer and each song checked against its
/// hash. Waveforms go to the disk cache, sounds and gains to the caller; songs the manifest no longer lists lose their
/// waveform. `etag` is the last complete sync's: while it is the manifest's, one small request does it. None: no such
/// relay (or down). shortcut: `have` says what was synced, not which waveform files the cache still holds (it drops the
/// least recently used past its cap): a waveform it lost comes again per song as it plays, and one that went bad is
/// found when its hash is not what the manifest says, not by reading every file.
pub async fn sync(
    http: &reqwest::Client,
    manifest: url::Url,
    package: url::Url,
    login: &Login,
    dir: &Path,
    etag: &str,
    have: &HashMap<String, String>,
) -> Option<Package> {
    let ask = serde_json::json!({"etag": etag, "v": 2}).to_string().into_bytes(); // v: the waveforms with their colours
    let v = serde_json::from_slice::<serde_json::Value>(&crate::relay::post(http, manifest, login, ask).await?).ok()?;
    let new_etag = v["etag"].as_str().unwrap_or_default().to_string();
    let colours = v["v"].as_u64() == Some(2); // the relay gives the colours: ask the package for them too
    let wanted: HashMap<String, String> = match v["songs"].as_object() {
        Some(m) => m.iter().filter_map(|(id, h)| Some((id.clone(), h.as_str()?.to_string()))).collect(),
        None if !new_etag.is_empty() && new_etag == etag => have.clone(), // unchanged: what we hold is the manifest
        None => return None,
    };
    let _ = std::fs::create_dir_all(dir);
    let removed: Vec<String> = have.keys().filter(|id| !wanted.contains_key(*id)).cloned().collect();
    for id in &removed {
        let _ = std::fs::remove_file(file(dir, &login.server, id));
    }
    let (mut held, mut need) = (HashMap::new(), vec![]);
    for (id, h) in &wanted {
        if have.get(id) == Some(h) {
            held.insert(id.clone(), h.clone());
        } else {
            need.push(id.clone());
        }
    }
    let mut records = vec![];
    for chunk in need.chunks(500) {
        let body = serde_json::to_vec(chunk).unwrap_or_default();
        let mut url = package.clone();
        if colours {
            url.set_query(Some("v=2"));
        }
        let Some(answer) = crate::relay::post(http, url, login, body).await else { break };
        let Some(parts) = open_package(&answer) else { break };
        for p in parts {
            let wave_hash = if p.wave.is_empty() { String::new() } else { hash(p.wave) };
            let h = entry_hash(&wave_hash, &p.sound, &p.gain);
            // only what was asked for, whole, and as the manifest says
            let ok = chunk.contains(&p.id) && wanted.get(&p.id) == Some(&h) && (p.wave.is_empty() || parse(p.wave).is_some());
            let f = file(dir, &login.server, &p.id);
            // a song without a waveform now loses an older one; whole is what the manifest says, not what the cache keeps
            let stored = ok && if p.wave.is_empty() { std::fs::remove_file(&f).is_ok() || !f.exists() } else { disk::write_atomic(&f, p.wave).is_ok() };
            if stored {
                held.insert(p.id.clone(), h);
                records.push(Record { id: p.id, sound: p.sound, gain: p.gain });
            }
        }
    }
    disk::trim(dir, CACHE_BYTES, &HashSet::new());
    let complete = held.len() == wanted.len();
    Some(Package { etag: new_etag, have: held, removed, records, complete })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(v: u8) -> Vec<u8> {
        let mut b = 1u16.to_le_bytes().to_vec();
        b.extend([v, v / 2]);
        b
    }

    /// What a relay's `/package` gives: the songs (id, waveform, sound text, gain text) and the SHA-256 at the end.
    fn pack(songs: &[(&str, &[u8], &str, &str)]) -> Vec<u8> {
        use sha2::{Digest, Sha256};
        let mut out = vec![];
        for (id, wave, sound, gain) in songs {
            out.push(id.len() as u8);
            out.extend_from_slice(id.as_bytes());
            for part in [*wave, sound.as_bytes(), gain.as_bytes()] {
                out.extend_from_slice(&(part.len() as u32).to_le_bytes());
                out.extend_from_slice(part);
            }
        }
        let digest = Sha256::digest(&out);
        out.extend_from_slice(&digest);
        out
    }

    /// The manifest's hash of a song with this waveform, sound and gain.
    fn named(wave: &[u8], sound: &str, gain: &str) -> String {
        entry_hash(&if wave.is_empty() { String::new() } else { hash(wave) }, sound, gain)
    }

    #[test]
    fn hashes_match_the_relay() {
        // the relay's test holds the same value
        assert_eq!(entry_hash("0011223344556677", "[120.5,8]", "[-6.5,null]"), "65d63329a1868120");
    }

    #[test]
    fn open_package_cases() {
        let b = pack(&[("a", &[1, 2], "[1]", ""), ("bc", &[], "", "[2,null]")]);
        let parts = open_package(&b).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!((parts[0].id.as_str(), parts[0].wave, parts[0].sound.as_str(), parts[0].gain.as_str()), ("a", &[1u8, 2][..], "[1]", ""));
        assert_eq!((parts[1].id.as_str(), parts[1].wave.len(), parts[1].gain.as_str()), ("bc", 0, "[2,null]"));
        assert!(open_package(&pack(&[])).unwrap().is_empty());
        let mut bad = b.clone();
        bad[3] ^= 1;
        assert!(open_package(&bad).is_none(), "damaged");
        assert!(open_package(&b[..b.len() - 1]).is_none(), "cut");
        assert!(open_package(&[]).is_none());
    }

    /// A relay's `/manifest` and `/package`: the manifest answer and package it gives, and the manifest requests it saw.
    async fn relay(manifest: String, package: Vec<u8>) -> (url::Url, url::Url, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use axum::{Router, routing::post};
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let s = seen.clone();
        let app = Router::new()
            .route("/manifest", post(move |b: String| async move {
                s.lock().unwrap().push(b);
                manifest
            }))
            .route("/package", post(move || async move { package }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let u = |p: &str| url::Url::parse(&format!("http://127.0.0.1:{port}/{p}")).unwrap();
        (u("manifest"), u("package"), seen)
    }

    fn login() -> Login {
        Login { server: "http://relay".into(), user: "u".into(), salt: "s".into(), token: "t".into() }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("re-la-sync-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[tokio::test]
    async fn sync_takes_what_the_manifest_says_and_only_that() {
        let (dir, login) = (tmp("a"), login());
        let (a, b) = (song(10), song(20));
        let manifest = serde_json::json!({"etag": "e1", "songs": {
            "a": named(&a, "[1]", "[-3,null]"), "b": named(&b, "", ""), "d": named(&[], "[2]", "")}})
        .to_string();
        // b comes in another version than the manifest's; c was not asked for; d has no waveform
        let package = pack(&[("a", &a, "[1]", "[-3,null]"), ("b", &song(21), "", ""), ("c", &song(5), "", ""), ("d", &[], "[2]", "")]);
        let (m, p, seen) = relay(manifest, package).await;
        let got = sync(&reqwest::Client::new(), m, p, &login, &dir, "", &HashMap::new()).await.unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), [r#"{"etag":"","v":2}"#]);
        assert_eq!(cached(&dir, &login.server, "a").unwrap().peaks.len(), 1);
        assert!(cached(&dir, &login.server, "b").is_none() && cached(&dir, &login.server, "c").is_none());
        let mut ids: Vec<_> = got.records.iter().map(|r| r.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["a", "d"]);
        assert_eq!(got.records.iter().find(|r| r.id == "a").unwrap().gain, "[-3,null]");
        assert!(!got.complete, "b did not come as the manifest says");
        // d has no waveform and is held as it is: not asked for again; a that lost its waveform loses the old file
        assert!(got.have.contains_key("d"));
        let manifest = serde_json::json!({"etag": "e2", "songs": {"a": named(&[], "[1]", ""), "d": named(&[], "[2]", "")}}).to_string();
        let (m, p, _) = relay(manifest, pack(&[("a", &[], "[1]", "")])).await;
        let next = sync(&reqwest::Client::new(), m, p, &login, &dir, "e1", &got.have).await.unwrap();
        assert!(next.complete && next.records.len() == 1 && next.have.len() == 2);
        assert!(cached(&dir, &login.server, "a").is_none(), "its old waveform is gone");
    }

    // a song listed without a hash (its sound was lost) comes again, or is removed when the manifest has it no more
    #[tokio::test]
    async fn sync_songs_without_a_hash_are_fetched_or_removed() {
        let (dir, login) = (tmp("nohash"), login());
        let a = song(10);
        let manifest = serde_json::json!({"etag": "e2", "songs": {"a": named(&a, "[1]", "")}}).to_string();
        let (m, p, _) = relay(manifest, pack(&[("a", &a, "[1]", "")])).await;
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(file(&dir, &login.server, "gone"), song(20)).unwrap();
        let have = [("a", ""), ("gone", "")].into_iter().map(|(i, h)| (i.to_string(), h.to_string())).collect();
        let got = sync(&reqwest::Client::new(), m, p, &login, &dir, "", &have).await.unwrap();
        assert!(got.complete && got.records.len() == 1);
        assert_eq!(got.removed, ["gone"]);
        assert!(cached(&dir, &login.server, "gone").is_none());
    }

    #[tokio::test]
    async fn sync_unchanged_asks_little_and_drops_gone_songs() {
        let (dir, login) = (tmp("b"), login());
        let (a, b) = (song(10), song(20));
        let manifest = serde_json::json!({"etag": "e1", "songs": {"a": named(&a, "", ""), "b": named(&b, "", "")}}).to_string();
        let (m, p, _) = relay(manifest, pack(&[("a", &a, "", ""), ("b", &b, "", "")])).await;
        let first = sync(&reqwest::Client::new(), m, p, &login, &dir, "", &HashMap::new()).await.unwrap();
        assert!(first.complete && first.etag == "e1" && first.have.len() == 2);
        // unchanged: only the etag comes back; a file the cache dropped is not a change (it comes per song, as it plays)
        std::fs::remove_file(file(&dir, &login.server, "b")).unwrap();
        let (m, p, seen) = relay(r#"{"etag":"e1"}"#.into(), pack(&[("b", &b, "", "")])).await;
        let again = sync(&reqwest::Client::new(), m, p, &login, &dir, "e1", &first.have).await.unwrap();
        assert_eq!(seen.lock().unwrap().as_slice(), [r#"{"etag":"e1","v":2}"#]);
        assert!(again.complete && again.records.is_empty() && again.have.len() == 2);
        // a new manifest without a: its file goes; b, the same, is not asked for again
        let manifest = serde_json::json!({"etag": "e2", "songs": {"b": named(&b, "", "")}}).to_string();
        let (m, p, _) = relay(manifest, pack(&[])).await;
        let last = sync(&reqwest::Client::new(), m, p, &login, &dir, "e1", &again.have).await.unwrap();
        assert_eq!(last.removed, ["a"]);
        assert!(cached(&dir, &login.server, "a").is_none() && last.records.is_empty() && last.have.len() == 1);
        // no relay, or an unchanged answer to an etag it was not asked: no package
        let dead = url::Url::parse("http://127.0.0.1:9/manifest").unwrap();
        assert!(sync(&reqwest::Client::new(), dead.clone(), dead, &login, &dir, "e2", &last.have).await.is_none());
        let (m, p, _) = relay(r#"{"etag":"e9"}"#.into(), pack(&[])).await;
        assert!(sync(&reqwest::Client::new(), m, p, &login, &dir, "e2", &last.have).await.is_none());
    }

    #[test]
    fn bright_keeps_the_hue_at_full_brightness() {
        assert_eq!(bright([0, 0, 0]), None);
        assert_eq!(bright([100, 50, 0]), Some([255, 127, 0]));
        assert_eq!(bright([255, 255, 255]), Some([255, 255, 255]));
    }

    #[test]
    fn parse_cases() {
        let mut b = 2u16.to_le_bytes().to_vec();
        b.extend([255, 0, 51, 0]);
        assert_eq!(parse(&b), Some(Waveform { peaks: vec![1.0, 0.0], rms: vec![0.2, 0.0], mood: vec![], cutoff: 0 }));
        assert_eq!(parse(&b[..5]), None);
        let mut c = b.clone();
        c.extend(1u16.to_le_bytes());
        c.extend([10, 20, 30]);
        c.extend(16_100u32.to_le_bytes());
        assert_eq!(parse(&c), Some(Waveform { peaks: vec![1.0, 0.0], rms: vec![0.2, 0.0], mood: vec![[10, 20, 30]], cutoff: 16_100 }));
        assert_eq!(parse(&c[..c.len() - 1]), None, "cut");
        c.push(0);
        assert_eq!(parse(&c), None, "too long");
        assert_eq!(parse(&[0, 0]), None);
        assert_eq!(parse(&[]), None);
    }
}
