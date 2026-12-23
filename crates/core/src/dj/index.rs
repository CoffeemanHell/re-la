//! The whole library in a compact form, on disk: what the DJ scores songs by. Names live once in a word table; songs
//! hold their numbers (0 = none). No titles or covers: a picked song is fetched whole with getSong.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use unicode_script::{Script, UnicodeScript};

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// Best-effort language of a song from its own tags, and whether the clue is strong. Strong: Turkish-only letters or a
/// Turkish genre tag ("tr"), Turkish letters or a non-Latin script (its name: "Cyrillic", "Arabic", ...). Weak:
/// letters only a few languages use (German ä/ß, Spanish ñ, Portuguese ã/õ, French é/è/ê/œ), since an English band
/// names songs "Rêverie" or "Sœur angelique" too, and common words of Turkish or English in the title or album. ("", false) when there is no clue.
/// shortcut: letters and a short word list; an artist's songs vote together (Index::lang), which covers most titles. A
/// language detector when the DJ mixes languages it should keep apart.
pub fn guess_language(song: &Value) -> (String, bool) {
    let names = song["genres"].as_array().into_iter().flatten().map(|g| text(&g["name"]));
    let genre = std::iter::once(text(&song["genre"])).chain(names).collect::<Vec<_>>().join(" ").to_lowercase();
    if genre.contains("türk") || genre.contains("turk") || genre.contains("anadolu") {
        return ("tr".into(), true);
    }
    let all = format!("{} {} {}", text(&song["title"]), text(&song["artist"]), text(&song["album"]));
    // Turkish letters first: "Café" on an album "Şarkılar" is Turkish, not French
    if all.contains(['ğ', 'Ğ', 'ş', 'Ş', 'ı', 'İ']) {
        return ("tr".into(), true);
    }
    // a script is strong wherever it is; the first accent only if none comes
    let mut accent = None;
    for c in all.chars() {
        let lang = match c {
            'ä' | 'Ä' | 'ß' => "de",
            'ñ' | 'Ñ' | '¿' | '¡' => "es",
            'ã' | 'õ' | 'Ã' | 'Õ' => "pt",
            'é' | 'è' | 'ê' | 'œ' | 'É' | 'È' => "fr",
            _ => {
                let script = c.script();
                if c.is_alphabetic() && !matches!(script, Script::Latin | Script::Common | Script::Inherited) {
                    return (script.full_name().into(), true);
                }
                continue;
            }
        };
        accent = accent.or(Some(lang));
    }
    if let Some(lang) = accent {
        return (lang.into(), false);
    }
    // the artist's name says nothing about the words: only the title and album
    let words = format!("{} {}", text(&song["title"]), text(&song["album"])).to_lowercase();
    let count = |list: &[&str]| words.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| list.contains(w)).count();
    let tr = count(&["ve", "bir", "ben", "sen", "bu", "ne", "gel", "aşk", "yok", "var", "gibi", "için", "beni", "seni",
        "benim", "senin", "olmaz", "değil", "gönül", "sevda", "yar", "dünya", "zaman", "hayat", "kadar", "canım", "gece"]);
    let en = count(&["the", "of", "and", "you", "me", "my", "your", "love", "is", "in", "on", "to", "i", "it", "it's", "don't",
        "i'm", "be", "all", "we", "with", "for", "what", "this", "that", "night", "heart", "never", "no", "baby"]);
    match tr.cmp(&en) {
        std::cmp::Ordering::Greater => ("tr".into(), false),
        std::cmp::Ordering::Less => ("en".into(), false),
        std::cmp::Ordering::Equal => (String::new(), false),
    }
}

/// Navidrome's names for no artist in particular: they say nothing about the artist's other songs.
pub(crate) fn nobody(artist: &str) -> bool {
    matches!(artist, "" | "Various Artists" | "[Unknown Artist]")
}

/// What re-with heard in a song (relay acoustics): what the DJ goes by from one song to the next.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub bpm: f32,
    /// Camelot number: 1-12 minor ("A"), 13-24 major ("B", 12 + the number); 0 unknown
    pub key: u8,
    /// how loud and busy the song is, 0..1
    pub energy: f32,
    /// the same over its first and last 30 s
    pub intro: f32,
    pub outro: f32,
    /// the share of its 30 s sections that keep its tempo, 0..1 (an older re-with: 1)
    #[serde(default = "one")]
    pub steady: f32,
    /// what it sounds like, for likeness between songs (re-with's `PRINT_NAMES`); None from an older re-with
    #[serde(default)]
    pub print: Option<[f32; PRINT]>,
}

/// How many numbers re-with's sound print has.
pub const PRINT: usize = 20;

fn one() -> f32 {
    1.0
}

impl Default for Sound {
    fn default() -> Sound {
        Sound { bpm: 0.0, key: 0, energy: 0.0, intro: 0.0, outro: 0.0, steady: 1.0, print: None }
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Song {
    pub id: String,
    pub artists: Vec<u32>,
    pub album: u32, // albumId
    pub genres: Vec<u32>,
    pub moods: Vec<u32>,
    pub year: u16,
    pub bpm: u16,
    pub created_day: u32,
    pub lang: u32, // a strong clue from this song alone; Index::lang adds the artist's
    #[serde(default)]
    pub lang_hint: u32, // a weak clue (common words): a vote for the artist's language
    pub starred: bool,
    pub rating: u8,
    /// No play counts are kept: always 0, written only because re-la before they were dropped requires the field, so
    /// going back to one keeps this file (and re-with's sounds in it, which package.json says are held).
    #[serde(default, skip_deserializing, rename = "play_count")]
    pub(crate) older: NoCount,
    /// the day Navidrome says it was last played (OpenSubsonic `played`); 0 never or unknown
    #[serde(default)]
    pub played_day: u32,
    #[serde(default)]
    pub sound: Option<Sound>,
}

/// Song::older: a 0 on disk, nothing in memory.
#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct NoCount;

impl Serialize for NoCount {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(0)
    }
}

#[derive(Serialize, Deserialize, Default)]
struct File {
    v: u32,
    words: Vec<String>,
    songs: Vec<Song>,
    full_day: u32,
}

pub struct Index {
    path: PathBuf,
    words: Vec<String>,
    word_ids: HashMap<String, u32>,
    pub songs: Vec<Song>,
    by_id: HashMap<String, usize>,
    /// Songs per album.
    albums: HashMap<u32, usize>,
    /// votes per artist and language: strong clues count 3, weak ones 1
    artist_lang: HashMap<u32, HashMap<u32, u32>>,
    /// Day of the last complete library walk.
    pub full_day: u32,
}

/// The file's version: 2 since accented Latin letters became a weak language clue (songs saved before keep a strong one).
const VERSION: u32 = 2;

fn day_of(iso: &str) -> Option<u32> {
    let t = time::OffsetDateTime::parse(iso, &time::format_description::well_known::Rfc3339).ok()?;
    u32::try_from(t.unix_timestamp() / 86_400).ok()
}

impl Index {
    /// From disk; empty when the file is missing, broken or of another version.
    pub fn open(path: PathBuf) -> Index {
        let f = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<File>(&b).ok())
            .filter(|f| f.v == VERSION && !f.words.is_empty())
            .unwrap_or(File { v: VERSION, words: vec![String::new()], ..Default::default() });
        let mut ix = Index {
            path,
            word_ids: f.words.iter().enumerate().map(|(i, w)| (w.clone(), i as u32)).collect(),
            words: f.words,
            songs: vec![],
            by_id: HashMap::new(),
            albums: HashMap::new(),
            artist_lang: HashMap::new(),
            full_day: f.full_day,
        };
        for s in f.songs {
            ix.put(s);
        }
        ix
    }

    pub fn save(&self) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = File { v: VERSION, words: self.words.clone(), songs: self.songs.clone(), full_day: self.full_day };
        crate::disk::write_atomic_private(&self.path, &serde_json::to_vec(&f).map_err(std::io::Error::other)?)
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn word(&self, i: u32) -> &str {
        self.words.get(i as usize).map_or("", String::as_str)
    }

    pub fn word_id(&self, s: &str) -> Option<u32> {
        self.word_ids.get(s).copied()
    }

    fn intern(&mut self, s: &str) -> u32 {
        if s.is_empty() {
            return 0;
        }
        if let Some(&i) = self.word_ids.get(s) {
            return i;
        }
        let i = self.words.len() as u32;
        self.words.push(s.to_string());
        self.word_ids.insert(s.to_string(), i);
        i
    }

    fn put(&mut self, s: Song) {
        let vote = |ix: &mut Index, s: &Song, sign: i64| {
            let (lang, n) = if s.lang != 0 { (s.lang, 3) } else { (s.lang_hint, 1) };
            if lang == 0 {
                return;
            }
            for &a in &s.artists {
                if !nobody(ix.word(a)) {
                    let c = ix.artist_lang.entry(a).or_default().entry(lang).or_default();
                    *c = (i64::from(*c) + sign * n).max(0) as u32;
                }
            }
        };
        vote(self, &s, 1);
        *self.albums.entry(s.album).or_default() += 1;
        match self.by_id.get(&s.id) {
            Some(&i) => {
                let old = std::mem::replace(&mut self.songs[i], s);
                vote(self, &old, -1);
                *self.albums.entry(old.album).or_default() -= 1;
            }
            None => {
                self.by_id.insert(s.id.clone(), self.songs.len());
                self.songs.push(s);
            }
        }
    }

    /// Adds or refreshes a song from its Subsonic JSON (OpenSubsonic fields when there). No date: `today`.
    pub fn upsert(&mut self, song: &Value, today: u32) {
        let id = text(&song["id"]);
        if id.is_empty() {
            return;
        }
        let names = |list: &Value, key: Option<&str>| -> Vec<String> {
            list.as_array()
                .map(|a| a.iter().map(|v| text(key.map_or(v, |k| &v[k])).to_string()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default()
        };
        let mut genres = names(&song["genres"], Some("name"));
        if genres.is_empty() && !text(&song["genre"]).is_empty() {
            genres.push(text(&song["genre"]).into());
        }
        let mut artists = names(&song["artists"], Some("name"));
        if artists.is_empty() && !text(&song["artist"]).is_empty() {
            artists.push(text(&song["artist"]).into());
        }
        let moods = names(&song["moods"], None);
        let (lang, strong) = guess_language(song);
        let num = |k: &str| song[k].as_u64().unwrap_or(0);
        let s = Song {
            id: id.into(),
            artists: artists.iter().map(|a| self.intern(a)).collect(),
            album: self.intern(text(&song["albumId"])),
            genres: genres.iter().map(|g| self.intern(g)).collect(),
            moods: moods.iter().map(|m| self.intern(m)).collect(),
            year: num("year").min(u16::MAX as u64) as u16,
            bpm: num("bpm").min(u16::MAX as u64) as u16,
            created_day: day_of(text(&song["created"])).unwrap_or(today),
            lang: if strong { self.intern(&lang) } else { 0 },
            lang_hint: if strong { 0 } else { self.intern(&lang) },
            starred: !song["starred"].is_null(),
            rating: num("userRating").min(5) as u8,
            played_day: day_of(text(&song["played"])).unwrap_or(0),
            older: NoCount,
            sound: self.get(id).and_then(|s| s.sound), // re-with's, not in the Subsonic JSON
        };
        self.put(s);
    }

    /// Keeps only these songs (after a complete library walk).
    pub fn retain(&mut self, ids: &HashSet<String>) {
        let songs = std::mem::take(&mut self.songs);
        self.by_id.clear();
        self.albums.clear();
        self.artist_lang.clear(); // as reopening would leave it
        for s in songs.into_iter().filter(|s| ids.contains(&s.id)) {
            self.put(s);
        }
    }

    /// Just the songs and words (what genre closeness reads), to build from on another thread.
    pub fn genre_view(&self) -> Index {
        Index {
            path: self.path.clone(),
            words: self.words.clone(),
            word_ids: HashMap::new(),
            songs: self.songs.clone(),
            by_id: HashMap::new(),
            albums: HashMap::new(),
            artist_lang: HashMap::new(),
            full_day: self.full_day,
        }
    }

    pub fn get(&self, id: &str) -> Option<&Song> {
        self.by_id.get(id).map(|&i| &self.songs[i])
    }

    /// At least this many songs of the album: one song alone may have come from a DJ pool or from being played.
    pub fn has_album(&self, album_id: &str, songs: usize) -> bool {
        self.word_id(album_id).is_some_and(|w| self.albums.get(&w).is_some_and(|&n| n >= songs))
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    /// The song's language: a strong clue of its own, else what most clues of its artist's songs say, else its
    /// own weak clue; 0 when unknown.
    pub fn lang(&self, s: &Song) -> u32 {
        if s.lang != 0 {
            return s.lang;
        }
        let artist = s.artists.iter().filter_map(|a| self.artist_lang.get(a)).flat_map(|m| m.iter()).filter(|(_, n)| **n > 0);
        artist.max_by_key(|(l, n)| (**n, std::cmp::Reverse(**l))).map_or(s.lang_hint, |(l, _)| *l)
    }

    /// re-with's acoustics for a song the index knows.
    pub fn set_sound(&mut self, id: &str, sound: Sound) {
        if let Some(&i) = self.by_id.get(id) {
            self.songs[i].sound = Some(sound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("re-la-djidx-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("dj-index.json")
    }

    fn song(id: &str, title: &str, artist: &str, genre: &str) -> Value {
        json!({"id": id, "title": title, "artist": artist, "genre": genre, "albumId": "al1"})
    }

    // play counts, stars and ratings: the owner's alone
    #[cfg(unix)]
    #[test]
    fn saved_private() {
        use std::os::unix::fs::PermissionsExt;
        let p = tmp("private");
        let ix = Index::open(p.clone());
        ix.save().unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn language_guess() {
        let g = |t: &str, a: &str, genre: &str| guess_language(&song("a", t, a, genre));
        assert_eq!(g("Şımarık", "Tarkan", "Pop"), ("tr".into(), true));
        assert_eq!(g("Yesterday", "The Beatles", "Pop"), (String::new(), false));
        assert_eq!(g("Yesterday", "X", "Türkçe Pop"), ("tr".into(), true));
        assert!(g("Кино", "Цой", "Pop").1);
        assert_eq!(g("Love of My Life", "Queen", "Rock"), ("en".into(), false));
        assert_eq!(g("Gel Bu Gece", "X", "Pop"), ("tr".into(), false));
        assert_eq!(g("Mädchen", "X", "Pop"), ("de".into(), false));
        assert_eq!(g("Café", "Şebnem", "Pop"), ("tr".into(), true), "Turkish letters before a shared accent");
        assert!(g("Café", "Цой", "Pop").1, "a script after an accent still counts");
        assert_eq!(g("Song", "The Who", "Rock"), (String::new(), false), "the artist's name is not a clue");
    }

    #[test]
    fn upsert_reads_opensubsonic() {
        let mut ix = Index::open(tmp("os"));
        ix.upsert(
            &json!({"id": "s1", "title": "T", "artists": [{"id": "a", "name": "Iron"}], "artist": "Iron", "albumId": "al9",
                "genres": [{"name": "Heavy Metal"}, {"name": "Hard Rock"}], "genre": "Heavy Metal", "moods": ["dark"],
                "bpm": 120, "year": 1982, "created": "2026-11-01T10:00:00Z", "starred": "2026-01-01T00:00:00Z",
                "userRating": 4}),
            20_000,
        );
        let s = ix.get("s1").unwrap();
        let names = |v: &[u32]| v.iter().map(|&w| ix.word(w).to_string()).collect::<Vec<_>>();
        assert_eq!(names(&s.genres), ["Heavy Metal", "Hard Rock"]);
        assert_eq!(names(&s.artists), ["Iron"]);
        assert_eq!(names(&s.moods), ["dark"]);
        assert_eq!((s.bpm, s.year, s.starred, s.rating), (120, 1982, true, 4));
        assert_eq!(s.created_day, 20_758); // 2026-11-01
        assert!(ix.has_album("al9", 1) && !ix.has_album("al1", 1));
    }

    #[test]
    fn songs_of_an_album_are_counted() {
        let mut ix = Index::open(tmp("albums"));
        let on = |id: &str, album: &str| json!({"id": id, "albumId": album});
        for (id, album) in [("a", "al1"), ("b", "al1"), ("b", "al1"), ("c", "al2")] {
            ix.upsert(&on(id, album), 1);
        }
        assert!(ix.has_album("al1", 2) && !ix.has_album("al1", 3), "the same song again counts once");
        ix.upsert(&on("b", "al2"), 1); // moved
        assert!(!ix.has_album("al1", 2) && ix.has_album("al2", 2));
        ix.retain(&["a".to_string()].into());
        assert!(ix.has_album("al1", 1) && !ix.has_album("al2", 1));
    }

    #[test]
    fn upsert_plain_genre() {
        let mut ix = Index::open(tmp("plain"));
        ix.upsert(&song("a", "T", "X", "Pop"), 1);
        assert_eq!(ix.get("a").unwrap().genres.len(), 1);
        ix.upsert(&json!({"id": "b", "genre": "", "genres": []}), 1);
        assert!(ix.get("b").unwrap().genres.is_empty() && ix.get("b").unwrap().artists.is_empty());
        assert_eq!(ix.get("b").unwrap().created_day, 1); // no date: today
    }

    #[test]
    fn upsert_updates() {
        let mut ix = Index::open(tmp("upd"));
        let mut s = song("a", "T", "X", "Pop");
        s["userRating"] = 2.into();
        ix.upsert(&s, 1);
        s["userRating"] = 5.into();
        ix.upsert(&s, 1);
        assert_eq!(ix.songs.len(), 1);
        assert_eq!(ix.get("a").unwrap().rating, 5);
    }

    // a Latin-letter song of an artist who sings in Turkish elsewhere is Turkish too, whichever came first
    #[test]
    fn artist_language() {
        let mut ix = Index::open(tmp("lang"));
        ix.upsert(&song("y", "Gel", "TR Artist", "Pop"), 1);
        ix.upsert(&song("x", "Şarkı", "TR Artist", "Pop"), 1);
        let tr = ix.word_id("tr").unwrap();
        assert_eq!(ix.lang(ix.get("y").unwrap()), tr);
        for nobody in ["", "Various Artists", "[Unknown Artist]"] {
            let mut ix = Index::open(tmp("nobody"));
            ix.upsert(&song("x", "Şarkı", nobody, "Pop"), 1);
            ix.upsert(&song("y", "Song", nobody, "Pop"), 1);
            assert_eq!(ix.lang(ix.get("y").unwrap()), 0, "{nobody}");
        }
    }

    // weak clues of an artist's songs outvote one odd title; a strong clue of the song itself wins
    #[test]
    fn artist_votes() {
        let mut ix = Index::open(tmp("votes"));
        ix.upsert(&song("a", "Love Me Do", "Band", "Pop"), 1);
        ix.upsert(&song("b", "The Night", "Band", "Pop"), 1);
        ix.upsert(&song("c", "Gel", "Band", "Pop"), 1);
        ix.upsert(&song("d", "Instrumental", "Band", "Pop"), 1);
        let en = ix.word_id("en").unwrap();
        assert_eq!(ix.lang(ix.get("c").unwrap()), en);
        assert_eq!(ix.lang(ix.get("d").unwrap()), en);
        ix.upsert(&song("e", "Şarkı", "Band", "Pop"), 1);
        assert_eq!(ix.lang(ix.get("e").unwrap()), ix.word_id("tr").unwrap());
        assert_eq!(ix.lang(ix.get("d").unwrap()), ix.word_id("tr").unwrap(), "3 beats 2");
        // a refreshed song takes its old vote back
        ix.upsert(&song("e", "Şarkı", "Band", "Pop"), 1);
        ix.upsert(&song("e", "Şarkı", "Band", "Pop"), 1);
        assert_eq!(ix.artist_lang[&ix.word_id("Band").unwrap()][&ix.word_id("tr").unwrap()], 4, "3 for e, 1 for c");
    }

    #[test]
    fn an_older_re_la_can_read_the_file() {
        // before play counts were dropped, re-la required `play_count` in every song: without it, going back to such a
        // version threw the whole index away, re-with's sounds with it, while package.json still said they were held
        let mut ix = Index::open(tmp("older"));
        let mut s = song("a", "T", "X", "Pop");
        s["playCount"] = 9.into();
        ix.upsert(&s, 1);
        let saved = serde_json::to_value(ix.get("a").unwrap()).unwrap();
        assert_eq!(saved["play_count"], 0); // there, never the count
    }

    #[test]
    fn sound_and_played_survive_refresh() {
        let mut ix = Index::open(tmp("sound"));
        ix.upsert(&json!({"id": "a", "played": "2026-11-01T10:00:00Z"}), 1);
        let snd = Sound { bpm: 120.0, key: 8, energy: 0.5, intro: 0.3, outro: 0.4, ..Sound::default() };
        ix.set_sound("a", snd);
        ix.upsert(&json!({"id": "a", "played": "2026-11-02T10:00:00Z"}), 1);
        let s = ix.get("a").unwrap();
        assert_eq!((s.sound, s.played_day), (Some(snd), 20_759));
    }

    #[test]
    fn retain_drops() {
        let mut ix = Index::open(tmp("retain"));
        for id in ["a", "b", "c"] {
            ix.upsert(&song(id, "T", "X", "Pop"), 1);
        }
        ix.retain(&["a".to_string(), "c".to_string()].into());
        assert!(ix.get("b").is_none() && ix.get("c").is_some() && ix.songs.len() == 2);
    }

    #[test]
    fn roundtrip() {
        let p = tmp("round");
        let mut ix = Index::open(p.clone());
        ix.upsert(&song("x", "Şarkı", "TR Artist", "Pop"), 1);
        ix.upsert(&song("y", "Gel", "TR Artist", "Rock"), 1);
        ix.full_day = 9;
        ix.save().unwrap();
        let ix = Index::open(p);
        assert_eq!((ix.songs.len(), ix.full_day, ix.is_empty()), (2, 9, false));
        assert_eq!(ix.word(ix.get("y").unwrap().genres[0]), "Rock");
        assert_eq!(ix.lang(ix.get("y").unwrap()), ix.word_id("tr").unwrap());
        assert!(ix.has_album("al1", 1) && !ix.has_album("al1", 99));
    }

    #[test]
    fn corrupt_file() {
        let p = tmp("corrupt");
        std::fs::write(&p, "{nope").unwrap();
        let mut ix = Index::open(p.clone());
        assert!(ix.is_empty());
        ix.upsert(&song("a", "T", "X", "Pop"), 1);
        ix.save().unwrap();
        assert_eq!(Index::open(p).songs.len(), 1);
    }
}
