//! The DJ: picks for the queue end. Navidrome's similar songs, in Navidrome's order, are the backbone; the DJ only
//! bends that order softly: towards the language and the genres that play, towards this sitting's taste, and away
//! from jumps in tempo and energy (re-with's acoustics). Nothing is remembered between sittings.
pub mod feel;
pub mod genres;
pub mod index;
pub mod knobs;
pub mod listen;
pub mod session;
#[cfg(test)]
mod scenarios;
#[cfg(test)]
mod ui_tables;

use feel::Feel;
use genres::{Genres, UserGenres};
use index::{Index, Song};
pub use knobs::Knobs;
use serde::Serialize;
use serde_json::Value;
use session::Session;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Days since 1970 of a wall clock in ms.
pub fn day(clock_ms: f64) -> u32 {
    (clock_ms / 86_400_000.0).max(0.0) as u32
}

/// Everything the DJ knows about one account: the library, genre closeness, this sitting.
pub struct Brain {
    pub index: Index,
    pub genres: Genres,
    pub session: Session,
    /// index songs whose fetch failed (gone from the library since the last walk): not offered again until the next
    pub gone: HashSet<String>,
    user: UserGenres,
}

impl Brain {
    /// The index (rebuildable) under `cache`, the listener's genre file under `data`.
    pub fn open(cache: &Path, data: &Path) -> Brain {
        let mut b = Brain::open_lazy(cache, data);
        b.genres = b.genres_later()();
        b
    }

    /// Opens with no genre closeness yet: the caller builds it (`genres_later`) where it does not hold anything up.
    pub fn open_lazy(cache: &Path, data: &Path) -> Brain {
        let index = Index::open(cache.join("dj-index.json"));
        let user = UserGenres::load(&data.join("dj-genres.json"));
        Brain { index, genres: Genres::default(), session: Session::default(), gone: HashSet::new(), user }
    }

    /// Builds genre closeness from a copy of what it needs now, on whatever thread calls it.
    pub fn genres_later(&self) -> impl FnOnce() -> Genres + Send + 'static {
        let (index, user) = (self.index.genre_view(), self.user.clone());
        move || Genres::build(&index, &user)
    }
}

/// What a candidate's score is made of. Every part is soft: none rules a song out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parts {
    /// Navidrome calls it similar to the song playing: 1.0 for its first song, less further down its list
    pub similar: f64,
    /// fits this sitting (its genres, artists, decade, language)
    pub fit: f64,
    /// its genres next to the ones just played
    pub genre: f64,
    /// in the language that plays (− for another known language)
    pub lang: f64,
    /// tempo, energy and key after the song before it, tempo and energy next to the listener's own last song (≤ 0, a
    /// matching key a little above)
    pub flow: f64,
    /// sounds like the song before it and what plays now, and shares their moods
    pub feel: f64,
    /// starred or rated in Navidrome
    pub taste: f64,
    /// Navidrome says it was played lately (≤ 0)
    pub recent: f64,
}

impl Parts {
    pub fn total(&self) -> f64 {
        self.similar + self.fit + self.genre + self.lang + self.flow + self.feel + self.taste + self.recent
    }
}

/// What a pick weighed for one song. Only tests read it: the app keeps none of it.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub total: f64,
    pub similar: f64,
    pub fit: f64,
    pub genre: f64,
    pub lang: f64,
    pub flow: f64,
    pub feel: f64,
    pub taste: f64,
    pub recent: f64,
    pub bpm: f32,
    pub energy: f32,
    pub last_played_days: Option<u32>,
    /// place among the picks (1 = first to play); None when not picked
    pub picked: Option<usize>,
}

/// Softmax temperature of each draw: low, so the best few take nearly every pick; higher while the listener is
/// looking for something else.
const TEMPERATURE: f64 = 0.12;
const SEARCH_TEMPERATURE: f64 = 0.35;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// Who the per-artist cap counts a song for: its artists (as the index reads them), not "Various Artists" and such.
fn performers(ix: &Index, s: &Song) -> Vec<u32> {
    s.artists.iter().copied().filter(|&a| !index::nobody(ix.word(a))).collect()
}

/// A pool entry with only an id (no title, which Navidrome always sends): a song of the index, to be fetched whole
/// (getSong) only if picked.
pub fn bare(m: &Value) -> bool {
    m["title"].is_null()
}

/// Held back when Navidrome says it was played lately: more so in the first half of `repeat_days`.
fn repeat_penalty(days_ago: Option<u32>, k: &Knobs) -> f64 {
    match days_ago {
        Some(d) if d < k.repeat_days / 2 => -1.0,
        Some(d) if d < k.repeat_days => -0.4,
        _ => 0.0,
    }
}

fn days_ago(s: &Song, day: u32) -> Option<u32> {
    (s.played_day > 0).then(|| day.saturating_sub(s.played_day))
}

/// The flow part's pull towards the anchor's tempo, at 25 % apart: song to song steps of a few % each pass the flow
/// part, so without it the tempo walks off to the library's commonest one (+35 % from a slow song in 10 picks).
const HOLD: f64 = -0.6;

/// The same pull towards the anchor's energy, at 0.3 apart, and the most it grows to (at 0.52 apart): steps too small for
/// the flow part add up too (from calm songs to metal in 40 picks). It keeps growing past 0.3: held to 1 like a single
/// step's, a song already far off had nothing left to lose.
const HOLD_ENERGY: f64 = -0.6;
const HOLD_ENERGY_MAX: f64 = 3.0;

/// How far apart two tempos are, 0..1 (1 from `full` apart in log terms); half and double time cost `x2` more than
/// the same tempo. Counts less for songs whose tempo wanders (prog, classical): they are not held to their average one.
fn tempo_gap(a: &Song, b: &Song, x2: f64, full: f64) -> f64 {
    let bpm = |s: &Song| s.sound.map(|x| x.bpm).filter(|b| *b > 0.0).unwrap_or(f32::from(s.bpm));
    let (ba, bb) = (bpm(a), bpm(b));
    if ba <= 0.0 || bb <= 0.0 {
        return 0.0;
    }
    let r = f64::from(bb / ba).ln();
    let d = [r.abs(), (r - 2f64.ln()).abs() + x2, (r + 2f64.ln()).abs() + x2].into_iter().fold(f64::MAX, f64::min);
    let steady = f64::from(a.sound.map_or(1.0, |x| x.steady).min(b.sound.map_or(1.0, |x| x.steady)));
    (0.3 + 0.7 * steady) * (d / full).powi(2).min(1.0)
}

/// How much an energy change of `d` jars: 1 at 0.3 (a rise 1.3), growing with its square up to `most`.
fn energy_gap(d: f32, most: f64) -> f64 {
    let d = f64::from(d);
    let lean = if d > 0.0 { 1.3 } else { 1.0 };
    lean * (d / 0.3).powi(2).min(most)
}

/// Camelot neighbours: the same key, one step around the wheel, or the relative major/minor.
fn keys_mix(a: u8, b: u8) -> bool {
    if a == 0 || b == 0 {
        return false;
    }
    let (na, nb) = ((a - 1) % 12, (b - 1) % 12);
    let step = (na + 12 - nb) % 12;
    let same_mode = (a > 12) == (b > 12);
    (same_mode && matches!(step, 0 | 1 | 11)) || (!same_mode && step == 0)
}

/// How well `next` follows `prev`, from re-with's acoustics (Navidrome's BPM tags when there are none): −2.2..0.15.
/// Tempo counts half and double time as close, and less for songs whose tempo wanders; energy rising is worse than
/// falling.
pub fn flow(prev: &Song, next: &Song) -> f64 {
    let (a, b) = (prev.sound, next.sound);
    let mut f = -0.8 * tempo_gap(prev, next, 0.05, 0.15); // 15 % apart: the whole penalty
    if let (Some(a), Some(b)) = (a, b) {
        // each on its own: a quieter song overall must not hide a loud entrance
        f -= 0.6 * energy_gap(b.intro - a.outro, 1.0) + 0.4 * energy_gap(b.energy - a.energy, 1.0); // where the two meet; overall
        if keys_mix(a.key, b.key) {
            f += 0.15;
        }
    }
    f
}

/// The language of what plays: most votes among the last 10 songs heard, the latest counting most. Only songs
/// heard: the DJ's own picks still to come would pull it along after any slip. 0 when none is known.
fn seed_lang(ix: &Index, heard: &[&Song]) -> u32 {
    let mut votes: HashMap<u32, f32> = HashMap::new();
    for (i, s) in heard.iter().rev().take(10).enumerate() {
        let l = ix.lang(s);
        if l != 0 {
            *votes.entry(l).or_default() += 0.85f32.powi(i as i32);
        }
    }
    votes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))).map_or(0, |(l, _)| l)
}

/// The language part: + in the language that plays, − for another known one, a little − when unknown.
fn lang_part(ix: &Index, s: &Song, seed: u32, k: &Knobs) -> f64 {
    let strength = f64::from(k.language.clamp(0, 100)) / 100.0;
    match ix.lang(s) {
        _ if seed == 0 => 0.0,
        l if l == seed => 1.2 * strength,
        0 => -0.3 * strength,
        _ => -1.5 * strength,
    }
}

/// Closest genre of `s` to the genres just played, 0..1; None when either side has none.
fn genre_near(ix: &Index, genres: &Genres, s: &Song, context: &[u32]) -> Option<f32> {
    nearness(ix, genres, context)(s)
}

/// `genre_near` for many songs: each genre is compared with the context once.
fn nearness<'a>(ix: &'a Index, genres: &'a Genres, context: &'a [u32]) -> impl FnMut(&Song) -> Option<f32> + 'a {
    let mut known: HashMap<u32, f32> = HashMap::new();
    let mut near = move |g: u32| {
        *known.entry(g).or_insert_with(|| context.iter().map(|&c| if g == c { 1.0 } else { genres.sim(ix.word(g), ix.word(c)) }).fold(0.0, f32::max))
    };
    move |s| if context.is_empty() { None } else { s.genres.iter().map(|&g| near(g)).reduce(f32::max) }
}

/// The genre part: near the song it follows for half, and near where the music is now for the other half; a song
/// close to what played three songs ago but far from the one just before is a sharp turn. With the listener's own last
/// song (the anchor) known, being near it is half of that other half, so the picks lean back towards it without a
/// sharp turn. −0.4..0.8, 0 when no genre is known.
fn genre_part(ix: &Index, genres: &Genres, near_context: Option<f32>, near_anchor: Option<f32>, prev: Option<&Song>, s: &Song) -> f64 {
    let near_prev = prev.and_then(|p| genre_near(ix, genres, s, &p.genres));
    let now = match (near_context, near_anchor) {
        (Some(c), Some(a)) => Some(0.5 * (c + a)),
        (c, a) => c.or(a),
    };
    let g = match (now, near_prev) {
        (Some(n), Some(p)) => 0.5 * (n + p),
        (n, p) => match n.or(p) {
            Some(g) => g,
            None => return 0.0,
        },
    };
    1.2 * f64::from(g) - 0.4
}

/// The listener's own last song in the queue (not a DJ pick nor an automatic one, unless it caught them while they were
/// looking for something else): what the DJ keeps coming back to, so its picks do not walk away from it pick by pick.
pub fn anchor(queue: &[Value]) -> Option<&Value> {
    queue.iter().rev().find(|m| m["caught"] == true || own(m))
}

/// Queued by the listener, not a DJ pick nor an automatic one.
fn own(m: &Value) -> bool {
    m["dj"] != true && m["auto"] != true
}

/// The song Navidrome's similar songs are asked about for the `turn`th batch: the anchor every other time, so similar
/// of similar does not walk away from it, and the last song queued in between, so a small family's songs do not run out.
pub fn seed(queue: &[Value], turn: u64) -> Option<&Value> {
    if turn.is_multiple_of(2) { anchor(queue).or(queue.last()) } else { queue.last() }
}

/// The sitting's taste, or one made from the last songs when nothing was heard yet.
fn taste_now<'a>(brain: &'a Brain, tail: &[&Song], tmp: &'a mut Session, k: &Knobs) -> &'a Session {
    if !brain.session.is_empty() {
        return &brain.session;
    }
    let recent: Vec<&Song> = tail.iter().rev().take(5).rev().copied().collect();
    tmp.seed(&recent, &brain.genres, &brain.index, k);
    tmp
}

/// The songs the new picks follow, oldest first: the queue up to the current song, then the rest of it.
fn tail<'a>(ix: &'a Index, history: &[Value], upcoming: &[Value]) -> Vec<&'a Song> {
    history.iter().chain(upcoming).filter_map(|m| ix.get(text(&m["id"]))).collect()
}

/// Picks up to k.batch new songs from `pool` to continue `history` (the queue up to the current song) after
/// `upcoming` (the rest of it), in the order they should play. `similar` is getSimilarSongs' answer, in its order.
/// Pool and history go into the index first. A bare pool entry ({"id"}, see `extra_ids`) comes back bare when
/// picked: the caller fetches it whole.
#[allow(clippy::too_many_arguments)]
pub fn pick(
    brain: &mut Brain,
    pool: &[Value],
    history: &[Value],
    upcoming: &[Value],
    similar: &[String],
    k: &Knobs,
    searching: bool,
    day: u32,
    rng: &mut fastrand::Rng,
) -> Vec<Value> {
    pick_weighed(brain, pool, history, upcoming, similar, k, searching, day, rng).0
}

/// `pick`, and what it weighed.
#[allow(clippy::too_many_arguments)]
fn pick_weighed(
    brain: &mut Brain,
    pool: &[Value],
    history: &[Value],
    upcoming: &[Value],
    similar: &[String],
    k: &Knobs,
    searching: bool,
    day: u32,
    rng: &mut fastrand::Rng,
) -> (Vec<Value>, Vec<Row>) {
    for m in history.iter().chain(upcoming) {
        // the copy taken when it was queued: older than what the index may know
        if brain.index.get(text(&m["id"])).is_none() {
            brain.index.upsert(m, day);
        }
    }
    for m in pool.iter().filter(|m| !bare(m)) {
        brain.index.upsert(m, day);
    }
    weigh(brain, pool, history, upcoming, similar, k, searching, day, rng)
}

/// `pick` once the index knows every song: the picks, and what was weighed.
#[allow(clippy::too_many_arguments)]
fn weigh(
    brain: &Brain,
    pool: &[Value],
    history: &[Value],
    upcoming: &[Value],
    similar: &[String],
    k: &Knobs,
    searching: bool,
    day: u32,
    rng: &mut fastrand::Rng,
) -> (Vec<Value>, Vec<Row>) {
    let ix = &brain.index;
    let tail = tail(ix, history, upcoming);
    let mut tmp = Session::default();
    let session = taste_now(brain, &tail, &mut tmp, k);
    let heard = &tail[..tail.len().min(history.len())];
    let lang = seed_lang(ix, heard);
    let anchor_song = anchor(upcoming).or_else(|| anchor(history));
    let anchored = anchor_song.and_then(|m| ix.get(text(&m["id"])));
    // the energy is held to the listener's own song even after a pick caught them: from catch to catch it would climb
    let chosen_sound = history.iter().chain(upcoming).rev().find(|m| own(m)).and_then(|m| ix.get(text(&m["id"]))).and_then(|s| s.sound);
    // genres of the last 3 songs heard and of the last one queued (the batch follows on from it): where the music is
    // now. Heard songs anchor it, so a long queue cannot walk it away genre by genre.
    let mut context: Vec<u32> = heard.iter().rev().take(3).chain(tail.last()).flat_map(|s| s.genres.iter().copied()).collect();
    context.sort_unstable();
    context.dedup();
    // the same songs for how alike they sound and feel
    let feel = Feel::of(ix);
    let now: Vec<&Song> = heard.iter().rev().take(3).chain(tail.last()).chain(anchored.as_ref()).copied().collect();
    let moods = feel.context(&now);
    let rank: HashMap<&str, usize> = similar.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
    let similar_w = if searching { 0.5 } else { 1.0 };
    let smooth = 2.0 * f64::from(k.smooth.clamp(0, 100)) / 100.0;

    let have: HashSet<&str> = history.iter().chain(upcoming).map(|m| text(&m["id"])).collect();
    struct C<'a> {
        song: &'a Value,
        s: &'a Song,
        artists: Vec<u32>,
        /// every part but flow and genre, which depend on the song before
        fixed: Parts,
        /// closest genre to where the music is now (see `context`)
        near_context: Option<f32>,
        /// closest genre to the anchor's
        near_anchor: Option<f32>,
        /// tempo and energy kept near the anchor's (see `HOLD`, `HOLD_ENERGY`)
        hold: f64,
    }
    let mut seen = HashSet::new();
    let mut cands: Vec<C> = vec![];
    for m in pool {
        let id = text(&m["id"]);
        if have.contains(id) || !seen.insert(id) {
            continue;
        }
        let Some(s) = ix.get(id) else { continue };
        let fit = session.fit(s, ix);
        let near_context = genre_near(ix, &brain.genres, s, &context);
        let near_anchor = anchored.and_then(|a| genre_near(ix, &brain.genres, s, &a.genres));
        // Navidrome's similar songs can be far off (an agent's loose guess): one far from the anchor's genre or from
        // where the music is now counts less, so it neither drifts away nor jumps back
        let close = [near_anchor, near_context].into_iter().flatten().reduce(f32::min).map_or(1.0, |g| 0.3 + 0.7 * f64::from(g));
        let parts = Parts {
            similar: rank.get(id).map_or(0.0, |&r| close * similar_w * (1.0 - 0.6 * r as f64 / similar.len().max(1) as f64)),
            fit: 0.7 * f64::from(fit),
            genre: 0.0,
            lang: lang_part(ix, s, lang, k),
            flow: 0.0,
            feel: 0.0,
            taste: if s.starred { 0.3 } else { 0.0 } + if s.rating > 0 { 0.15 * (f64::from(s.rating) - 3.0) } else { 0.0 },
            recent: repeat_penalty(days_ago(s, day), k),
        };
        let hold = anchored.map_or(0.0, |a| {
            // also while they look for something else: skipping calm songs is not asking for loud ones
            let energy = chosen_sound.zip(s.sound).map_or(0.0, |(x, y)| energy_gap(y.energy - x.energy, HOLD_ENERGY_MAX));
            HOLD * tempo_gap(a, s, 0.15, 0.25) + HOLD_ENERGY * energy
        });
        cands.push(C { song: m, s, artists: performers(ix, s), fixed: parts, near_context, near_anchor, hold });
    }

    let mut per_artist: HashMap<u32, i32> = HashMap::new();
    for s in tail[tail.len().saturating_sub(10 + upcoming.len())..].iter() {
        for a in performers(ix, s) {
            *per_artist.entry(a).or_default() += 1;
        }
    }
    let temperature = if searching { SEARCH_TEMPERATURE } else { TEMPERATURE };
    let mut used = vec![false; cands.len()];
    let mut parts: Vec<Parts> = cands.iter().map(|c| c.fixed).collect();
    let mut chosen: Vec<usize> = vec![];
    let mut prev: Option<&Song> = tail.last().copied();
    // one song at a time, each after the one before: the flow is from song to song
    while chosen.len() < k.batch.max(0) as usize {
        for (i, c) in cands.iter().enumerate() {
            parts[i].flow = smooth * (prev.map_or(0.0, |p| flow(p, c.s)) + c.hold);
            parts[i].genre = genre_part(ix, &brain.genres, c.near_context, c.near_anchor, prev, c.s);
            parts[i].feel = feel.part(c.s, prev, &now, &moods);
        }
        let ok = |i: usize| !used[i] && cands[i].artists.iter().all(|a| *per_artist.get(a).unwrap_or(&0) < k.artist_max);
        let idx: Vec<usize> = (0..cands.len()).filter(|&i| ok(i)).collect();
        if idx.is_empty() {
            break;
        }
        let score = |i: usize| parts[i].total();
        let max = idx.iter().map(|&i| score(i)).fold(f64::MIN, f64::max);
        let ws: Vec<f64> = idx.iter().map(|&i| ((score(i) - max) / temperature).exp()).collect();
        let mut r = rng.f64() * ws.iter().sum::<f64>();
        let mut pick = idx[idx.len() - 1];
        for (j, wt) in ws.iter().enumerate() {
            if r < *wt {
                pick = idx[j];
                break;
            }
            r -= wt;
        }
        used[pick] = true;
        for a in &cands[pick].artists {
            *per_artist.entry(*a).or_default() += 1;
        }
        chosen.push(pick);
        prev = Some(cands[pick].s);
    }
    // the rows show each pick's flow after the song before it, the others' after the last song before the picks
    let mut final_parts: Vec<Parts> = cands.iter().map(|c| c.fixed).collect();
    for (i, c) in cands.iter().enumerate() {
        final_parts[i].flow = smooth * (tail.last().map_or(0.0, |p| flow(p, c.s)) + c.hold);
        final_parts[i].genre = genre_part(ix, &brain.genres, c.near_context, c.near_anchor, tail.last().copied(), c.s);
        final_parts[i].feel = feel.part(c.s, tail.last().copied(), &now, &moods);
    }
    let mut before = tail.last().copied();
    for &i in &chosen {
        final_parts[i].flow = smooth * (before.map_or(0.0, |p| flow(p, cands[i].s)) + cands[i].hold);
        final_parts[i].genre = genre_part(ix, &brain.genres, cands[i].near_context, cands[i].near_anchor, before, cands[i].s);
        final_parts[i].feel = feel.part(cands[i].s, before, &now, &moods);
        before = Some(cands[i].s);
    }

    let mut place: Vec<Option<usize>> = vec![None; cands.len()];
    for (n, &i) in chosen.iter().enumerate() {
        place[i] = Some(n + 1);
    }
    // the state page shows the best ROWS and every pick: enough to see why, cheap enough for every pick
    const ROWS: usize = 200;
    let mut order: Vec<usize> = (0..cands.len()).collect();
    order.sort_by(|&a, &b| final_parts[b].total().total_cmp(&final_parts[a].total()));
    let mut rows = Vec::with_capacity(ROWS.min(cands.len()) + chosen.len());
    for (n, &i) in order.iter().enumerate() {
        let c = &cands[i];
        if n >= ROWS && place[i].is_none() {
            continue;
        }
        let p = final_parts[i];
        rows.push(Row {
            id: c.s.id.clone(),
            title: text(&c.song["title"]).to_string(),
            artist: text(&c.song["artist"]).to_string(),
            total: p.total(),
            similar: p.similar,
            fit: p.fit,
            genre: p.genre,
            lang: p.lang,
            flow: p.flow,
            feel: p.feel,
            taste: p.taste,
            recent: p.recent,
            bpm: c.s.sound.map_or(f32::from(c.s.bpm), |x| x.bpm),
            energy: c.s.sound.map_or(-1.0, |x| x.energy),
            last_played_days: days_ago(c.s, day),
            picked: place[i],
        });
    }
    (chosen.iter().map(|&i| cands[i].song.clone()).collect(), rows)
}

/// Ids from the index worth adding to the pool, for when Navidrome's similar songs run short or are in another
/// language: the EXTRA songs that fit this sitting, its language and genres best (a little chance among close ones). They go
/// into the pool bare ({"id"}); only the picked ones are fetched. None when the index is empty. Songs already queued
/// and artists already at the cap (counting `upcoming`) are left out.
pub fn extra_ids(brain: &Brain, history: &[Value], upcoming: &[Value], k: &Knobs, day: u32, rng: &mut fastrand::Rng) -> Vec<String> {
    let ix = &brain.index;
    if ix.is_empty() {
        return vec![];
    }
    let mut per_artist: HashMap<u32, i32> = HashMap::new();
    for s in tail(ix, &history[history.len().saturating_sub(10)..], upcoming) {
        for a in performers(ix, s) {
            *per_artist.entry(a).or_default() += 1;
        }
    }
    let tail = tail(ix, history, &[]);
    let mut tmp = Session::default();
    let session = taste_now(brain, &tail, &mut tmp, k);
    let lang = seed_lang(ix, &tail);
    // songs that sound and feel like the last ones heard come in too, not only the ones Navidrome calls similar
    let feel = Feel::of(ix);
    let anchored = anchor(upcoming).or_else(|| anchor(history)).and_then(|m| ix.get(text(&m["id"])));
    let now: Vec<&Song> = tail.iter().rev().take(4).chain(anchored.as_ref()).copied().collect();
    let moods = feel.context(&now);
    // and near their genres: a sitting of a few songs in one language fits every song in it, game music too
    let context: Vec<u32> = tail.iter().rev().take(3).flat_map(|s| s.genres.iter().copied()).collect::<HashSet<_>>().into_iter().collect();
    let mut near_context = nearness(ix, &brain.genres, &context);
    let mut near_anchor = nearness(ix, &brain.genres, anchored.map_or(&[], |a| &a.genres));
    let have: HashSet<&str> = history.iter().chain(upcoming).map(|m| text(&m["id"])).collect();
    let mut all: Vec<(f64, &str)> = ix
        .songs
        .iter()
        .filter(|s| !have.contains(s.id.as_str()) && !brain.gone.contains(&s.id))
        .filter(|s| s.artists.iter().all(|a| *per_artist.get(a).unwrap_or(&0) < k.artist_max)) // "nobody" is never counted
        .map(|s| {
            let v = f64::from(session.fit(s, ix)) + lang_part(ix, s, lang, k) + repeat_penalty(days_ago(s, day), k) + feel.part(s, now.first().copied(), &now, &moods)
                + genre_part(ix, &brain.genres, near_context(s), near_anchor(s), None, s);
            (v + 0.2 * rng.f64(), s.id.as_str())
        })
        .collect();
    const EXTRA: usize = 40;
    let n = EXTRA;
    if all.len() > n {
        all.select_nth_unstable_by(n, |a, b| b.0.total_cmp(&a.0));
        all.truncate(n);
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, id)| id.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use index::Sound;
    use serde_json::json;

    const DAY: u32 = 20_000;

    pub(super) fn brain() -> Brain {
        let d = std::env::temp_dir().join(format!("re-la-djpick-{}-{}", std::process::id(), fastrand::u64(..)));
        Brain::open(&d.join("cache"), &d.join("data"))
    }

    fn song(id: &str, title: &str, artist: &str, genre: &str) -> Value {
        json!({"id": id, "title": title, "artist": artist, "genre": genre, "playCount": 5, "created": "2020-01-01T00:00:00Z"})
    }

    fn kn(language: i32, batch: i32) -> Knobs {
        Knobs { language, batch, ..Knobs::default() }
    }

    fn ids(v: &[Value]) -> Vec<String> {
        v.iter().map(|m| m["id"].as_str().unwrap().to_string()).collect()
    }

    // Close to what played a few songs ago is not enough: far from the song just before, the genre part drops.
    #[test]
    fn genre_follows_the_song_before() {
        let mut b = brain();
        b.genres = b.genres_later()();
        for (id, g) in [("metal", "Heavy Metal"), ("game", "Video Game Music"), ("thrash", "Heavy Metal")] {
            b.index.upsert(&song(id, id, id, g), DAY);
        }
        let (ix, gs) = (&b.index, &b.genres);
        let s = |id: &str| ix.get(id).unwrap();
        let context = genre_near(ix, gs, s("thrash"), &s("metal").genres);
        let after_metal = genre_part(ix, gs, context, None, Some(s("metal")), s("thrash"));
        let after_game = genre_part(ix, gs, context, None, Some(s("game")), s("thrash"));
        assert!(after_game < after_metal - 0.3, "{after_game} vs {after_metal}");
        assert_eq!(genre_part(ix, gs, None, None, None, s("thrash")), 0.0);
    }

    // 8 Turkish artists: songs without Turkish letters are recognised through the artist's other song.
    #[test]
    fn language_sticks() {
        let mut pool = vec![];
        for a in 0..8 {
            let artist = format!("TR Artist {a}");
            pool.push(song(&format!("tr{a}x"), "Şarkı", &artist, "Pop"));
            pool.push(song(&format!("tr{a}y"), "Gel", &artist, "Pop"));
        }
        for i in 0..40 {
            pool.push(song(&format!("en{i}"), "Song", &format!("EN Artist {i}"), "Pop"));
        }
        let history = vec![song("seed", "Şımarık", "Tarkan", "Pop")];
        let mut rng = fastrand::Rng::with_seed(42);
        let mut b = brain();
        let picked = pick(&mut b, &pool, &history, &[], &[], &kn(100, 10), false, DAY, &mut rng);
        assert_eq!(picked.len(), 10);
        let mut per_artist: HashMap<String, i32> = HashMap::new();
        for m in &picked {
            assert!(m["id"].as_str().unwrap().starts_with("tr"), "{m}");
            let n = per_artist.entry(m["artist"].as_str().unwrap().into()).or_default();
            *n += 1;
            assert!(*n <= 2);
        }
        assert_eq!(ids(&picked).iter().collect::<HashSet<_>>().len(), 10);
        // already queued songs are never picked again
        assert!(pick(&mut b, &history, &history, &[], &[], &kn(100, 10), false, DAY, &mut rng).is_empty());
    }

    // Navidrome's order is the backbone: with nothing else to tell songs apart, its first songs come first
    // Navidrome's similar songs far from the listener's own last song (the anchor) count less, and being near the
    // anchor's genre counts in the genre part; the DJ's own picks are never the anchor.
    #[test]
    fn anchor_holds() {
        let mut b = brain();
        b.genres = b.genres_later()();
        let mut history = vec![song("a", "S", "A", "Trip Hop"), song("d", "S", "D", "Trip Hop")];
        history[1]["dj"] = true.into();
        let mut pool: Vec<Value> = (0..6).map(|i| song(&format!("c{i}"), "S", &format!("C{i}"), "Cabaret")).collect();
        pool.extend((0..6).map(|i| song(&format!("t{i}"), "S", &format!("T{i}"), "Trip Hop")));
        let similar = ids(&pool); // the cabaret songs first
        let trip: usize = (0..40)
            .map(|seed| {
                let p = pick(&mut b, &pool, &history, &[], &similar, &kn(0, 3), false, DAY, &mut fastrand::Rng::with_seed(seed));
                ids(&p).iter().filter(|id| id.starts_with('t')).count()
            })
            .sum();
        assert!(trip >= 100, "{trip}/120 trip hop");
        let (ix, gs) = (&b.index, &b.genres);
        let c = ix.get("c0").unwrap();
        assert!(genre_part(ix, gs, Some(1.0), Some(0.0), None, c) < genre_part(ix, gs, Some(1.0), None, None, c) - 0.3);
        let q = [song("x", "S", "X", "G"), json!({"id": "y", "dj": true}), json!({"id": "z", "auto": true})];
        assert_eq!(anchor(&q).unwrap()["id"], "x");
        assert_eq!(seed(&q, 0).unwrap()["id"], "x");
        assert_eq!(seed(&q, 1).unwrap()["id"], "z");
        // a pick that caught a searching listener is where they want to be
        let q = [song("x", "S", "X", "G"), json!({"id": "y", "dj": true, "caught": true}), json!({"id": "z", "dj": true})];
        assert_eq!(anchor(&q).unwrap()["id"], "y");
    }

    // after a DJ pick a little faster than the listener's song, a pick as far back towards it wins over one as far on
    #[test]
    fn tempo_holds_to_anchor() {
        let mut b = brain();
        let mut history = vec![song("a", "S", "A", "Qqg"), song("d", "S", "D", "Qqg")];
        history[1]["dj"] = true.into();
        let mut pool: Vec<Value> = (0..6).map(|i| song(&format!("s{i}"), "S", &format!("S{i}"), "Qqg")).collect();
        pool.extend((0..6).map(|i| song(&format!("f{i}"), "S", &format!("F{i}"), "Qqg")));
        for m in history.iter().chain(&pool) {
            b.index.upsert(m, DAY);
        }
        let set = |b: &mut Brain, id: &str, bpm: f32| b.index.set_sound(id, Sound { bpm, energy: 0.5, intro: 0.5, outro: 0.5, steady: 1.0, ..Sound::default() });
        set(&mut b, "a", 80.0);
        set(&mut b, "d", 92.0);
        for i in 0..6 {
            set(&mut b, &format!("s{i}"), 82.0); // 11 % back
            set(&mut b, &format!("f{i}"), 103.0); // 11 % on
        }
        let back: usize = (0..40)
            .map(|seed| {
                let p = pick(&mut b, &pool, &history, &[], &[], &kn(0, 1), false, DAY, &mut fastrand::Rng::with_seed(seed));
                ids(&p).iter().filter(|id| id.starts_with('s')).count()
            })
            .sum();
        assert!(back >= 30, "{back}/40 back towards the anchor");
    }

    // Navidrome's first songs are loud, the listener's own is calm: calm ones win, also while the listener skips on
    // looking for something else (skipping calm songs is not asking for loud ones)
    #[test]
    fn energy_holds_to_anchor_also_searching() {
        let mut b = brain();
        let history = vec![song("a", "S", "A", "Qqg"), json!({"id": "d", "title": "S", "artist": "D", "genre": "Qqg", "dj": true})];
        let mut pool: Vec<Value> = (0..6).map(|i| song(&format!("l{i}"), "S", &format!("L{i}"), "Qqg")).collect();
        pool.extend((0..6).map(|i| song(&format!("c{i}"), "S", &format!("C{i}"), "Qqg")));
        for m in history.iter().chain(&pool) {
            b.index.upsert(m, DAY);
        }
        // the picks have climbed half way already: from there loud is as near as calm
        for (id, e) in [("a", 0.2), ("d", 0.5)].into_iter().map(|(i, e)| (i.to_string(), e)).chain((0..6).flat_map(|i| [(format!("l{i}"), 0.75), (format!("c{i}"), 0.25)])) {
            b.index.set_sound(&id, Sound { bpm: 100.0, energy: e, intro: 0.5, outro: 0.5, ..Sound::default() });
        }
        let similar = ids(&pool);
        let mut caught = history.clone();
        caught[1]["caught"] = true.into();
        let mut calm = |history: &[Value], searching: bool| -> usize {
            (0..40)
                .map(|seed| {
                    let p = pick(&mut b, &pool, history, &[], &similar, &kn(0, 1), searching, DAY, &mut fastrand::Rng::with_seed(seed));
                    ids(&p).iter().filter(|id| id.starts_with('c')).count()
                })
                .sum()
        };
        let n = calm(&history, false);
        assert!(n >= 38, "{n}/40 calm");
        let n = calm(&history, true);
        assert!(n >= 34, "{n}/40 calm while searching");
        let n = calm(&caught, false);
        assert!(n >= 38, "{n}/40 calm after a louder pick caught them: the energy stays with their own song");
    }

    #[test]
    fn similar_order_leads() {
        let history = vec![song("h", "S", "H", "Qqg")];
        let pool: Vec<Value> = (0..20).map(|i| song(&format!("p{i}"), "S", &format!("A{i}"), "Qqg")).collect();
        let similar: Vec<String> = (0..20).map(|i| format!("p{i}")).collect();
        let mut b = brain();
        let mut top = 0;
        for seed in 0..50 {
            let p = pick(&mut b, &pool, &history, &[], &similar, &kn(0, 5), false, DAY, &mut fastrand::Rng::with_seed(seed));
            top += ids(&p).iter().filter(|id| id[1..].parse::<usize>().unwrap() < 8).count();
        }
        assert!(top >= 190, "{top}/250 from the first 8");
    }

    #[test]
    fn recent_penalty() {
        let history = vec![song("h", "S", "H", "Qqg")];
        let mut a = song("a", "S", "A", "Qqg");
        a["played"] = "2024-10-03T10:00:00Z".into(); // the day before DAY
        let pool = vec![a, song("b", "S", "B", "Qqg")];
        let mut b = brain();
        let mut rng = fastrand::Rng::with_seed(5);
        let n = (0..400).filter(|_| pick(&mut b, &pool, &history, &[], &[], &kn(0, 1), false, DAY, &mut rng)[0]["id"] == "a").count();
        assert!(n < 20, "{n}");
    }

    // an artist already twice among the recent and upcoming songs gets no third
    #[test]
    fn recent_artist_capped() {
        let history: Vec<Value> = (0..8).map(|i| song(&format!("h{i}"), "S", &format!("H{i}"), "Qqg")).chain([song("z1", "S", "Z", "Qqg")]).collect();
        let upcoming = vec![song("z2", "S", "Z", "Qqg")];
        let pool: Vec<Value> = (0..5).map(|i| song(&format!("z{}", i + 3), "S", "Z", "Qqg")).chain((0..5).map(|i| song(&format!("o{i}"), "S", &format!("O{i}"), "Qqx"))).collect();
        let mut b = brain();
        let mut rng = fastrand::Rng::with_seed(8);
        for _ in 0..50 {
            let p = pick(&mut b, &pool, &history, &upcoming, &[], &kn(0, 3), false, DAY, &mut rng);
            assert!(p.iter().all(|m| m["artist"] != "Z"), "{p:?}");
        }
    }

    // "Various Artists" is nobody in particular; "A" counts through the artists list whatever the label says
    #[test]
    fn cap_by_performer() {
        let mut b = brain();
        let va: Vec<Value> = (0..6).map(|i| song(&format!("v{i}"), "S", "Various Artists", "Qqg")).collect();
        let p = pick(&mut b, &va, &[], &[], &[], &kn(0, 6), false, DAY, &mut fastrand::Rng::with_seed(2));
        assert_eq!(p.len(), 6);
        let feat = |id: &str, label: &str| json!({"id": id, "artist": label, "artists": [{"name": "A"}, {"name": "B"}], "genre": "Qqg"});
        let history = vec![feat("h1", "A"), feat("h2", "A feat. B")];
        let pool = vec![feat("c1", "B feat. A"), song("o1", "S", "O", "Qqg")];
        for seed in 0..20 {
            let p = pick(&mut b, &pool, &history, &[], &[], &kn(0, 2), false, DAY, &mut fastrand::Rng::with_seed(seed));
            assert_eq!(ids(&p), ["o1"]);
        }
    }

    // the copy in the queue is older than what the index knows
    #[test]
    fn history_keeps_index() {
        let mut b = brain();
        b.index.upsert(&json!({"id": "h", "userRating": 4, "created": "2020-01-01T00:00:00Z"}), DAY);
        pick(&mut b, &[], &[json!({"id": "h", "userRating": 1})], &[], &[], &kn(0, 1), false, DAY, &mut fastrand::Rng::new());
        let s = b.index.get("h").unwrap();
        assert_eq!((s.rating, s.created_day < DAY - 100), (4, true));
    }

    #[test]
    fn no_genre_songs() {
        let pool: Vec<Value> = (0..30).map(|i| json!({"id": format!("p{i}"), "title": "S", "artist": format!("A{i}")})).collect();
        let mut b = brain();
        let p = pick(&mut b, &pool, &[json!({"id": "h"})], &[], &[], &kn(80, 10), false, DAY, &mut fastrand::Rng::with_seed(1));
        assert_eq!(p.len(), 10);
    }

    #[test]
    fn extra_ids_fit_and_skip_history() {
        let mut b = brain();
        for i in 0..5000 {
            b.index.upsert(&song(&format!("o{i}"), "S", &format!("A{}", i % 300), "Rock"), DAY);
        }
        for i in 0..10 {
            b.index.upsert(&song(&format!("j{i}"), "S", &format!("J{i}"), "Qqjazz"), DAY);
        }
        let history: Vec<Value> = (0..5).map(|i| song(&format!("j{i}"), "S", &format!("J{i}"), "Qqjazz")).collect();
        let x = extra_ids(&b, &history, &[], &kn(0, 10), DAY, &mut fastrand::Rng::with_seed(2));
        assert_eq!(x.len(), 40);
        assert!(x.iter().filter(|id| id.starts_with('j')).count() == 5, "{x:?}");
        assert!(x.iter().all(|id| !["j0", "j1", "j2", "j3", "j4"].contains(&id.as_str())));
        b.gone.insert("j5".into());
        assert!(!extra_ids(&b, &history, &[], &kn(0, 10), DAY, &mut fastrand::Rng::with_seed(2)).contains(&"j5".to_string()), "gone");
        assert!(extra_ids(&brain(), &history, &[], &kn(0, 10), DAY, &mut fastrand::Rng::with_seed(2)).is_empty());
    }

    // After a few songs in one language and decade every such song fits the sitting fully: the genre still tells them apart
    #[test]
    fn extra_ids_stay_near_the_genre() {
        let mut b = brain();
        let song = |id: String, artist: String, genre: &str| json!({"id": id, "title": "Şarkı", "artist": artist, "genre": genre, "year": 2001});
        for i in 0..60 {
            b.index.upsert(&song(format!("g{i}"), format!("G{i}"), "Video Game Music"), DAY);
            b.index.upsert(&song(format!("r{i}"), format!("R{i}"), "Hard Rock"), DAY);
        }
        let history: Vec<Value> = (0..5).map(|i| song(format!("h{i}"), format!("H{i}"), "Heavy Metal")).collect();
        for m in &history {
            b.index.upsert(m, DAY);
        }
        b.genres = b.genres_later()();
        for m in &history {
            let s = b.index.get(text(&m["id"])).unwrap().clone();
            b.session.hear(&s, listen::Heard::Full, 1e6, 1.0, &b.genres, &b.index, &kn(50, 5));
        }
        let x = extra_ids(&b, &history, &[], &kn(50, 5), DAY, &mut fastrand::Rng::with_seed(3));
        let near = x.iter().filter(|id| id.starts_with('r')).count();
        assert!(x.len() == 40 && near >= 38, "{near}/{} near", x.len());
    }

    // 50 000 songs: picking stays under 20 ms, the index file under 16 MB, the genre build under 500 ms.
    // cargo test --offline -p rela-core --release budget_50k -- --ignored --nocapture
    #[test]
    #[ignore]
    fn budget_50k() {
        use std::time::Instant;
        let mut b = brain();
        let genre = |i: usize| format!("Genre {}", i % 300);
        for i in 0..50_000 {
            let gs: Vec<Value> = (0..1 + i % 3).map(|k| json!({"name": genre(i + k * 7)})).collect();
            b.index.upsert(
                &json!({"id": format!("song-{i:08}-abcdef"), "artist": format!("Artist {}", i % 5000), "albumId": format!("al{}", i / 10),
                    "genres": gs, "year": 1960 + i % 60, "playCount": i % 40, "created": "2023-05-01T00:00:00Z"}),
                DAY,
            );
            b.index.set_sound(&format!("song-{i:08}-abcdef"), Sound { bpm: 80.0 + (i % 90) as f32, key: (i % 24) as u8 + 1, energy: 0.5, intro: 0.4, outro: 0.4, ..Sound::default() });
        }
        let t = Instant::now();
        b.genres = b.genres_later()();
        let build = t.elapsed();
        b.index.save().unwrap();
        let size = std::fs::metadata(b.index.path()).unwrap().len();
        let history: Vec<Value> = (0..5).map(|i| json!({"id": format!("song-{i:08}-abcdef")})).collect();
        let pool: Vec<Value> = (100..250).map(|i| json!({"id": format!("song-{i:08}-abcdef"), "artist": format!("Artist {}", i % 5000)})).collect();
        let similar: Vec<String> = (100..150).map(|i| format!("song-{i:08}-abcdef")).collect();
        let mut rng = fastrand::Rng::with_seed(1);
        let mut times: Vec<f64> = (0..20)
            .map(|_| {
                let t = Instant::now();
                let x = extra_ids(&b, &history, &[], &kn(80, 10), DAY, &mut rng);
                let p = pick(&mut b, &pool, &history, &[], &similar, &kn(80, 10), false, DAY, &mut rng);
                assert!(p.len() == 10 && !x.is_empty());
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("genres build {build:?}, index file {:.1} MB, pick+extra median {:.2} ms (max {:.2})", size as f64 / 1e6, times[10], times[19]);
        assert!(times[10] < 20.0, "pick median {} ms", times[10]);
        assert!(size < 16_000_000, "index {size} bytes"); // ~280 bytes a song with its sound
        assert!(build.as_millis() < 500, "genres {build:?}");
    }

    #[test]
    fn repeat_days_tiers() {
        let k = |repeat_days| Knobs { repeat_days, ..Knobs::default() };
        assert_eq!(repeat_penalty(Some(2), &k(7)), -1.0);
        assert_eq!(repeat_penalty(Some(3), &k(7)), -0.4);
        assert_eq!(repeat_penalty(Some(7), &k(7)), 0.0);
        assert_eq!(repeat_penalty(None, &k(10)), 0.0);
    }

    #[test]
    fn camelot() {
        assert!(keys_mix(8, 8) && keys_mix(8, 9) && keys_mix(12, 1) && keys_mix(8, 20));
        assert!(!keys_mix(8, 10) && !keys_mix(8, 21) && !keys_mix(0, 8));
    }

    #[test]
    fn flow_parts() {
        let s = |bpm: f32, energy: f32| Song { sound: Some(Sound { bpm, key: 0, energy, intro: energy, outro: energy, ..Sound::default() }), ..Song::default() };
        assert_eq!(flow(&s(120.0, 0.5), &s(120.0, 0.5)), 0.0);
        assert!(flow(&s(120.0, 0.5), &s(60.0, 0.5)) > -0.2, "half time is close");
        assert!(flow(&s(120.0, 0.5), &s(90.0, 0.5)) <= -0.79, "25 % apart");
        let wandering = Song { sound: Some(Sound { bpm: 90.0, energy: 0.5, intro: 0.5, outro: 0.5, steady: 0.2, ..Sound::default() }), ..Song::default() };
        assert!(flow(&s(120.0, 0.5), &wandering) > -0.4, "a wandering tempo counts less");
        let up = flow(&s(100.0, 0.2), &s(100.0, 0.5));
        let down = flow(&s(100.0, 0.5), &s(100.0, 0.2));
        assert!(up < down && down < -0.5, "{up} {down}");
        // a loud entrance is not hidden by a quieter song overall
        let edge = |energy: f32, intro: f32, outro: f32| Song { sound: Some(Sound { bpm: 100.0, key: 0, energy, intro, outro, ..Sound::default() }), ..Song::default() };
        assert!(flow(&edge(0.95, 0.5, 0.1), &edge(0.05, 0.7, 0.3)) < -0.6);
        // only Navidrome's BPM tags: tempo still counts
        let tag = |bpm: u16| Song { bpm, ..Song::default() };
        assert!(flow(&tag(120), &tag(150)) < -0.5);
        assert_eq!(flow(&tag(0), &tag(150)), 0.0);
    }

    #[test]
    fn parts_total() {
        let p = Parts { similar: 0.8, fit: 0.5, genre: 0.4, lang: 0.96, flow: -0.3, feel: 0.1, taste: 0.3, recent: -0.4 };
        assert!((p.total() - 2.36).abs() < 1e-9);
    }

    #[test]
    fn rows_add_up() {
        let pool: Vec<Value> = (0..20).map(|i| song(&format!("p{i}"), "S", &format!("A{i}"), "Qqg")).collect();
        let history = vec![song("h", "Seed Song", "H", "Qqg")];
        let mut b = brain();
        let similar: Vec<String> = vec!["p0".into(), "p1".into()];
        let (p, w) = pick_weighed(&mut b, &pool, &history, &[], &similar, &kn(0, 5), false, DAY, &mut fastrand::Rng::with_seed(6));
        assert_eq!(p.len(), 5);
        assert!(p.iter().all(|m| m["djWhy"].is_null()), "{p:?}");
        let rows = serde_json::to_value(&w).unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 20);
        let mut places: Vec<i64> = rows.iter().filter_map(|r| r["picked"].as_i64()).collect();
        places.sort();
        assert_eq!(places, [1, 2, 3, 4, 5]);
        for r in rows {
            let sum: f64 = ["similar", "fit", "genre", "lang", "flow", "taste", "recent"].iter().map(|k| r[k].as_f64().unwrap()).sum();
            assert!((sum - r["total"].as_f64().unwrap()).abs() < 1e-9, "{r}");
        }
        // the picks come in their playing order
        let first = rows.iter().find(|r| r["picked"] == 1).unwrap();
        assert_eq!(first["id"], p[0]["id"]);
    }
}
