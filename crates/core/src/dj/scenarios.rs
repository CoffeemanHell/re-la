//! Whole sittings on a made-up library that looks like a real one: Turkish and English artists in rock, pop,
//! arabesque, metal, rap, jazz, ambient, techno and calm acoustic music, with re-with's acoustics. Navidrome's
//! getSimilarSongs is played by a stand-in that, like Last.fm, mixes in artists of the same style in other languages.
//! Each sitting queues the way the player does (a batch, then one song per song heard) and is measured: language,
//! genre jumps, energy and tempo jumps, Navidrome's share, artist variety, and how alike two runs are.
//!
//! The numbers to beat are the user's: songs stay in the language and near the genre that plays, may drift to a
//! related genre, never jump from calm to loud, and two runs from the same song look alike.
//!
//! A sitting printed in full: cargo test --offline -p rela-core dj::scenarios::print -- --ignored --nocapture

use super::index::Sound;
use super::listen::Heard;
use super::{Brain, Knobs, extra_ids, pick};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DAY: u32 = 20_000;

/// One family of artists: language ("" for instrumental), genres, typical energy and tempo.
struct Family {
    name: &'static str,
    lang: &'static str,
    genres: &'static [&'static str],
    energy: f32,
    bpm: f32,
    artists: usize,
}

const FAMILIES: &[Family] = &[
    Family { name: "trrock", lang: "tr", genres: &["Rock", "Alternative Rock"], energy: 0.65, bpm: 124.0, artists: 10 },
    Family { name: "trpop", lang: "tr", genres: &["Pop"], energy: 0.6, bpm: 114.0, artists: 10 },
    Family { name: "arabesk", lang: "tr", genres: &["Arabesque"], energy: 0.4, bpm: 92.0, artists: 6 },
    Family { name: "trcalm", lang: "tr", genres: &["Folk", "Acoustic"], energy: 0.22, bpm: 84.0, artists: 6 },
    Family { name: "trrap", lang: "tr", genres: &["Hip Hop", "Turkish Hip Hop"], energy: 0.7, bpm: 92.0, artists: 6 },
    Family { name: "enrock", lang: "en", genres: &["Rock", "Alternative Rock"], energy: 0.65, bpm: 124.0, artists: 10 },
    Family { name: "metal", lang: "en", genres: &["Heavy Metal", "Hard Rock"], energy: 0.9, bpm: 142.0, artists: 8 },
    Family { name: "enpop", lang: "en", genres: &["Pop", "Dance Pop"], energy: 0.65, bpm: 118.0, artists: 10 },
    Family { name: "enrap", lang: "en", genres: &["Hip Hop"], energy: 0.72, bpm: 94.0, artists: 6 },
    Family { name: "encalm", lang: "en", genres: &["Folk", "Acoustic"], energy: 0.22, bpm: 84.0, artists: 6 },
    Family { name: "jazz", lang: "", genres: &["Jazz"], energy: 0.35, bpm: 102.0, artists: 6 },
    Family { name: "ambient", lang: "", genres: &["Ambient", "Electronic"], energy: 0.15, bpm: 78.0, artists: 5 },
    Family { name: "techno", lang: "", genres: &["Techno", "Electronic"], energy: 0.85, bpm: 128.0, artists: 5 },
];

/// Families Last.fm would call alike across languages and styles.
const NEAR: &[(&str, &str)] = &[
    ("trrock", "enrock"),
    ("trrock", "metal"),
    ("enrock", "metal"),
    ("trpop", "enpop"),
    ("enpop", "enrock"),
    ("trrock", "trpop"),
    ("trrap", "enrap"),
    ("arabesk", "trpop"),
    ("trcalm", "encalm"),
    ("trcalm", "arabesk"),
    ("ambient", "techno"),
    ("jazz", "encalm"),
];

const SONGS_PER_ARTIST: usize = 10;

struct LibSong {
    json: Value,
    family: usize,
    artist: String,
    lang: &'static str,
    sound: Sound,
}

struct Lib {
    songs: Vec<LibSong>,
    by_id: HashMap<String, usize>,
}

impl Lib {
    fn new() -> Lib {
        let mut rng = fastrand::Rng::with_seed(1234);
        let mut songs = vec![];
        for (fi, f) in FAMILIES.iter().enumerate() {
            for a in 0..f.artists {
                let artist = format!("{} artist {a}", f.name);
                for n in 0..SONGS_PER_ARTIST {
                    // titles: some carry their language's letters or words, most say nothing
                    let title = match (f.lang, n % 4) {
                        ("tr", 0) => format!("Şarkı {n}"),
                        ("tr", 1) => format!("Gel Bu Gece {n}"),
                        ("en", 0) => format!("Love Song {n}"),
                        ("en", 1) => format!("The Night {n}"),
                        _ => format!("Track {n}"),
                    };
                    // one song in five is a ballad (or a banger, for calm artists)
                    let odd = n % 5 == 4;
                    let base = if odd { (f.energy + if f.energy > 0.5 { -0.35 } else { 0.3 }).clamp(0.05, 0.95) } else { f.energy };
                    let energy = (base + (rng.f32() - 0.5) * 0.12).clamp(0.02, 0.98);
                    let bpm = f.bpm * (1.0 + (rng.f32() - 0.5) * 0.14) * if odd && f.energy > 0.5 { 0.8 } else { 1.0 };
                    let edge = |r: &mut fastrand::Rng| (energy + (r.f32() - 0.6) * 0.12).clamp(0.02, 0.98);
                    let sound = Sound { bpm, key: rng.u8(1..=24), energy, intro: edge(&mut rng), outro: edge(&mut rng), ..Sound::default() };
                    let id = format!("{}-{a}-{n}", f.name);
                    let genres: Vec<Value> = f.genres.iter().map(|g| json!({"name": g})).collect();
                    let json = json!({"id": id, "title": title, "artist": artist, "albumId": format!("{}-{a}", f.name),
                        "genre": f.genres[0], "genres": genres, "year": 2000 + (a as u32 * 3 + n as u32) % 25,
                        "playCount": rng.u32(0..30), "created": "2020-01-01T00:00:00Z"});
                    songs.push(LibSong { json, family: fi, artist: artist.clone(), lang: f.lang, sound });
                }
            }
        }
        let by_id = songs.iter().enumerate().map(|(i, s)| (s.json["id"].as_str().unwrap().to_string(), i)).collect();
        Lib { songs, by_id }
    }

    fn get(&self, id: &str) -> &LibSong {
        &self.songs[self.by_id[id]]
    }

    fn brain(&self) -> Brain {
        let mut b = super::tests::brain();
        for s in &self.songs {
            b.index.upsert(&s.json, DAY);
            b.index.set_sound(s.json["id"].as_str().unwrap(), s.sound);
        }
        b.genres = b.genres_later()();
        b
    }

    fn near(&self, a: usize, b: usize) -> bool {
        let (x, y) = (FAMILIES[a].name, FAMILIES[b].name);
        a == b || NEAR.iter().any(|&(p, q)| (p == x && q == y) || (p == y && q == x))
    }

    /// getSimilarSongs as Navidrome answers it with Last.fm: songs of up to 8 similar artists, the closest first,
    /// same-style artists of other languages among them.
    fn similar(&self, seed: &str, rng: &mut fastrand::Rng) -> Vec<Value> {
        let s = self.get(seed);
        let mut artists: Vec<(f32, &str, usize)> = vec![];
        let mut seen = HashSet::new();
        for x in &self.songs {
            if x.artist == s.artist || !seen.insert(x.artist.as_str()) || !self.near(s.family, x.family) {
                continue;
            }
            let w = if x.family == s.family { 1.0 } else { 0.75 };
            artists.push((w + rng.f32() * 0.4, x.artist.as_str(), x.family));
        }
        artists.sort_by(|a, b| b.0.total_cmp(&a.0));
        artists.truncate(8);
        let mut out = vec![];
        for round in 0..SONGS_PER_ARTIST {
            for (_, a, _) in &artists {
                let songs: Vec<&LibSong> = self.songs.iter().filter(|x| x.artist == *a).collect();
                if let Some(x) = songs.get((round * 3 + rng.usize(..3)) % songs.len()) {
                    out.push(x.json.clone());
                }
            }
        }
        out.dedup_by(|a, b| a["id"] == b["id"]);
        out.truncate(50);
        out
    }

    /// getRandomSongs with the seed's genre.
    fn random_genre(&self, seed: &str, n: usize, rng: &mut fastrand::Rng) -> Vec<Value> {
        let g = &self.get(seed).json["genre"];
        let mut v: Vec<Value> = self.songs.iter().filter(|x| &x.json["genre"] == g).map(|x| x.json.clone()).collect();
        rng.shuffle(&mut v);
        v.truncate(n);
        v
    }
}

/// How a sitting goes: the queue as it played, and what the stand-in Navidrome offered first each time.
struct Run {
    played: Vec<String>,
    from_similar: usize,
    picks: usize,
}

/// A sitting from `seed`: a batch, then one pick per song heard, `steps` songs in all; every song heard in full
/// unless `skip` says to skip it early.
fn sit(lib: &Lib, seed: &str, k: &Knobs, steps: usize, rng_seed: u64, skip: impl Fn(&LibSong) -> bool) -> Run {
    let mut b = lib.brain();
    let mut rng = fastrand::Rng::with_seed(rng_seed);
    let mut queue: Vec<Value> = vec![lib.get(seed).json.clone()];
    let mut turn = 0u64; // refill requests: which song Navidrome is asked about (see super::seed)
    let (mut idx, mut now) = (0usize, 1_000_000.0);
    let (mut from_similar, mut picks) = (0, 0);
    while queue.len() < steps {
        // fewer than 2 ahead: a batch more, as playback::extend does; seed: the listener's own last song or the last queued, by turns
        let need = if queue.len() - idx - 1 < 2 { k.batch as usize } else { 0 };
        if need > 0 {
            let cur = super::seed(&queue, { turn += 1; turn - 1 }).unwrap()["id"].as_str().unwrap().to_string();
            let similar_songs = lib.similar(&cur, &mut rng);
            let similar: Vec<String> = similar_songs.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
            let mut pool = similar_songs.clone();
            pool.extend(lib.random_genre(queue.last().unwrap()["id"].as_str().unwrap(), 50, &mut rng));
            let history = &queue[..=idx];
            let kk = Knobs { batch: need as i32, ..k.clone() };
            for id in extra_ids(&b, history, &queue[idx + 1..], &kk, DAY, &mut rng) {
                pool.push(json!({ "id": id }));
            }
            let (h, u) = queue.split_at(idx + 1);
            // bare picks are fetched whole, as playback does with getSong
            let got: Vec<Value> = pick(&mut b, &pool, h, u, &similar, &cur, &kk, false, DAY, &mut rng)
                .into_iter()
                .map(|g| if super::bare(&g) { lib.get(g["id"].as_str().unwrap()).json.clone() } else { g })
                .collect();
            let got: Vec<Value> = got.into_iter().map(|mut g| {
                g["dj"] = true.into();
                g
            }).collect();
            picks += got.len();
            from_similar += got.iter().filter(|g| similar.iter().any(|id| g["id"] == id.as_str())).count();
            if got.is_empty() {
                break;
            }
            queue.extend(got);
        }
        // the current song ends
        let cur = lib.get(queue[idx]["id"].as_str().unwrap());
        let (h, ratio) = if skip(cur) { (Heard::EarlySkip, 0.1) } else { (Heard::Full, 1.0) };
        let s = b.index.get(cur.json["id"].as_str().unwrap()).unwrap().clone();
        now += if h == Heard::Full { 200_000.0 } else { 20_000.0 };
        b.session.hear(&s, h, now, ratio, &b.genres, &b.index, k);
        idx += 1;
    }
    queue.truncate(steps);
    Run { played: queue.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect(), from_similar, picks }
}

#[derive(Debug, Default)]
struct Measure {
    /// share of songs in the seed's language, of those with a language
    same_lang: f64,
    /// share of steps to a family neither the same nor near
    far_jumps: f64,
    /// share of steps whose energy where the songs meet rises or falls by more than 0.3
    energy_jumps: f64,
    /// median tempo change per step, in % (half/double time counted as near)
    tempo_median: f64,
    /// families met along the way
    families: usize,
    /// most songs of one artist in any 10 in a row
    artist_max: usize,
}

fn measure(lib: &Lib, run: &Run) -> Measure {
    let songs: Vec<&LibSong> = run.played.iter().map(|id| lib.get(id)).collect();
    let lang = songs[0].lang;
    // an instrumental seed has no language to keep: every song counts as kept
    let with_lang: Vec<_> = songs[1..].iter().filter(|s| !s.lang.is_empty() && !lang.is_empty()).collect();
    let same = with_lang.iter().filter(|s| s.lang == lang).count();
    let steps = songs.windows(2).count().max(1) as f64;
    let far = songs.windows(2).filter(|w| !lib.near(w[0].family, w[1].family)).count();
    let jumps = songs.windows(2).filter(|w| (w[1].sound.intro - w[0].sound.outro).abs() > 0.3).count();
    let mut tempo: Vec<f64> = songs
        .windows(2)
        .map(|w| {
            let r = f64::from(w[1].sound.bpm / w[0].sound.bpm);
            [r, r * 2.0, r / 2.0].into_iter().map(|x| (x - 1.0).abs()).fold(f64::MAX, f64::min) * 100.0
        })
        .collect();
    tempo.sort_by(f64::total_cmp);
    let artist_max = songs
        .windows(10.min(songs.len()))
        .map(|w| {
            let mut n: HashMap<&str, usize> = HashMap::new();
            w.iter().for_each(|s| *n.entry(&s.artist).or_default() += 1);
            n.into_values().max().unwrap_or(0)
        })
        .max()
        .unwrap_or(0);
    Measure {
        same_lang: if with_lang.is_empty() { 1.0 } else { same as f64 / with_lang.len() as f64 },
        far_jumps: far as f64 / steps,
        energy_jumps: jumps as f64 / steps,
        tempo_median: tempo.get(tempo.len() / 2).copied().unwrap_or(0.0),
        families: songs.iter().map(|s| s.family).collect::<HashSet<_>>().len(),
        artist_max,
    }
}

/// The measures averaged over `runs` sittings from each seed.
fn average(lib: &Lib, seeds: &[&str], k: &Knobs, runs: u64) -> Measure {
    let mut m = Measure::default();
    let n = (seeds.len() as u64 * runs) as f64;
    for seed in seeds {
        for r in 0..runs {
            let x = measure(lib, &sit(lib, seed, k, 40, r, |_| false));
            m.same_lang += x.same_lang / n;
            m.far_jumps += x.far_jumps / n;
            m.energy_jumps += x.energy_jumps / n;
            m.tempo_median += x.tempo_median / n;
            m.families = m.families.max(x.families);
            m.artist_max = m.artist_max.max(x.artist_max);
        }
    }
    m
}

const SEEDS: &[&str] = &["trrock-0-2", "trpop-1-3", "arabesk-0-1", "enrock-2-2", "metal-1-0", "enpop-0-2", "trrap-0-1", "jazz-0-0"];

#[test]
fn language_stays() {
    let lib = Lib::new();
    let m = average(&lib, SEEDS, &Knobs::default(), 3);
    assert!(m.same_lang >= 0.93, "{m:?}");
    // language 0: Navidrome's mix comes through (the stand-in mixes languages in)
    let loose = average(&lib, &["trrock-0-2", "trpop-1-3"], &Knobs { language: 0, ..Knobs::default() }, 3);
    assert!(loose.same_lang < m.same_lang - 0.1, "{loose:?} vs {m:?}");
}

#[test]
fn genre_stays_near_but_moves() {
    let lib = Lib::new();
    let m = average(&lib, SEEDS, &Knobs::default(), 3);
    assert!(m.far_jumps <= 0.05, "{m:?}");
    // a small family runs out of artists: the sitting moves on to related genres (arabesque to Turkish pop or calm
    // Turkish music), step by step, seldom with a jump (one sitting is luck: count them over ten)
    let (mut jumps, mut steps) = (0, 0);
    for r in 0..10 {
        let run = sit(&lib, "arabesk-0-1", &Knobs::default(), 40, r, |_| false);
        let fams: Vec<usize> = run.played.iter().map(|id| lib.get(id).family).collect();
        assert!(fams.iter().collect::<HashSet<_>>().len() >= 2, "{:?}", run.played);
        jumps += fams.windows(2).filter(|w| !lib.near(w[0], w[1])).count();
        steps += fams.len() - 1;
    }
    assert!(jumps * 100 <= steps * 5, "{jumps}/{steps} jumps");
}

#[test]
fn no_calm_to_loud() {
    let lib = Lib::new();
    let smooth = average(&lib, SEEDS, &Knobs::default(), 3);
    assert!(smooth.energy_jumps <= 0.06, "{smooth:?}");
    assert!(smooth.tempo_median <= 6.0, "{smooth:?}");
    let rough = average(&lib, SEEDS, &Knobs { smooth: 0, ..Knobs::default() }, 3);
    assert!(rough.energy_jumps > smooth.energy_jumps, "the knob works: {rough:?} vs {smooth:?}");
    // from a calm Turkish song: the next 15 stay calm
    for r in 0..5 {
        let run = sit(&lib, "trcalm-0-0", &Knobs::default(), 16, r, |_| false);
        let loud: Vec<_> = run.played.iter().filter(|id| lib.get(id).sound.energy > 0.55).collect();
        assert!(loud.is_empty(), "run {r}: {loud:?} in {:?}", run.played);
    }
}

// Each step may be small and still add up: after 40 songs (two hours or more) the music is as calm as the listener's own
// song. Real libraries tag ballads and metal alike "Alternative Rock": here every song is, so only the sound tells them apart.
#[test]
fn calm_stays_calm_for_40_songs() {
    let mut lib = Lib::new();
    for s in &mut lib.songs {
        s.family = 0;
        s.json["title"] = "Track".into(); // no language to keep them apart either
        s.json["genre"] = "Alternative Rock".into();
        s.json["genres"] = json!([{"name": "Alternative Rock"}]);
    }
    let (mut rise, mut loud, mut songs, mut runs) = (0.0, 0, 0, 0.0);
    for seed in ["trcalm-0-0", "encalm-1-1", "ambient-0-0", "jazz-0-0"] {
        for r in 0..3 {
            let run = sit(&lib, seed, &Knobs::default(), 41, r, |_| false);
            let energy: Vec<f32> = run.played.iter().map(|id| lib.get(id).sound.energy).collect();
            assert_eq!(energy.len(), 41, "{seed}");
            rise += energy[31..].iter().sum::<f32>() / 10.0 - energy[0];
            loud += energy.iter().filter(|e| **e > 0.65).count();
            songs += 40;
            runs += 1.0;
        }
    }
    assert!(rise / runs <= 0.12, "the last 10 songs are {:.2} over the first; {loud}/{songs} loud", rise / runs);
    assert!(loud * 100 <= songs, "{loud}/{songs} loud songs");
}

#[test]
fn navidrome_is_the_backbone() {
    let lib = Lib::new();
    let (mut sim, mut all) = (0, 0);
    for seed in SEEDS {
        let r = sit(&lib, seed, &Knobs::default(), 30, 1, |_| false);
        sim += r.from_similar;
        all += r.picks;
    }
    assert!(sim * 100 >= all * 65, "{sim}/{all} from getSimilarSongs");
}

#[test]
fn steady_not_random() {
    let lib = Lib::new();
    // two sittings from the same song share most of their first 10 songs
    for seed in SEEDS {
        let a: HashSet<String> = sit(&lib, seed, &Knobs::default(), 11, 1, |_| false).played.into_iter().collect();
        let b: HashSet<String> = sit(&lib, seed, &Knobs::default(), 11, 2, |_| false).played.into_iter().collect();
        let artists = |s: &HashSet<String>| s.iter().map(|id| lib.get(id).artist.clone()).collect::<HashSet<_>>();
        let shared = artists(&a).intersection(&artists(&b)).count();
        assert!(shared * 2 >= artists(&a).len(), "{seed}: {a:?} vs {b:?}");
    }
}

#[test]
fn artists_vary() {
    let lib = Lib::new();
    let m = average(&lib, SEEDS, &Knobs::default(), 2);
    assert!(m.artist_max <= 3, "{m:?}"); // 2 picks + the seed itself
    for seed in SEEDS {
        let r = sit(&lib, seed, &Knobs::default(), 40, 3, |_| false);
        assert_eq!(r.played.iter().collect::<HashSet<_>>().len(), r.played.len(), "no song twice");
    }
}

// skipping every metal song while listening to Turkish rock: metal fades out of the picks
#[test]
fn skips_steer() {
    let lib = Lib::new();
    let metal = FAMILIES.iter().position(|f| f.name == "metal").unwrap();
    let count = |skip: bool| -> usize {
        (0..4)
            .map(|r| {
                let run = sit(&lib, "trrock-1-1", &Knobs { language: 0, ..Knobs::default() }, 40, r, |s| skip && s.family == metal);
                run.played[20..].iter().filter(|id| lib.get(id).family == metal).count()
            })
            .sum()
    };
    let (kept, skipped) = (count(false), count(true));
    assert!(skipped < kept || kept == 0, "{skipped} vs {kept}");
}

#[test]
#[ignore]
fn print() {
    let lib = Lib::new();
    for seed in ["trrock-0-2", "trcalm-0-0", "metal-1-0", "arabesk-0-1", "jazz-0-0"] {
        let run = sit(&lib, seed, &Knobs::default(), 25, 1, |_| false);
        println!("\n== {seed}");
        for id in &run.played {
            let s = lib.get(id);
            println!("{:<16} {:<22} {:<3} {:>5.0} bpm  energy {:.2} ({:.2}→{:.2})", id, s.artist, s.lang, s.sound.bpm, s.sound.energy, s.sound.intro, s.sound.outro);
        }
        println!("{:?}", measure(&lib, &run));
    }
    for seed in SEEDS {
        println!("{seed}: {:?}", average(&lib, &[seed], &Knobs::default(), 3));
    }
    println!("\naverage: {:?}", average(&lib, SEEDS, &Knobs::default(), 3));
    println!("smooth 0: {:?}", average(&lib, SEEDS, &Knobs { smooth: 0, ..Knobs::default() }, 3));
    println!("language 0: {:?}", average(&lib, SEEDS, &Knobs { language: 0, ..Knobs::default() }, 3));
}

/// Sittings on real songs: a TSV from re-with's sound_eval (path, artist, title, album, genres, bpm, camelot, energy,
/// intro, outro, then from re-with 2: steady, print, moods, LUFS) with real acoustics and tags; each sitting runs with
/// prints and moods and again without them. Navidrome's similar songs are stood in for by songs sharing genre tags.
/// SOUND_EVAL=list SOUND_TSV=lib.tsv cargo test -p re-with --release sound_eval -- --ignored, then
/// DJ_REAL_TSV=lib.tsv cargo test --offline -p rela-core --release dj::scenarios::real_library -- --ignored --nocapture
#[test]
#[ignore]
fn real_library() {
    let path = std::env::var("DJ_REAL_TSV").expect("DJ_REAL_TSV");
    let text = std::fs::read_to_string(path).unwrap();
    let mut songs: Vec<(Value, Sound, Vec<String>)> = vec![];
    let mut moods_of: Vec<Vec<String>> = vec![];
    for (i, line) in text.lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        if !(f.len() == 10 || f.len() == 14) || f[1].is_empty() {
            continue;
        }
        let genres: Vec<String> = f[4].split([';', ',', '/']).map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect();
        let n = |i: usize| f[i].parse::<f32>().unwrap_or(0.0);
        let mut sound = Sound { bpm: n(5), key: f[6].parse().unwrap_or(0), energy: n(7), intro: n(8), outro: n(9), ..Sound::default() };
        let mut moods = vec![];
        if f.len() == 14 {
            sound.steady = n(10);
            let p: Vec<f32> = f[11].split(',').filter_map(|x| x.parse().ok()).collect();
            sound.print = p.try_into().ok();
            moods = f[12].split(';').map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect();
        }
        let gs: Vec<Value> = genres.iter().map(|g| json!({"name": g})).collect();
        let json = json!({"id": format!("s{i}"), "title": f[2], "artist": f[1], "album": f[3], "albumId": f[3],
            "genre": genres.first().cloned().unwrap_or_default(), "genres": gs, "moods": moods, "playCount": 3, "created": "2020-01-01T00:00:00Z"});
        songs.push((json, sound, genres));
        moods_of.push(moods);
    }
    assert!(songs.len() > 100, "{} songs", songs.len());
    let by_id: HashMap<String, usize> = songs.iter().enumerate().map(|(i, s)| (s.0["id"].as_str().unwrap().to_string(), i)).collect();
    let brain = |feel: bool| {
        let mut b = super::tests::brain();
        for (j, s, _) in &songs {
            let mut j = j.clone();
            let mut s = *s;
            if !feel {
                j["moods"] = json!([]);
                s.print = None;
            }
            b.index.upsert(&j, DAY);
            b.index.set_sound(j["id"].as_str().unwrap(), s);
        }
        b.genres = b.genres_later()();
        b
    };
    // songs of other artists that share genre tags, the most shared first
    let similar = |seed: usize, rng: &mut fastrand::Rng| -> Vec<Value> {
        let (sj, _, sg) = &songs[seed];
        let mut v: Vec<(f32, usize)> = songs
            .iter()
            .enumerate()
            .filter(|(_, (j, _, _))| j["artist"] != sj["artist"])
            .filter_map(|(i, (_, _, g))| {
                let shared = g.iter().filter(|x| sg.contains(x)).count();
                (shared > 0).then(|| (shared as f32 + rng.f32(), i))
            })
            .collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().take(50).map(|(_, i)| songs[i].0.clone()).collect()
    };
    let run = |seed: usize, k: &Knobs, steps: usize, r: u64, feel: bool| -> Vec<usize> {
        let mut b = brain(feel);
        let mut rng = fastrand::Rng::with_seed(r);
        let mut queue = vec![songs[seed].0.clone()];
        let mut turn = 0u64;
        let mut idx = 0;
        let mut now = 1e6;
        while queue.len() < steps {
            let need = (k.batch as usize + idx + 1).saturating_sub(queue.len());
            if need > 0 {
                let lib_seed = super::seed(&queue, { turn += 1; turn - 1 }).unwrap()["id"].as_str().unwrap().to_string();
                let cur = by_id[lib_seed.as_str()];
                let sim = similar(cur, &mut rng);
                let ids: Vec<String> = sim.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
                // without: the pool's own copies carry no moods either (pick puts them in the index)
                let mut pool: Vec<Value> = sim
                    .iter()
                    .map(|s| {
                        let mut s = s.clone();
                        if !feel {
                            s["moods"] = json!([]);
                        }
                        s
                    })
                    .collect();
                let kk = Knobs { batch: need as i32, ..k.clone() };
                pool.extend(extra_ids(&b, &queue[..=idx], &queue[idx + 1..], &kk, DAY, &mut rng).into_iter().map(|id| json!({ "id": id })));
                let (h, u) = queue.split_at(idx + 1);
                let got: Vec<Value> = pick(&mut b, &pool, h, u, &ids, &lib_seed, &kk, false, DAY, &mut rng)
                    .into_iter()
                    .map(|g| if super::bare(&g) { songs[by_id[g["id"].as_str().unwrap()]].0.clone() } else { g })
                    .map(|mut g| {
                        g["dj"] = true.into();
                        g
                    })
                    .collect();
                if got.is_empty() {
                    break;
                }
                queue.extend(got);
            }
            let s = b.index.get(queue[idx]["id"].as_str().unwrap()).unwrap().clone();
            now += 200_000.0;
            b.session.hear(&s, Heard::Full, now, 1.0, &b.genres, &b.index, k);
            idx += 1;
        }
        queue.iter().map(|s| by_id[s["id"].as_str().unwrap()]).collect()
    };
    let measure = |q: &[usize]| {
        let steps = (q.len() - 1).max(1) as f64;
        let jumps = q.windows(2).filter(|w| (songs[w[1]].1.intro - songs[w[0]].1.outro).abs() > 0.3).count() as f64 / steps;
        let mut tempo: Vec<f64> = q
            .windows(2)
            .map(|w| {
                let r = f64::from(songs[w[1]].1.bpm / songs[w[0]].1.bpm.max(1.0));
                [r, r * 2.0, r / 2.0].into_iter().map(|x| (x - 1.0).abs()).fold(f64::MAX, f64::min) * 100.0
            })
            .collect();
        tempo.sort_by(f64::total_cmp);
        let genre = q.windows(2).filter(|w| songs[w[1]].2.iter().any(|g| songs[w[0]].2.contains(g))).count() as f64 / steps;
        // of the steps where both songs have mood tags: how many share one of the rarer half of the words
        let tagged: Vec<&[usize]> = q.windows(2).filter(|w| !moods_of[w[0]].is_empty() && !moods_of[w[1]].is_empty()).collect();
        let shared = tagged.iter().filter(|w| moods_of[w[1]].iter().filter(|m| moods_of[w[0]].contains(m)).count() >= 3).count() as f64 / tagged.len().max(1) as f64;
        (jumps, tempo[tempo.len() / 2], genre, shared)
    };
    let mut rng = fastrand::Rng::with_seed(5);
    let seeds: Vec<usize> = (0..12).map(|_| rng.usize(..songs.len())).collect();
    for feel in [true, false] {
        for (name, k) in [("smooth 50", Knobs::default()), ("smooth 100", Knobs { smooth: 100, ..Knobs::default() }), ("smooth 0", Knobs { smooth: 0, ..Knobs::default() })] {
            let (mut j, mut t, mut g, mut m3) = (0.0, 0.0, 0.0, 0.0);
            for &s in &seeds {
                for r in 1..=3 {
                    let m = measure(&run(s, &k, 25, r, feel));
                    let w = 1.0 / (3 * seeds.len()) as f64;
                    (j, t, g, m3) = (j + m.0 * w, t + m.1 * w, g + m.2 * w, m3 + m.3 * w);
                }
            }
            let with = if feel { "prints+moods" } else { "without" };
            println!("{with:12} {name}: energy jumps {:.1} %, tempo change median {t:.1} %, shares a genre {:.1} %, 3+ moods {:.1} %", j * 100.0, g * 100.0, m3 * 100.0);
        }
    }
    // tempo drift: from slow songs, how far the tempo has gone after 10 and 30 songs (median of runs)
    let slow: Vec<usize> = (0..songs.len()).filter(|&i| (60.0..95.0).contains(&songs[i].1.bpm)).take(12).collect();
    let (mut d10, mut d30) = (vec![], vec![]);
    for &s in &slow {
        for r in 1..=3 {
            let q = run(s, &Knobs::default(), 31, r, true);
            let pct = |i: usize| q.get(i).filter(|&&x| songs[x].1.bpm > 0.0).map(|&x| (f64::from(songs[x].1.bpm / songs[s].1.bpm) - 1.0) * 100.0);
            d10.extend(pct(10));
            d30.extend(pct(30));
        }
    }
    // none when the library has no slow songs or the sittings ran out early
    let median = |mut d: Vec<f64>| {
        d.sort_by(f64::total_cmp);
        d.get(d.len() / 2).map_or("n/a".to_string(), |m| format!("{m:+.0} %"))
    };
    println!("tempo drift from {} slow seeds: median {} after 10 songs, {} after 30", slow.len(), median(d10), median(d30));
    for &s in &seeds[..3] {
        println!();
        for i in run(s, &Knobs::default(), 16, 1, true) {
            let (j, snd, g) = &songs[i];
            let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
            println!("{:<22} {:<28} {:>5.0} bpm  {:>3}  energy {:.2} ({:.2}->{:.2})  {}", cut(j["artist"].as_str().unwrap(), 22), cut(j["title"].as_str().unwrap(), 28), snd.bpm, snd.key, snd.energy, snd.intro, snd.outro, cut(&g.join(", "), 40));
        }
    }
}

/// Sittings on the server's library: JSON lines exported from Navidrome's database and re-with's store, one
/// `{"kind":"artist","name","similar":[names]}` per artist (Last.fm's similar artists as Navidrome keeps them) and one
/// `{"kind":"song", <Subsonic song fields>, "sound":{bpm,key,energy,intro,outro}}` per song. getSimilarSongs is
/// played the way Navidrome answers it: songs of the artist and of its similar artists in the library.
/// DJ_SERVER_JSONL=lib.jsonl cargo test --offline -p rela-core --release dj::scenarios::server_library -- --ignored --nocapture
#[test]
#[ignore]
fn server_library() {
    let path = std::env::var("DJ_SERVER_JSONL").expect("DJ_SERVER_JSONL");
    let text = std::fs::read_to_string(path).unwrap();
    let mut songs: Vec<(Value, Sound)> = vec![];
    let mut similar_of: HashMap<String, Vec<String>> = HashMap::new();
    for line in text.lines() {
        let mut v: Value = serde_json::from_str(line).unwrap();
        if v["kind"] == "artist" {
            let names = v["similar"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_lowercase()).collect();
            similar_of.insert(v["name"].as_str().unwrap().to_lowercase(), names);
            continue;
        }
        let s = &v["sound"];
        let f = |k: &str| s[k].as_f64().unwrap_or(0.0) as f32;
        let sound = Sound { bpm: f("bpm"), key: s["key"].as_u64().unwrap_or(0) as u8, energy: f("energy"), intro: f("intro"), outro: f("outro"), ..Sound::default() };
        v["playCount"] = 3.into();
        if v["genre"] == "" {
            v["genre"] = v["genres"][0]["name"].clone(); // Subsonic sends the first genre
        }
        songs.push((v, sound));
    }
    let id_of = |i: usize| songs[i].0["id"].as_str().unwrap().to_string();
    let by_id: HashMap<String, usize> = (0..songs.len()).map(|i| (id_of(i), i)).collect();
    let mut by_artist: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_genre: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (j, _)) in songs.iter().enumerate() {
        by_artist.entry(j["artist"].as_str().unwrap().to_lowercase()).or_default().push(i);
        by_genre.entry(j["genre"].as_str().unwrap_or("").to_string()).or_default().push(i);
    }
    let brain = || {
        let mut b = super::tests::brain();
        for (j, s) in &songs {
            b.index.upsert(j, DAY);
            if s.bpm > 0.0 {
                b.index.set_sound(j["id"].as_str().unwrap(), *s);
            }
        }
        b.genres = b.genres_later()();
        b
    };
    // Navidrome: the artist and its similar artists found in the library, a few songs each, mixed
    let navidrome_similar = |seed: usize, rng: &mut fastrand::Rng| -> Vec<Value> {
        let a = songs[seed].0["artist"].as_str().unwrap().to_lowercase();
        let mut artists = vec![a.clone()];
        artists.extend(similar_of.get(&a).into_iter().flatten().filter(|n| by_artist.contains_key(*n)).take(15).cloned());
        let each = 50usize.div_ceil(artists.len());
        let mut out: Vec<usize> = vec![];
        for a in &artists {
            let mut v = by_artist[a].clone();
            rng.shuffle(&mut v);
            out.extend(v.into_iter().filter(|&i| i != seed).take(each));
        }
        rng.shuffle(&mut out);
        out.into_iter().take(50).map(|i| songs[i].0.clone()).collect()
    };
    let random_genre = |seed: usize, rng: &mut fastrand::Rng| -> Vec<Value> {
        let g = songs[seed].0["genre"].as_str().unwrap_or("");
        if g.is_empty() {
            return vec![];
        }
        let mut v = by_genre[g].clone();
        rng.shuffle(&mut v);
        v.into_iter().take(50).map(|i| songs[i].0.clone()).collect()
    };
    // a sitting the way the player queues: fewer than 2 ahead, a batch more about the listener's own last song
    let run = |seed: usize, k: &Knobs, steps: usize, r: u64| -> Vec<(usize, String)> {
        let mut b = brain();
        let mut rng = fastrand::Rng::with_seed(r);
        let mut queue = vec![songs[seed].0.clone()];
        let mut turn = 0u64;
        let (mut idx, mut now) = (0, 1e6);
        while queue.len() < steps {
            if queue.len() - idx - 1 < 2 {
                let lib_seed = super::seed(&queue, { turn += 1; turn - 1 }).unwrap()["id"].as_str().unwrap().to_string();
                let last = by_id[lib_seed.as_str()];
                let sim = navidrome_similar(last, &mut rng);
                let ids: Vec<String> = sim.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
                let mut pool = sim;
                pool.extend(random_genre(by_id[queue.last().unwrap()["id"].as_str().unwrap()], &mut rng));
                pool.extend(extra_ids(&b, &queue[..=idx], &queue[idx + 1..], k, DAY, &mut rng).into_iter().map(|id| json!({ "id": id })));
                let (h, u) = queue.split_at(idx + 1);
                let (picked, weighed) = super::pick_weighed(&mut b, &pool, h, u, &ids, &lib_seed, k, false, DAY, &mut rng);
                let rows = &weighed.rows;
                let parts: HashMap<&str, String> = rows
                    .iter()
                    .map(|r| (r.id.as_str(), format!("total {:.2} = similar {:.2} fit {:.2} genre {:.2} lang {:.2} flow {:.2}", r.total, r.similar, r.fit, r.genre, r.lang, r.flow)))
                    .collect();
                let got: Vec<Value> = picked
                    .into_iter()
                    .map(|g| {
                        let id = g["id"].as_str().unwrap();
                        let mut s = if super::bare(&g) { songs[by_id[id]].0.clone() } else { g.clone() };
                        s["dj"] = true.into();
                        s["djWhy"] = format!("{} [{}; pool {} similar {}]", g["djWhy"].as_str().unwrap_or(""), parts[id], rows.len(), ids.len()).into();
                        s
                    })
                    .collect();
                if got.is_empty() {
                    break;
                }
                queue.extend(got);
            }
            let s = b.index.get(queue[idx]["id"].as_str().unwrap()).unwrap().clone();
            now += 200_000.0;
            b.session.hear(&s, Heard::Full, now, 1.0, &b.genres, &b.index, k);
            idx += 1;
        }
        queue.truncate(steps);
        queue.iter().map(|s| (by_id[s["id"].as_str().unwrap()], s["djWhy"].as_str().unwrap_or("").to_string())).collect()
    };
    let tempo = |a: &Sound, b: &Sound| {
        let r = f64::from(b.bpm / a.bpm.max(1.0));
        [r, r * 2.0, r / 2.0].into_iter().map(|x| (x - 1.0).abs()).fold(f64::MAX, f64::min) * 100.0
    };
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let line = |i: usize| {
        let (j, s) = &songs[i];
        format!("{:<20} {:<26} {:>4.0} bpm {:>2} e {:.2} ({:.2}>{:.2}) {}", cut(j["artist"].as_str().unwrap(), 20), cut(j["title"].as_str().unwrap(), 26), s.bpm, s.key, s.energy, s.intro, s.outro, cut(j["genre"].as_str().unwrap_or(""), 18))
    };
    let n_seeds: usize = std::env::var("DJ_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let mut rng = fastrand::Rng::with_seed(7);
    let seeds: Vec<usize> = (0..n_seeds).map(|_| rng.usize(..songs.len())).collect();
    let b0 = brain();
    // closest genre of b to a's genres, 0..1 (1 when they share one); None when either has none
    let near = |a: usize, b: usize| {
        let ix = &b0.index;
        let (sa, sb) = (ix.get(&id_of(a))?, ix.get(&id_of(b))?);
        super::genre_near(ix, &b0.genres, sb, &sa.genres)
    };
    let known = |s: &Sound| s.bpm > 0.0 && s.energy >= 0.0;
    for (name, k) in [("default", Knobs::default()), ("smooth 100", Knobs { smooth: 100, ..Knobs::default() })] {
        let (mut steps, mut up, mut down, mut whole, mut fast, mut far, mut genre_steps) = (0, 0, 0, 0, 0, 0, 0);
        let mut worst: Vec<(f32, usize, usize, String)> = vec![];
        let mut worst_genre: Vec<(f32, usize, usize, String)> = vec![];
        for &s in &seeds {
            let q = run(s, &k, 30, 1);
            for w in q.windows(2) {
                let ((a, _), (b, why)) = (&w[0], &w[1]);
                let (sa, sb) = (&songs[*a].1, &songs[*b].1);
                if let Some(g) = near(*a, *b) {
                    genre_steps += 1;
                    far += usize::from(g < 0.3);
                    worst_genre.push((g, *a, *b, why.clone()));
                }
                if !known(sa) || !known(sb) {
                    continue;
                }
                steps += 1;
                let e = sb.intro - sa.outro;
                up += usize::from(e > 0.3);
                down += usize::from(e < -0.3);
                whole += usize::from((sb.energy - sa.energy).abs() > 0.3);
                fast += usize::from(tempo(sa, sb) > 15.0);
                worst.push((e.max(sb.energy - sa.energy), *a, *b, why.clone()));
            }
        }
        let p = |n: usize| 100.0 * n as f64 / steps.max(1) as f64;
        let far_share = 100.0 * far as f64 / genre_steps.max(1) as f64;
        println!("\n{name}: {steps} steps; edge rises >0.3 {:.1} %, falls {:.1} %, whole jumps {:.1} %, tempo >15 % {:.1} %, far genre {far_share:.1} % (of {genre_steps})", p(up), p(down), p(whole), p(fast));
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        worst_genre.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (title, list) in [("energy rises", &worst), ("genre turns", &worst_genre)] {
            println!(" {title}:");
            for (d, a, b, why) in list.iter().take(10) {
                println!("  {d:.2}\n    {}\n    {}\n    why: {why}", line(*a), line(*b));
            }
        }
    }
    for &s in seeds.iter().take(4) {
        println!();
        for (i, _) in run(s, &Knobs::default(), 20, 1) {
            println!("{}", line(i));
        }
    }
}
