//! The player logic against a fake deck, a fake relay and canned Subsonic answers.
use super::*;
use crate::dj::Knobs;
use crate::sync::SyncEvent;
use md5::Digest;
use crate::settings::{JsonSettings, Settings};
use crate::subsonic::Failure;
use crate::queue::MAX_QUEUE;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;

/// "id" of a stream URL, else the URL (stations).
fn id_of_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.query_pairs().find(|(k, _)| k == "id").map(|(_, v)| v.to_string()))
        .unwrap_or_else(|| url.to_string())
}

struct FakeDeck {
    i: usize,
    log: Log,
}

impl FakeDeck {
    fn push(&self, s: String) {
        self.log.lock().unwrap().push(format!("{} {s}", self.i));
    }
}

impl Deck for FakeDeck {
    fn load(&mut self, url: &str, paused: bool, gain: f64) {
        let from = url.split_once("&timeOffset=").map_or(String::new(), |(_, s)| format!(" from {s}"));
        let gain = if gain == 0.0 { String::new() } else { format!(" gain={gain}") };
        self.push(format!("load {}{from} paused={paused}{gain}", id_of_url(url)));
    }
    fn append(&mut self, url: &str, gain: f64) {
        let gain = if gain == 0.0 { String::new() } else { format!(" gain={gain}") };
        self.push(format!("append {}{gain}", id_of_url(url)));
    }
    fn set_gain(&mut self, gain: f64) {
        self.push(format!("gain {gain}"));
    }
    fn clear_appended(&mut self) {
        self.push("clear".into());
    }
    fn drop_first(&mut self) {
        self.push("drop_first".into());
    }
    fn set_paused(&mut self, paused: bool) {
        self.push(format!("pause {paused}"));
    }
    fn seek(&mut self, s: f64) {
        self.push(format!("seek {s:.1}"));
    }
    fn set_volume(&mut self, v: f64) {
        self.push(format!("volume {v:.1}"));
    }
    fn set_speed(&mut self, s: f64) {
        self.push(format!("speed {s}"));
    }
    fn stop(&mut self) {
        self.push("stop".into());
    }
    fn set_exclusive(&mut self, on: bool) {
        self.push(format!("exclusive {on}"));
    }
    fn set_audio_device(&mut self, name: &str) {
        self.push(format!("device {name}"));
    }
}

#[derive(Default)]
struct SyncState {
    following: String,
    listeners: bool,
    now: f64,
    published: Vec<Map<String, Value>>,
    sent: Vec<(String, Value)>,
    started: Vec<String>,
    stopped: Vec<bool>,
    unfollowed: bool,
}

#[derive(Clone, Default)]
struct FakeSync(Arc<Mutex<SyncState>>);

impl SyncPort for FakeSync {
    fn following(&self) -> String {
        self.0.lock().unwrap().following.clone()
    }
    fn has_listeners(&self) -> bool {
        self.0.lock().unwrap().listeners
    }
    fn now(&self) -> f64 {
        self.0.lock().unwrap().now
    }
    fn publish(&self, state: Map<String, Value>) {
        self.0.lock().unwrap().published.push(state);
    }
    fn send(&self, op: &str, args: Value) {
        self.0.lock().unwrap().sent.push((op.into(), args));
    }
    fn start(&self, url: String, _user: String, _token: String, _salt: String) {
        self.0.lock().unwrap().started.push(url);
    }
    fn unfollow(&self) {
        self.0.lock().unwrap().unfollowed = true;
    }
    fn stop(&self, bye: bool) {
        self.0.lock().unwrap().stopped.push(bye);
    }
    fn demo(&self) {}
}

#[derive(Clone, Default)]
struct FakeStation(Arc<Mutex<Vec<String>>>);

impl StationPort for FakeStation {
    fn open(&self, home: String, stream_url: String) {
        self.0.lock().unwrap().push(format!("open {home} {stream_url}"));
    }
    fn close(&self) {
        self.0.lock().unwrap().push("close".into());
    }
}

struct T {
    c: PlayerCore,
    log: Log,
    sync: FakeSync,
    station: FakeStation,
    settings: Arc<dyn Settings>,
    dir: PathBuf,
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("re-la-player-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

impl T {
    /// A core with a saved login (not connected yet).
    fn new(name: &str) -> T {
        let dir = tmp(name);
        let settings: Arc<dyn Settings> = Arc::new(JsonSettings::open(dir.join("settings.json")));
        for (k, v) in [("url", "https://music.example.com"), ("user", "ana"), ("salt", "s4lt"), ("token", "t0ken")] {
            settings.set(k, json!(v));
        }
        T::with(name, dir, settings)
    }

    fn with(_name: &str, dir: PathBuf, settings: Arc<dyn Settings>) -> T {
        let log: Log = Arc::default();
        let sync = FakeSync::default();
        sync.0.lock().unwrap().now = 1_000_000.0;
        let station = FakeStation::default();
        let decks: [Box<dyn Deck>; 2] = [Box::new(FakeDeck { i: 0, log: log.clone() }), Box::new(FakeDeck { i: 1, log: log.clone() })];
        let mut c = PlayerCore::new(settings.clone(), dir.clone(), dir.join("data"), decks, Box::new(sync.clone()), Box::new(station.clone()));
        c.clock_ms = 1_000_000.0;
        T { c, log, sync, station, settings, dir }
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
    fn clear(&self) {
        self.log.lock().unwrap().clear();
    }
    fn has(&self, line: &str) -> bool {
        self.log().iter().any(|l| l == line)
    }
    fn ids(&self) -> Vec<String> {
        self.c.snapshot().queue.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect()
    }
    fn current(&self) -> String {
        self.c.snapshot().current["id"].as_str().unwrap_or("").to_string()
    }
    fn published(&self) -> Vec<Map<String, Value>> {
        self.sync.0.lock().unwrap().published.clone()
    }
    fn sent(&self) -> Vec<(String, Value)> {
        self.sync.0.lock().unwrap().sent.clone()
    }
    fn follow(&self, root: &str) {
        self.sync.0.lock().unwrap().following = root.into();
    }
    fn set_now(&mut self, ms: f64) {
        self.c.clock_ms = ms;
        self.sync.0.lock().unwrap().now = ms;
    }
    fn advance(&mut self, ms: f64) {
        let now = self.c.clock_ms + ms;
        self.set_now(now);
    }
    /// The active deck at pos, loaded and settled.
    fn at(&mut self, pos: f64) {
        let d = &mut self.c.decks[self.c.cur];
        d.loading = false;
        d.seeking = false;
        d.pos = pos;
    }

    /// Runs the queued jobs: Api through answer (None: the call fails), Timer only when timers is set. Loops until
    /// nothing is left, so callbacks that queue more calls are answered too.
    fn run(&mut self, timers: bool, answer: impl Fn(&str, &[(String, String)]) -> Option<Value>) -> Vec<String> {
        let mut calls = vec![];
        for _ in 0..50 {
            let jobs = self.c.take_jobs();
            if jobs.is_empty() {
                break;
            }
            for j in jobs {
                match j {
                    Job::Api { method, query, then, .. } => {
                        calls.push(format!("{method}?{}", crate::queue::encode_query(&query)));
                        let r = match answer(&method, &query) {
                            Some(v) if v["status"] == "ok" => Ok(v),
                            Some(v) => Err(Failure {
                                code: v["error"]["code"].as_i64().unwrap_or(0),
                                message: v["error"]["message"].as_str().unwrap_or("").into(),
                                http: 200,
                                net_error: String::new(),
                            }),
                            None => Err(Failure {
                                code: crate::queue::NO_SERVER,
                                message: String::new(),
                                http: 0,
                                net_error: "Connection refused".into(),
                            }),
                        };
                        then(&mut self.c, r);
                    }
                    Job::Timer { ms, then } if timers => {
                        calls.push(format!("timer {ms}"));
                        then(&mut self.c);
                    }
                    Job::Timer { ms, .. } => calls.push(format!("timer {ms} (not run)")),
                    Job::Download { id, .. } => calls.push(format!("download {id}")),
                    Job::CacheSong { query, path, .. } => {
                        calls.push(format!("cache {}", crate::queue::encode_query(&query)));
                        std::fs::write(&path, b"song").unwrap();
                        self.c.cache_done(true);
                    }
                    Job::CancelDownload => calls.push("cancel download".into()),
                    Job::Package { manifest, package, then, .. } => {
                        // no re-with with a package here: nothing comes
                        calls.push(format!("package {} {}", manifest.path(), package.path()));
                        then(&mut self.c, None);
                    }
                    Job::Work { run } => run()(&mut self.c),
                    Job::Relay { url, body, then, .. } => {
                        let path = url.path().to_string();
                        calls.push(format!("relay {path} {}", String::from_utf8_lossy(&body)));
                        let r = answer(&format!("relay {path}"), &[]).map(|v| v.to_string().into_bytes());
                        then(&mut self.c, r);
                    }
                }
            }
        }
        calls
    }
}

fn ok(body: Value) -> Option<Value> {
    let mut o = body;
    o["status"] = "ok".into();
    Some(o)
}

fn song(id: &str) -> Value {
    json!({"id": id, "title": format!("T {id}"), "artist": "A", "duration": 200, "genre": "Pop"})
}

fn songs(n: usize) -> Vec<Value> {
    (0..n).map(|i| song(&format!("s{i}"))).collect()
}

fn ids_of(state: &Map<String, Value>) -> Vec<String> {
    state["queue"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect()
}

// ---------------------------------------------------------------- Task 1: queue actions

#[test]
fn play_replaces_queue_and_loads_stream() {
    let mut t = T::new("play");
    t.c.play(songs(3), 1);
    assert_eq!(t.c.snapshot().index, 1);
    assert!(t.c.snapshot().playing);
    assert!(t.has("0 load s1 paused=false"), "{:?}", t.log());
    let p = t.published().last().cloned().unwrap();
    assert_eq!(ids_of(&p), ["s0", "s1", "s2"]);
    assert_eq!(p["index"], 1);
    assert_eq!(p["playing"], true);
    // peers get only what they need to show and play a song
    let mut extra = song("s9");
    extra["path"] = "/music/secret.flac".into();
    t.c.play(vec![extra], 0);
    assert!(t.published().last().unwrap()["queue"][0].get("path").is_none());
}

#[test]
fn stream_url_is_raw_with_login() {
    let t = T::new("stream");
    let u = t.c.stream_url("s1");
    assert!(u.starts_with("https://music.example.com/rest/stream?id=s1&format=raw&u=ana&t=t0ken&s=s4lt"), "{u}");
}

#[test]
fn following_sends_commands_instead() {
    let mut t = T::new("follow");
    t.c.play(songs(4), 0);
    let before = t.published().len();
    t.follow("root");
    t.clear();
    t.c.play(songs(2), 1);
    t.c.add(vec![song("x")], 1);
    t.c.toggle();
    t.c.next();
    t.c.prev();
    t.c.seek(5.0);
    t.c.jump(2);
    t.c.remove(0);
    t.c.move_song(0, 2);
    t.c.clear_upcoming();
    t.c.set_shuffle(true);
    t.c.set_repeat(1);
    t.c.play_station("st");
    let ops: Vec<String> = t.sent().iter().map(|(o, _)| o.clone()).collect();
    assert_eq!(ops, ["play", "add", "toggle", "next", "prev", "seek", "jump", "remove", "move", "clearUpcoming", "shuffle", "repeat", "station"]);
    let sent = t.sent();
    assert_eq!(sent[0].1["start"], 1);
    assert_eq!(sent[1].1["where"], 1);
    assert_eq!(sent[5].1, json!({"s": 5.0}));
    assert_eq!(sent[8].1, json!({"from": 0, "to": 2}));
    assert_eq!(t.ids(), ["s0", "s1", "s2", "s3"]); // the root's queue changes, not ours
    assert_eq!(t.published().len(), before);
    assert!(t.log().is_empty(), "{:?}", t.log());
}

#[test]
fn shuffle_keeps_current_first_and_off_restores() {
    let mut t = T::new("shuffle");
    t.c.play(songs(12), 3);
    t.c.set_shuffle(true);
    let ids = t.ids();
    assert_eq!(ids[..4], ["s0", "s1", "s2", "s3"]);
    assert_ne!(ids[4..], songs(12)[4..].iter().map(|s| s["id"].as_str().unwrap().to_string()).collect::<Vec<_>>());
    t.c.set_shuffle(false);
    assert_eq!(t.ids(), (0..12).map(|i| format!("s{i}")).collect::<Vec<_>>());
    // shuffle on, then play: the picked song first
    t.c.set_shuffle(true);
    t.c.play(songs(12), 5);
    assert_eq!(t.ids()[0], "s5");
    assert_eq!(t.c.snapshot().index, 0);
    assert!(t.settings.get_bool("shuffle", false));
}

#[test]
fn remove_current_reloads_same_index() {
    let mut t = T::new("remove");
    t.c.play(songs(3), 1);
    t.clear();
    t.c.remove(1);
    assert_eq!(t.ids(), ["s0", "s2"]);
    assert_eq!(t.current(), "s2");
    assert!(t.has("0 load s2 paused=false"), "{:?}", t.log());
    t.c.remove(0);
    assert_eq!(t.c.snapshot().index, 0);
    assert_eq!(t.current(), "s2");
}

#[test]
fn move_tracks_index() {
    let mut t = T::new("move");
    t.c.play(songs(5), 2);
    t.c.move_song(2, 4);
    assert_eq!((t.c.snapshot().index, t.current()), (4, "s2".into()));
    t.c.move_song(0, 4);
    assert_eq!((t.c.snapshot().index, t.current()), (3, "s2".into()));
    t.c.move_song(4, 0);
    assert_eq!((t.c.snapshot().index, t.current()), (4, "s2".into()));
    t.c.move_song(0, 1);
    assert_eq!((t.c.snapshot().index, t.current()), (4, "s2".into()));
}

#[test]
fn next_counts_skips_and_dj_drop() {
    let mut t = T::new("skips");
    t.c.set_dj(true);
    let dj = |id: &str| {
        let mut s = song(id);
        s["dj"] = true.into();
        s
    };
    t.c.play(vec![song("s0"), song("s1"), dj("d0"), dj("d1"), song("u0"), dj("d2")], 0);
    t.c.next();
    assert_eq!(t.ids(), ["s0", "s1", "d0", "d1", "u0", "d2"]);
    t.c.next(); // second skip in a row: the DJ's upcoming picks go, the listener's stay
    assert_eq!(t.current(), "d0");
    assert_eq!(t.ids(), ["s0", "s1", "d0", "u0"]);
}

#[test]
fn prev_restarts_after_3s() {
    let mut t = T::new("prev");
    t.c.play(songs(3), 1);
    t.at(10.0);
    t.c.prev();
    assert_eq!(t.current(), "s1");
    t.at(2.0);
    t.c.prev();
    assert_eq!(t.current(), "s0");
}

#[test]
fn a_swipe_plays_the_song_it_landed_on() {
    let mut t = T::new("swipe");
    t.c.play(songs(4), 1);
    t.at(10.0);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() }); // s1 ends as the finger lifts
    t.c.swipe_to(2);
    assert_eq!(t.current(), "s2", "it came on by itself: not one further");
    t.c.swipe_to(0);
    assert_eq!(t.current(), "s0", "the one before s1, not before s2");
    t.c.swipe_to(1);
    assert_eq!(t.current(), "s1");
    t.c.toggle();
    t.at(10.0);
    t.c.swipe_to(0);
    assert_eq!(t.current(), "s0", "well into the song too");
    t.c.swipe_to(4);
    assert_eq!((t.current(), t.c.snapshot().playing), ("s0".into(), false), "no such song; paused stays paused");
}

#[test]
fn a_followers_swipe_names_the_song_while_the_root_plays() {
    let mut t = T::new("swipe-follow");
    t.c.play(songs(3), 1);
    t.follow("root");
    t.c.swipe_to(2);
    t.c.swipe_to(0);
    assert_eq!(t.sent(), [("jump".into(), json!({"i": 2})), ("jump".into(), json!({"i": 0}))]);
    t.c.playing = false;
    t.c.swipe_to(2);
    t.c.swipe_to(0);
    let ops: Vec<String> = t.sent()[2..].iter().map(|(o, _)| o.clone()).collect();
    assert_eq!(ops, ["next", "seek", "prev"], "jump would start it");
}

// ---------------------------------------------------------------- Task 2: queue swap memory

#[test]
fn back_from_an_opened_song_restores_the_queue() {
    let mut t = T::new("swap1");
    t.c.set_dj(true);
    let auto = |id: &str| {
        let mut s = song(id);
        s["dj"] = true.into();
        s
    };
    t.c.play(vec![song("s0"), song("s1"), auto("d0"), song("u0"), auto("d1")], 1);
    t.c.add(vec![song("x")], 0);
    assert_eq!(t.current(), "x");
    assert_eq!(t.ids(), ["s0", "s1", "x", "u0"], "the old song's picks go, the listener's stay");
    t.c.prev();
    assert_eq!(t.current(), "s1");
    assert_eq!(t.ids(), ["s0", "s1", "d0", "u0", "d1"]);
}

#[test]
fn back_from_a_new_lists_first_song_restores() {
    let mut t = T::new("swap2");
    t.c.play(songs(3), 2);
    t.c.play(vec![song("a0"), song("a1"), song("a2")], 1);
    t.c.prev();
    assert_eq!(t.current(), "a0", "mid-list: back walks the list");
    t.c.prev();
    assert_eq!(t.current(), "s2");
    assert_eq!(t.ids(), ["s0", "s1", "s2"]);
}

#[test]
fn back_after_three_seconds_restarts_the_opened_song() {
    let mut t = T::new("swap3");
    t.c.play(songs(2), 0);
    t.c.add(vec![song("x")], 0);
    t.at(10.0);
    t.c.prev();
    assert_eq!(t.current(), "x");
    t.at(1.0);
    t.c.prev();
    assert_eq!(t.current(), "s0");
}

#[test]
fn an_edit_forgets_the_swap() {
    type Edit = fn(&mut PlayerCore);
    let edits: [(&str, Edit); 5] = [
        ("add at the end", |c| c.add(vec![song("y")], 2)),
        ("remove", |c| c.remove(2)),
        ("move", |c| c.move_song(0, 2)),
        ("clear upcoming", |c| c.clear_upcoming()),
        ("shuffle", |c| c.set_shuffle(true)),
    ];
    for (what, edit) in edits {
        let mut t = T::new(&format!("swap-edit-{}", what.replace(' ', "-")));
        t.c.play(songs(2), 0);
        t.c.add(vec![song("x")], 0); // [s0, x, s1], x playing
        edit(&mut t.c);
        t.c.prev();
        assert!(t.ids().contains(&"x".to_string()), "{what}: {:?}", t.ids());
    }
}

#[test]
fn a_newer_swap_replaces_the_older() {
    let mut t = T::new("swap5");
    t.c.play(songs(2), 0);
    t.c.add(vec![song("x")], 0);
    t.c.add(vec![song("y")], 0);
    t.c.prev();
    assert_eq!(t.current(), "x");
    t.c.prev(); // the older swap is gone: a plain prev
    assert_eq!(t.current(), "s0");
    assert!(t.ids().contains(&"x".to_string()));
}

#[test]
fn coming_back_to_the_opened_song_still_restores() {
    let mut t = T::new("swap4");
    t.c.play(songs(2), 0);
    t.c.add(vec![song("x")], 0); // [s0, x, s1]
    t.c.next();
    assert_eq!(t.current(), "s1");
    t.c.prev();
    assert_eq!(t.current(), "x");
    t.c.prev();
    assert_eq!(t.current(), "s0");
    assert_eq!(t.ids(), ["s0", "s1"]);
}

#[test]
fn refill_in_flight_stays_out_of_the_restored_queue() {
    let mut t = T::new("swap-inflight");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.add(vec![song("x")], 0);
    t.c.tick(); // the queue ends at x: a refill for x is asked for
    let jobs = t.c.take_jobs();
    assert!(jobs.iter().any(|j| matches!(j, Job::Api { .. })));
    t.c.prev();
    assert_eq!(t.ids(), ["s0"]);
    for j in jobs {
        if let Job::Api { then, .. } = j {
            then(&mut t.c, Ok(similar(&["x1"]).unwrap()));
        }
    }
    assert_eq!(t.ids(), ["s0"], "the late reply does not land");
}

#[test]
fn play_now_keeps_marked_songs_it_was_given() {
    let mut t = T::new("swap-marked-add");
    t.c.play(songs(2), 0);
    let marked = |id: &str| {
        let mut s = song(id);
        s["auto"] = true.into();
        s
    };
    t.c.add(vec![marked("a"), marked("b")], 0);
    assert_eq!(t.ids(), ["s0", "a", "b", "s1"]);
}

#[test]
fn offline_back_does_not_restore_a_song_not_held() {
    let mut t = T::new("swap-offline-back");
    t.c.play(songs(2), 0);
    t.c.add(vec![song("x")], 0);
    let ids = t.ids();
    t.c.offline = true;
    t.c.prev();
    assert_eq!(t.current(), "x");
    assert_eq!(t.ids(), ids, "the queue stays as it was");
    assert!(t.c.swap.is_some(), "online again, back still restores");
    assert_eq!(t.c.snapshot().status, "Çevrimdışı: bu şarkı inmemiş");
}

#[test]
fn relayed_songs_keep_their_pick_marks() {
    let mut s = song("d");
    s["dj"] = true.into();
    s["auto"] = true.into();
    let r = super::state::song_json(&s);
    assert!(r["dj"] == true && r["auto"] == true, "{r}");
}

#[test]
fn offline_refused_song_keeps_no_swap() {
    let mut t = T::new("swap-offline");
    t.c.play(songs(2), 0);
    t.c.offline = true;
    t.c.add(vec![song("x")], 0);
    assert!(t.c.swap.is_none());
    assert_eq!(t.ids(), ["s0", "s1"]);
}

#[test]
fn dj_turned_on_mid_request_still_marks_refill() {
    let mut t = T::new("swap-auto-dj");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    t.c.set_dj(true);
    t.run(false, |m, _| if m == "getSimilarSongs" { similar(&["x1", "x2"]) } else { None });
    let q = t.c.snapshot().queue;
    assert!(q.len() > 1 && q[1]["auto"] == true, "{q:?}");
}

#[test]
fn dj_off_refill_songs_are_marked_and_dropped() {
    let mut t = T::new("swap-auto");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    t.run(false, |m, _| if m == "getSimilarSongs" { similar(&["x1", "x2"]) } else { None });
    let q = t.c.snapshot().queue;
    assert_eq!(q.len(), 3, "{q:?}");
    assert!(q[1]["auto"] == true && q[1].get("dj").is_none(), "{q:?}");
    t.c.add(vec![song("x")], 0);
    assert_eq!(t.ids(), ["s0", "x"]);
}

#[test]
fn follower_back_goes_to_the_root() {
    let mut t = T::new("swap-follow");
    t.c.play(songs(2), 0);
    t.follow("root");
    t.clear();
    t.c.add(vec![song("x")], 0);
    t.c.prev();
    let ops: Vec<String> = t.sent().iter().map(|(o, _)| o.clone()).collect();
    assert_eq!(ops, ["add", "prev"]);
    assert!(t.c.swap.is_none());
    assert_eq!(t.ids(), ["s0", "s1"]);
}

#[test]
fn queue_changed_only_when_songs_differ() {
    let mut t = T::new("qchanged");
    t.c.play(songs(3), 0);
    let ch = t.c.take_changes();
    assert!(ch.state && ch.queue);
    t.c.toggle();
    let ch = t.c.take_changes();
    assert!(ch.state && !ch.queue);
    t.c.add(vec![song("x")], 2);
    assert!(t.c.take_changes().queue);
}

#[test]
fn crossfade_refused_while_following_and_clamped() {
    let mut t = T::new("xfade");
    t.c.set_crossfade(20);
    assert_eq!(t.c.snapshot().crossfade, 12);
    assert_eq!(t.settings.get_i64("crossfade", 0), 12);
    t.follow("root");
    t.c.set_crossfade(3);
    assert_eq!(t.c.snapshot().crossfade, 12);
}

#[test]
fn exclusive_forces_crossfade_off() {
    let mut t = T::new("exclusive");
    t.c.set_exclusive(true);
    let s = t.c.snapshot();
    assert!(s.exclusive);
    assert_eq!(s.crossfade, 0);
    assert!(t.has("0 exclusive true") && t.has("1 exclusive true") && t.has("1 stop"), "{:?}", t.log());
    t.c.set_crossfade(6);
    assert_eq!(t.c.snapshot().crossfade, 0);
}

#[test]
fn volume_is_clamped_and_saved() {
    let mut t = T::new("volume");
    t.c.set_volume(140.0);
    assert_eq!(t.c.snapshot().volume, 100.0);
    t.c.set_volume(-3.0);
    assert_eq!(t.c.snapshot().volume, 0.0);
    assert!(t.has("0 volume 0.0"));
    assert!(t.c.take_changes().volume);
    assert_eq!(t.settings.get_f64("volume", 50.0), 0.0);
}

// ---------------------------------------------------------------- Task 2: deck events, crossfade, gapless, drift

fn ev(t: &mut T, k: usize, e: DeckEvent) {
    t.c.deck_event(k, e);
}

#[test]
fn stale_time_pos_ignored_while_loading_and_seeking() {
    let mut t = T::new("stale");
    t.c.play(songs(2), 0);
    ev(&mut t, 0, DeckEvent::Position(Some(77.0))); // the previous file's time-pos
    assert_eq!(t.c.snapshot().position, 0.0);
    ev(&mut t, 0, DeckEvent::FileLoaded);
    ev(&mut t, 0, DeckEvent::Position(Some(1.0)));
    assert_eq!(t.c.snapshot().position, 1.0);
    t.c.seek(100.0);
    ev(&mut t, 0, DeckEvent::Position(Some(1.2))); // from before the seek
    assert_eq!(t.c.snapshot().position, 100.0);
    ev(&mut t, 0, DeckEvent::Position(Some(100.1)));
    assert_eq!(t.c.snapshot().position, 100.1);
    t.c.seek(150.0);
    t.advance(3001.0); // a seek that never lands: after 3 s the deck is believed again
    ev(&mut t, 0, DeckEvent::Position(Some(20.0)));
    assert_eq!(t.c.snapshot().position, 20.0);
}

#[test]
fn file_loaded_seeks_pending() {
    let mut t = T::new("pending");
    t.c.queue = Arc::new(songs(2));
    t.c.load(0, 42.0);
    assert_eq!(t.c.snapshot().position, 42.0); // shown while loading
    t.clear();
    ev(&mut t, 0, DeckEvent::FileLoaded);
    assert_eq!(t.log(), ["0 seek 42.0"]);
}

#[test]
fn crossfade_preloads_then_fades() {
    let mut t = T::new("crossfade");
    t.c.play(songs(3), 0);
    t.at(180.0);
    t.clear();
    t.c.tick();
    assert!(t.has("1 load s1 paused=true"), "{:?}", t.log());
    t.at(194.1);
    t.clear();
    t.c.tick();
    let s = t.c.snapshot();
    assert_eq!((s.index, t.current()), (1, "s1".into()));
    assert!(t.has("1 volume 0.0") && t.has("1 pause false"), "{:?}", t.log());
    assert!(!t.has("1 load s1 paused=true"), "preloaded, not loaded again");
    assert_eq!(t.c.tick_ms(), 50);
    t.advance(3000.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 volume 89.1") && t.has("1 volume 89.1"), "{:?}", t.log()); // k = 0.5, equal power, cubic volume
    t.advance(3000.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 stop") && t.has("1 volume 100.0"), "{:?}", t.log());
    assert!(!t.c.fading);
}

#[test]
fn gapless_appends_and_moves_on_start_file() {
    let mut t = T::new("gapless");
    t.c.set_crossfade(0);
    t.c.play(songs(3), 0);
    t.at(190.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 append s1"), "{:?}", t.log());
    t.c.tick();
    assert_eq!(t.log().iter().filter(|l| l.contains("append")).count(), 1);
    let anchor = t.c.anchor;
    ev(&mut t, 0, DeckEvent::StartFile);
    assert_eq!(t.current(), "s1");
    assert_eq!(t.c.anchor, anchor + 200_000.0);
    assert!(t.has("0 drop_first"));
    // a queue edit before the move: the appended song is forgotten
    t.at(190.0);
    t.c.tick();
    t.clear();
    t.c.add(vec![song("x")], 1);
    assert!(t.has("0 clear"), "{:?}", t.log());
}

// loudness: the album's gain while its songs play in a row, the song's own otherwise; a gain that comes after the
// load is put on the playing deck; off: 0 dB everywhere
#[test]
fn loudness_gains_album_in_a_row_or_own() {
    let mut t = T::new("gains");
    t.c.online = true;
    t.c.set_crossfade(0);
    let on = |id: &str, album: &str| json!({"id": id, "title": id, "duration": 200, "albumId": album});
    t.c.play(vec![on("a1", "A"), on("a2", "A"), on("x", "X"), on("b", "B")], 0);
    assert!(t.has("0 load a1 paused=false"), "not known yet: 0 dB {:?}", t.log());
    t.clear();
    let gains = json!({"a1": [-6, -4], "a2": [-2, -4], "x": [3, -1], "b": [-8, null]});
    let calls = t.run(false, |m, _| (m == "relay /re-with/gains").then(|| gains.clone()));
    assert!(calls.iter().any(|c| c.starts_with("relay /re-with/gains [\"a1\",\"a2\",\"x\",\"b\"]")), "{calls:?}");
    assert!(t.has("0 gain -4"), "came late: a1 plays at its album's gain now {:?}", t.log());
    assert_eq!(t.c.gain_of("a2", -1), Some(-4.0)); // after a1, same album
    assert_eq!(t.c.gain_of("x", -1), Some(3.0)); // alone from its album: its own
    assert_eq!(t.c.gain_of("b", -1), Some(-8.0));
    assert_eq!(t.c.gain_of("nope", -1), None);
    // gapless: the next song is appended at its gain
    t.at(190.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 append a2 gain=-4"), "{:?}", t.log());
    // off: the playing deck goes to 0 dB, the appended song is dropped (it had the old gain)
    t.clear();
    t.c.set_option("loudness", json!(false));
    assert!(t.has("0 clear") && t.has("0 gain 0"), "{:?}", t.log());
    assert_eq!(t.c.gain_of("x", -1), Some(0.0));
}

#[test]
fn loudness_gains_late_twice_and_turned_on() {
    let mut t = T::new("gains2");
    t.c.online = true;
    t.c.set_crossfade(0);
    let on = |id: &str, album: &str| json!({"id": id, "title": id, "duration": 200, "albumId": album});
    // off at load: nothing asked; turned on, the playing song's gain is asked for and set when it comes
    t.c.set_option("loudness", json!(false));
    t.c.play(vec![on("x", "A"), on("y", "B"), on("x", "A"), on("z", "A"), on("w", "W")], 1);
    assert!(t.run(false, |_, _| None).iter().all(|c| !c.contains("gains")));
    t.c.set_option("loudness", json!(false));
    t.c.set_option("loudness", json!(true));
    t.clear();
    let gains = json!({"x": [3, null], "y": [-5, null], "z": [1, null], "w": [2, null]});
    let calls = t.run(false, |m, _| (m == "relay /re-with/gains").then(|| gains.clone()));
    assert!(calls.iter().any(|c| c.contains("gains")), "{calls:?}");
    assert!(t.has("0 gain -5"), "{:?}", t.log());
    // album gains not known yet: the songs playing their album in a row are asked again, the others not
    t.c.set_option("loudness", json!(false));
    t.c.set_option("loudness", json!(true));
    let calls = t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"x": [3, -2], "z": [1, -2]})));
    assert!(calls.iter().any(|c| c.starts_with("relay /re-with/gains [\"x\",\"z\"]")), "{calls:?}");
    // y plays: of the two x, the next one (beside z, its album) is the one preloaded
    assert_eq!(t.c.gain_of("x", t.c.upcoming()), Some(-2.0));
}

#[test]
fn loudness_unmeasured_song_plays_at_the_median_gain() {
    let mut t = T::new("gains_median");
    t.c.online = true;
    t.c.set_crossfade(0);
    // none known yet: 0 dB, as without re-with
    assert_eq!(t.c.typical_gain(), 0.0);
    // a quiet library's positive median: no boost without the song's own peak
    t.c.gains.insert("q".into(), (4.0, None));
    assert_eq!(t.c.typical_gain(), 0.0);
    t.c.gains.clear();
    for (id, g) in [("m1", -9.0), ("m2", -7.0), ("m3", -5.0)] {
        t.c.gains.insert(id.into(), (g, None));
    }
    let on = |id: &str, album: &str| json!({"id": id, "title": id, "duration": 200, "albumId": album});
    t.c.play(vec![on("u", "U"), on("m1", "M")], 0);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({})));
    assert!(t.has("0 load u paused=false gain=-7"), "{:?}", t.log());
    // measured later: its own gain replaces the median
    t.c.gains_fetch();
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"u": [-3, null]})));
    assert!(t.has("0 gain -3"), "{:?}", t.log());
}

#[test]
fn loudness_gains_ask_failed_is_asked_again() {
    let mut t = T::new("gains_retry");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": id});
    t.c.play(vec![on("a")], 0);
    // no answer: asked again after 5 s, 15 s and 45 s, then no more
    let asks = |t: &mut T, answer: Option<Value>| {
        let calls = t.run(true, |m, _| if m == "relay /re-with/gains" { answer.clone() } else { None });
        calls.iter().filter(|c| c.starts_with("relay /re-with/gains")).count()
    };
    assert_eq!(asks(&mut t, None), 4, "the first ask and three more");
    // a late answer reaches the deck
    t.c.gains_fetch();
    t.clear();
    assert_eq!(asks(&mut t, Some(json!({"a": [-4, null]}))), 1);
    assert!(t.has("0 gain -4"), "{:?}", t.log());
    // answered: nothing more is asked
    assert_eq!(asks(&mut t, Some(json!({"a": [-4, null]}))), 0);
}

#[test]
fn package_applies_sounds_and_gains_and_remembers_what_it_holds() {
    use crate::waveform::{Package, Record};
    let mut t = indexing("ix-package");
    t.c.tick();
    t.run(false, |m, q| if m == "search3" { library(q, 3) } else { None });
    let rec = |id: &str, sound: &str, gain: &str| Record { id: id.into(), sound: sound.into(), gain: gain.into() };
    // L1 is in the index; "zz" is not (a walk cut short); L2 loses its gain
    t.c.gains.insert("L2".into(), (-1.0, None));
    t.c.package_got(Package {
        etag: "e1".into(),
        have: [("L1", "h1"), ("L2", "h2"), ("zz", "h3")].into_iter().map(|(a, b)| (a.into(), b.into())).collect(),
        removed: vec!["old".into()],
        records: vec![
            rec("L1", "[124.0,20,0.7,0.5,0.8,1.0]", "[-3,-2]"),
            rec("L2", "", ""),
            rec("zz", "[90.0,8,0.5,0.5,0.5]", "[-4,null]"),
        ],
        complete: true,
    });
    assert_eq!(t.c.dj_brain().index.get("L1").unwrap().sound.unwrap().bpm, 124.0);
    assert_eq!(t.c.gains.get("L1"), Some(&(-3.0, Some(-2.0))));
    assert!(!t.c.gains.contains_key("L2"), "its gain is gone");
    // the index did not have zz: its sound is not held, so the etag is not kept and zz is asked for again
    assert_eq!(t.c.package_etag, "");
    assert!(t.c.package_have.contains_key("L1") && !t.c.package_have.contains_key("zz"));
    // a whole package keeps its etag, and goes to the disk for the next start
    t.c.package_got(Package { etag: "e2".into(), have: [("L1".to_string(), "h1".to_string())].into(), removed: vec![], records: vec![], complete: true });
    assert_eq!(t.c.package_etag, "e2");
    t.run(true, |_, _| None);
    let saved: Value = serde_json::from_slice(&std::fs::read(t.dir.join("package.json")).unwrap()).unwrap();
    assert_eq!((saved["etag"].as_str(), saved["have"]["L1"].as_str()), (Some("e2"), Some("h1")));
    // the last song gone from the manifest: the empty state is written too, or a restart would bring it back
    t.c.package_got(Package { etag: "e3".into(), have: Default::default(), removed: vec!["L1".into()], records: vec![], complete: true });
    t.run(true, |_, _| None);
    let saved: Value = serde_json::from_slice(&std::fs::read(t.dir.join("package.json")).unwrap()).unwrap();
    assert!(saved["have"].as_object().unwrap().is_empty() && saved["gains"].get("L1").is_none(), "{saved}");
}

// package.json says a sound is held, the index has not got it: without this no sync asks for it again
#[test]
fn package_sounds_the_index_lost_are_asked_for_again() {
    use crate::waveform::{Package, Record};
    let mut t = indexing("ix-package-lost");
    t.c.tick();
    t.run(false, |m, q| if m == "search3" { library(q, 2) } else { None });
    let rec = |id: &str| Record { id: id.into(), sound: "[124.0,20,0.7,0.5,0.8,1.0]".into(), gain: "[-3,-2]".into() };
    let have = [("L0", "h0"), ("L1", "h1")].into_iter().map(|(a, b)| (a.into(), b.into())).collect();
    t.c.package_got(Package { etag: "e1".into(), have, removed: vec![], records: vec![rec("L0"), rec("L1")], complete: true });
    t.run(true, |_, _| None);
    let start = |name: &str| {
        let mut n = T::with(name, t.dir.clone(), t.settings.clone());
        n.c.start();
        n.c.dj_brain();
        let hash = |id: &str| n.c.package_have.get(id).cloned();
        (n.c.package_etag.clone(), hash("L0"), hash("L1"), n.c.snapshot().package_songs)
    };
    let h = |s: &str| Some(s.to_string());
    assert_eq!(start("ix-package-lost2"), ("e1".into(), h("h0"), h("h1"), 2), "nothing lost: nothing asked for");
    // one song's sound gone from the index
    let ix = &mut t.c.brain.as_mut().unwrap().1.index;
    ix.songs.iter_mut().find(|s| s.id == "L1").unwrap().sound = None;
    ix.save().unwrap();
    let path = ix.path().to_path_buf();
    // still listed, without a hash: the sync fetches it, or sees that it is gone and drops its gain and waveform
    assert_eq!(start("ix-package-lost3"), (String::new(), h("h0"), h(""), 1));
    // the whole index gone
    std::fs::remove_file(path).unwrap();
    assert_eq!(start("ix-package-lost4"), (String::new(), h(""), h(""), 0));
}

#[test]
fn loudness_failed_album_ask_is_asked_again_for_songs_with_an_own_gain() {
    let mut t = T::new("gains_retry_album");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.gains.insert("a1".into(), (3.0, None));
    t.c.gains.insert("a2".into(), (1.0, None));
    t.c.play(vec![on("a1"), on("a2")], 0);
    // both have an own gain only: the ask is for their album gain, and a failure leaves it open for the retry
    let calls = t.run(true, |_, _| None);
    assert_eq!(calls.iter().filter(|c| c.starts_with("relay /re-with/gains")).count(), 4, "{calls:?}");
}

#[test]
fn loudness_gains_on_disk_serve_the_next_start() {
    let mut t = T::new("gains_disk");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": id});
    t.c.play(vec![on("a"), on("b")], 0);
    t.run(true, |m, _| (m == "relay /re-with/gains").then(|| json!({"a": [-6.5, null], "b": [-3, null]})));
    assert!(t.dir.join("package.json").exists());
    // next start, before any answer (or offline): the first song opens at its own gain
    let mut t2 = T::with("gains_disk2", t.dir.clone(), t.settings.clone());
    t2.c.start();
    t2.c.play(vec![on("a")], 0);
    assert!(t2.has("0 load a paused=false gain=-6.5"), "{:?}", t2.log());
    // another account's gains are not taken, and a logout takes them off the disk
    t.settings.set("user", json!("bob"));
    let mut t3 = T::with("gains_disk3", t.dir.clone(), t.settings.clone());
    t3.c.start();
    assert!(t3.c.gains.is_empty());
    t2.c.logout();
    assert!(!t.dir.join("package.json").exists());
}

#[test]
fn loudness_album_gain_coming_later_reaches_the_playing_deck() {
    let mut t = T::new("gains3");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, null], "a2": [1, null]})));
    assert!(t.has("0 gain 3"), "{:?}", t.log());
    t.clear();
    t.c.gains_fetch();
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, -2], "a2": [1, -2]})));
    assert!(t.has("0 gain -2"), "{:?}", t.log());
}

#[test]
fn loudness_album_gain_kept_when_an_older_answer_comes_last() {
    let mut t = T::new("gains7");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, -2], "a2": [1, -2]})));
    t.c.gains.remove("a2");
    t.c.gains_fetch(); // asks for a2 again; its answer is from before the album was measured
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, null], "a2": [1, null]})));
    assert_eq!(t.c.gains.get("a1"), Some(&(3.0, Some(-2.0))));
    assert_eq!(t.c.gains.get("a2"), Some(&(1.0, None)));
}

#[test]
fn loudness_follows_queue_edits_and_connecting() {
    let mut t = T::new("gains8");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, -2], "a2": [1, -2]})));
    assert!(t.has("0 gain -2"), "{:?}", t.log());
    // a2 removed: a1 plays alone now, at its own gain
    t.clear();
    t.c.remove(1);
    assert!(t.has("0 gain 3"), "{:?}", t.log());

    // the saved queue's song opens offline; once connected its gain is asked for
    let mut t = T::new("gains9");
    write_local(&t, "ana", &["s0", "s1"], 1, 30.0);
    t.c.start();
    let calls = t.run(false, answers);
    assert!(calls.iter().any(|c| c.starts_with("relay /re-with/gains") && c.contains("\"s1\"")), "{calls:?}");
}

#[test]
fn loudness_two_gains_answers_in_reverse_order() {
    let mut t = T::new("gains10");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0); // asks once
    t.c.gains_fetch(); // asks again before the first answer
    let mut relays: Vec<_> = t.c.take_jobs().into_iter().filter_map(|j| if let Job::Relay { then, .. } = j { Some(then) } else { None }).collect();
    assert_eq!(relays.len(), 2);
    let (second, first) = (relays.pop().unwrap(), relays.pop().unwrap());
    second(&mut t.c, Some(br#"{"a1":[3,-2],"a2":[1,-2]}"#.to_vec()));
    first(&mut t.c, Some(br#"{"a1":[3,null],"a2":[1,null]}"#.to_vec()));
    assert_eq!(t.c.gains.get("a1"), Some(&(3.0, Some(-2.0))));
    assert_eq!(t.c.gain_of("a1", 0), Some(-2.0));
    assert!(t.log().iter().rev().find(|l| l.starts_with("0 gain")).is_some_and(|l| l == "0 gain -2"), "{:?}", t.log());
}

#[test]
fn loudness_gains_answer_older_than_the_package_is_dropped() {
    use crate::waveform::{Package, Record};
    let mut t = T::new("gains11");
    t.c.online = true;
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0); // asks /gains
    t.c.gains_asked.insert("a1".into(), t.c.clock_ms); // as if it were a retry for the album gain
    let old = t.c.take_jobs().into_iter().find_map(|j| if let Job::Relay { then, .. } = j { Some(then) } else { None }).unwrap();
    let rec = |id: &str, gain: &str| Record { id: id.into(), sound: String::new(), gain: gain.into() };
    t.c.package_got(Package {
        etag: "e".into(),
        have: Default::default(),
        removed: vec![],
        records: vec![rec("a1", "[3,null]"), rec("a2", "[1,null]")],
        complete: true,
    });
    old(&mut t.c, Some(br#"{"a1":[3,6],"a2":[1,6]}"#.to_vec()));
    assert_eq!(t.c.gains.get("a1"), Some(&(3.0, None)));
    // asked again after the package: that answer counts
    let calls = t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, -2], "a2": [1, -2]})));
    assert!(calls.iter().any(|c| c.starts_with("relay /re-with/gains") && c.contains("\"a1\"")), "{calls:?}");
    assert_eq!(t.c.gains.get("a1"), Some(&(3.0, Some(-2.0))));
}

#[test]
fn loudness_album_gain_reaches_the_appended_song() {
    let mut t = T::new("gains6");
    t.c.online = true;
    t.c.set_crossfade(0);
    let on = |id: &str| json!({"id": id, "title": id, "duration": 200, "albumId": "A"});
    t.c.play(vec![on("a1"), on("a2")], 0);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, null], "a2": [1, null]})));
    t.at(190.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 append a2 gain=1"), "{:?}", t.log());
    // the album's gain comes before a2 starts: a2 starts at it
    t.c.gains_fetch();
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"a1": [3, -2], "a2": [1, -2]})));
    t.clear();
    ev(&mut t, 0, DeckEvent::StartFile);
    assert_eq!(t.current(), "a2");
    assert!(t.has("0 gain -2"), "{:?}", t.log());
}

#[test]
fn loudness_repeat_all_appends_at_the_next_place() {
    let mut t = T::new("gains4");
    t.c.online = true;
    t.c.set_crossfade(0);
    t.c.set_repeat(1);
    let on = |id: &str, album: &str| json!({"id": id, "title": id, "duration": 200, "albumId": album});
    // the last x plays alone; the first, next by repeat, plays beside z
    t.c.play(vec![on("x", "A"), on("z", "A"), on("y", "B"), on("x", "A")], 3);
    t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"x": [3, -2], "z": [1, -2], "y": [-5, null]})));
    t.at(190.0);
    t.clear();
    t.c.tick();
    assert!(t.has("0 append x gain=-2"), "{:?}", t.log());
}

#[test]
fn loudness_album_gain_asked_again_within_bounds() {
    let mut t = T::new("gains5");
    t.c.online = true;
    let on = |id: &str, album: &str| json!({"id": id, "title": id, "duration": 200, "albumId": album});
    // a single-song album twice in a row is not an album in a row: never asked again
    t.c.play(vec![on("s", "S"), on("s", "S"), on("a1", "A"), on("a2", "A")], 0);
    let asked = |t: &mut T| {
        t.c.set_option("loudness", json!(false));
        t.c.set_option("loudness", json!(true));
        t.run(false, |m, _| (m == "relay /re-with/gains").then(|| json!({"s": [1, null], "a1": [3, null], "a2": [2, null]})))
            .into_iter()
            .find(|c| c.contains("gains"))
    };
    assert!(asked(&mut t).is_some_and(|c| c.contains("\"s\"")));
    assert!(asked(&mut t).is_some_and(|c| !c.contains("\"s\"") && c.contains("\"a1\"")), "asked again once");
    assert_eq!(asked(&mut t), None, "not again within 10 minutes");
    t.c.clock_ms += 600_000.0;
    assert!(asked(&mut t).is_some_and(|c| c.contains("\"a1\"")));
}

#[test]
fn end_file_eof_advances_or_stops() {
    let mut t = T::new("eof");
    t.c.play(songs(2), 0);
    t.at(10.0);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert_eq!(t.current(), "s1");
    assert!(t.has("1 load s1 paused=true"), "{:?}", t.log());
    ev(&mut t, 1, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert!(!t.c.snapshot().playing);
    assert!(t.c.snapshot().over, "the last song stays, with nothing loaded");
    // repeat one: the same song again
    t.c.set_repeat(2);
    t.c.jump(0);
    let k = t.c.cur;
    ev(&mut t, k, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert_eq!(t.current(), "s0");
}

#[test]
fn three_errors_stop_playback() {
    let mut t = T::new("errors");
    t.c.online = true;
    t.c.play(songs(5), 0);
    let err = || DeckEvent::EndFile { reason: EndReason::Error, error: "loading failed".into() };
    ev(&mut t, 0, err());
    assert_eq!(t.c.snapshot().status, "Çalınamadı: T s0: loading failed");
    assert_eq!(t.current(), "s1");
    ev(&mut t, 0, err());
    ev(&mut t, 0, err());
    let s = t.c.snapshot();
    assert_eq!((t.current(), s.playing), ("s2".into(), false));
    assert!(t.c.decks[0].id.is_empty());
    t.clear();
    t.c.toggle(); // opens the song again
    assert!(t.has("0 load s2 paused=false"), "{:?}", t.log());
}

#[test]
fn a_failing_last_song_stays_current_and_play_tries_it_again() {
    let mut t = T::new("last-error");
    t.c.online = true;
    t.c.play(songs(2), 1);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    let s = t.c.snapshot();
    assert_eq!((s.index, t.current(), s.playing), (1, "s1".into(), false));
    t.clear();
    t.c.toggle();
    assert!(t.has("0 load s1 paused=false"), "{:?}", t.log());
    // repeat all: the first song comes after it
    t.c.set_repeat(1);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!((t.current(), t.c.snapshot().playing), ("s0".into(), true));
}

#[test]
fn repeat_one_moves_past_a_song_that_fails() {
    let mut t = T::new("one-error");
    t.c.online = true;
    t.c.play(songs(2), 0);
    t.c.set_repeat(2);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!(t.current(), "s1");
}

#[test]
fn followers_hear_of_a_skipped_song_and_of_the_queues_end() {
    let mut t = T::new("end-published");
    t.c.online = true;
    t.c.set_option("autoContinue", json!(false));
    t.c.play(songs(2), 0);
    let state = |t: &T| {
        let p = t.published().last().cloned().unwrap();
        (p["index"].as_i64().unwrap(), p["playing"].as_bool().unwrap(), p["position"].as_f64().unwrap())
    };
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!(state(&t), (1, true, 0.0));
    t.at(199.0);
    t.c.take_jobs();
    let n = t.published().len();
    ev(&mut t, 0, eof());
    assert_eq!(t.published().len(), n, "not at once: a follower a little behind hears its last seconds");
    t.run(true, |_, _| None);
    assert_eq!(state(&t), (1, false, 0.0));
    // a last song that fails says so at once
    t.c.toggle();
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!(state(&t), (1, false, 0.0));
}

#[test]
fn the_third_error_in_a_row_reaches_followers() {
    let mut t = T::new("errors-published");
    t.c.online = true;
    t.c.play(songs(5), 0);
    for _ in 0..3 {
        ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    }
    let p = t.published().last().cloned().unwrap();
    assert_eq!((p["index"].as_i64(), p["playing"].as_bool()), (Some(2), Some(false)));
}

#[test]
fn a_song_removed_during_a_station_leaves_no_place_for_the_next() {
    let mut t = T::new("station-remove");
    t.c.play(songs(3), 0);
    t.at(200.0);
    t.c.start_station(&station());
    t.c.remove(1); // another song: the place stays
    assert_eq!(t.c.snapshot().position, 200.0);
    t.c.remove(0);
    t.clear();
    t.c.toggle();
    assert_eq!((t.current(), t.c.snapshot().position), ("s2".into(), 0.0));
    assert!(t.has("0 load s2 paused=true"), "{:?}", t.log());
}

#[test]
fn error_before_online_waits() {
    let mut t = T::new("offline-error");
    t.c.play(songs(2), 0);
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!(t.current(), "s0");
    assert_eq!(t.c.snapshot().status, "");
    assert!(t.c.decks[0].id.is_empty());
}

#[test]
fn drift_actions() {
    let mut t = T::new("drift");
    t.sync.0.lock().unwrap().listeners = true; // someone follows us: the deck keeps to the timeline
    t.c.play(songs(2), 0);
    t.at(10.0);
    let now = t.c.server_now();
    t.c.anchor = now - 9_800.0; // the deck is 200 ms ahead
    t.clear();
    t.c.tick();
    assert_eq!(t.log(), ["0 speed 0.98"]);
    t.c.anchor = now - 9_990.0;
    t.clear();
    t.c.tick();
    assert_eq!(t.log(), ["0 speed 1"]);
    t.c.anchor = now - 13_000.0;
    t.clear();
    t.c.tick();
    assert_eq!(t.log(), ["0 seek 13.0"]);
    // alone: the timeline moves to the deck
    t.sync.0.lock().unwrap().listeners = false;
    t.at(10.0);
    t.c.anchor = now - 2_000.0;
    let n = t.published().len();
    t.c.tick();
    assert_eq!(t.published().len(), n + 1);
    assert_eq!(t.c.anchor, now - 10_000.0);
}

#[test]
fn position_changed_only_on_change() {
    let mut t = T::new("position");
    t.c.play(songs(2), 0);
    t.c.take_changes();
    t.at(10.0);
    t.c.tick();
    assert!(t.c.take_changes().position);
    t.c.tick();
    assert!(!t.c.take_changes().position);
    ev(&mut t, 0, DeckEvent::Bitrate(Some(900_000.0)));
    assert!(t.c.take_changes().position);
    assert_eq!(t.c.snapshot().bitrate, 900);
}

fn station() -> Value {
    json!({"id": "1", "name": "Wave", "url": "https://radio.example.com/live?auth=pw", "homePage": "https://radio.example.com"})
}

#[test]
fn stream_end_file_error_stops_station() {
    let mut t = T::new("stream-error");
    t.c.play(songs(2), 0);
    t.at(30.0);
    t.c.start_station(&station());
    assert_eq!(t.station.0.lock().unwrap().clone(), ["open https://radio.example.com https://radio.example.com/live?auth=pw"]);
    assert_eq!(t.c.tick_ms(), 1000);
    t.clear();
    ev(&mut t, 0, DeckEvent::EndFile { reason: EndReason::Error, error: String::new() });
    let s = t.c.snapshot();
    assert_eq!(s.status, "Yayın açılamadı");
    assert!(s.station.is_empty() && !s.playing);
    assert!(t.has("0 load s0 paused=true"), "{:?}", t.log()); // back to the queue, where it was
    assert_eq!(s.position, 30.0);
    assert_eq!(t.station.0.lock().unwrap().last().unwrap(), "close");
}

// ---------------------------------------------------------------- Task 3: server side and listening together

fn failed(code: i64, msg: &str) -> Option<Value> {
    Some(json!({"status": "failed", "error": {"code": code, "message": msg}}))
}

fn answers(m: &str, _q: &[(String, String)]) -> Option<Value> {
    match m {
        "ping" | "savePlayQueue" | "scrobble" | "reportPlayback" | "setRating" | "star" | "unstar" => ok(json!({})),
        "getOpenSubsonicExtensions" => ok(json!({"openSubsonicExtensions": [{"name": "playbackReport", "versions": [1]}]})),
        "getPlayQueue" => ok(json!({})),
        _ => None,
    }
}

fn has_call(calls: &[String], prefix: &str) -> bool {
    calls.iter().any(|c| c.starts_with(prefix))
}

fn empty(name: &str) -> T {
    let dir = tmp(name);
    let settings: Arc<dyn Settings> = Arc::new(JsonSettings::open(dir.join("settings.json")));
    T::with(name, dir, settings)
}

#[test]
fn login_saves_after_ping_and_starts_sync() {
    let mut t = empty("login");
    t.c.login("music.example.com/", " ana ", "pw");
    assert_eq!(t.c.snapshot().status, "Bağlanıyor…");
    assert!(t.c.snapshot().connecting);
    assert!(t.settings.get_string("token").is_empty(), "saved only once the server answered");
    let calls = t.run(false, answers);
    assert!(has_call(&calls, "ping?") && has_call(&calls, "getPlayQueue?"), "{calls:?}");
    let s = t.c.snapshot();
    assert!(s.online && s.signed_in && !s.connecting);
    assert_eq!(s.status, "");
    assert_eq!(t.settings.get_string("url"), "https://music.example.com");
    assert_eq!(t.settings.get_string("user"), "ana");
    let (salt, token) = (t.settings.get_string("salt"), t.settings.get_string("token"));
    let want: String = md5::Md5::digest(format!("pw{salt}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(token, want);
    assert_eq!(t.sync.0.lock().unwrap().started, ["wss://music.example.com/re-with"]);
    assert!(t.c.playback_report);
}

#[test]
fn a_plain_relay_under_an_https_server_is_not_connected() {
    let mut t = T::new("weaker-relay");
    t.c.set_option("relayUrl", json!("ws://relay.example:4534/"));
    t.c.login("https://music.example.com", "ana", &fastrand::u64(..).to_string()); // any password will do
    t.run(false, answers);
    assert!(t.c.online);
    assert!(t.sync.0.lock().unwrap().started.is_empty(), "the login must not travel weaker than to the server");
    let s = t.c.snapshot().status;
    assert!(s.contains("ws://") && s.contains("wss://"), "{s}");
}

#[test]
fn a_theme_sets_known_options_but_not_the_critical_ones() {
    for k in ["columns", "keyNext", "themeBg", "djSmooth"] {
        assert!(super::theme_may_set(k), "{k}");
    }
    assert!(!super::theme_may_set("relayUrl"), "the login goes to that address");
    assert!(!super::theme_may_set("autoUpdate"), "the listener's own permission");
    assert!(!super::theme_may_set("token") && !super::theme_may_set("relayUrl\n"));
}

#[test]
fn wrong_password_logs_out_with_reason() {
    let mut t = empty("badpass");
    t.c.login("https://music.example.com", "ana", "nope");
    t.run(false, |m, q| if m == "ping" { failed(40, "Wrong username or password") } else { answers(m, q) });
    let s = t.c.snapshot();
    assert_eq!(s.status, "Kullanıcı adı ya da şifre yanlış.");
    assert!(!s.online && !s.signed_in && !s.connecting && s.login_failed);
    assert!(t.settings.get_string("token").is_empty());
}

#[test]
fn server_down_retries_after_5s() {
    let mut t = T::new("down");
    t.c.start();
    let calls = t.run(false, |_, _| None);
    assert_eq!(t.c.snapshot().status, "Sunucuya ulaşılamıyor. · 5 sn sonra yeniden denenecek");
    assert!(t.c.snapshot().login_failed);
    assert!(calls.contains(&"timer 5000 (not run)".to_string()), "{calls:?}");
    assert_eq!(t.settings.get_string("token"), "t0ken"); // the saved login stays
    // the retry connects once the server is back
    let calls = t.run(true, answers);
    assert!(calls.is_empty(), "the 5 s timer was taken already: {calls:?}");
    t.c.start();
    t.run(true, answers);
    assert!(t.c.snapshot().online && !t.c.snapshot().login_failed);
}

#[test]
fn logout_cancels_late_replies() {
    let mut t = T::new("late");
    t.c.start();
    let jobs = t.c.take_jobs();
    t.c.logout();
    assert_eq!(t.c.snapshot().status, "Çıkış yapıldı");
    assert!(!t.c.snapshot().login_failed);
    for j in jobs {
        if let Job::Api { then, .. } = j {
            then(&mut t.c, Ok(json!({"status": "ok"})));
        }
    }
    let s = t.c.snapshot();
    assert!(!s.online && !s.signed_in);
    assert!(t.settings.get_string("token").is_empty());
    assert_eq!(t.sync.0.lock().unwrap().stopped, [true]);
}

fn write_local(t: &T, user: &str, ids: &[&str], index: i64, pos: f64) {
    let q: Vec<Value> = ids.iter().map(|i| song(i)).collect();
    let body = json!({"server": "https://music.example.com", "user": user, "queue": q, "index": index, "position": pos});
    std::fs::write(t.dir.join("queue.json"), body.to_string()).unwrap();
}

fn play_queue(m: &str, q: &[(String, String)]) -> Option<Value> {
    if m == "getPlayQueue" {
        return ok(json!({"playQueue": {"entry": [song("s5"), song("s6")], "current": "s6", "position": 12000}}));
    }
    answers(m, q)
}

#[test]
fn restore_queue_from_server_when_untouched() {
    let mut t = T::new("restore");
    write_local(&t, "ana", &["s0", "s1"], 1, 30.0);
    t.c.start();
    assert_eq!(t.current(), "s1");
    assert_eq!(t.c.snapshot().position, 30.0);
    assert!(t.has("0 load s1 paused=true"), "{:?}", t.log());
    t.run(false, play_queue);
    assert_eq!(t.ids(), ["s5", "s6"]);
    assert_eq!((t.current(), t.c.snapshot().position, t.c.snapshot().playing), ("s6".into(), 12.0, false));
    assert_eq!(ids_of(t.published().last().unwrap()), ["s5", "s6"]);

    // touched before the reply (played): the server's queue does not replace it
    let mut t = T::new("restore-touched");
    write_local(&t, "ana", &["s0", "s1"], 1, 30.0);
    t.c.start();
    t.c.toggle();
    t.run(false, play_queue);
    assert_eq!(t.ids(), ["s0", "s1"]);
}

#[test]
fn local_queue_json_round_trip() {
    let mut t = T::new("local");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(3), 1);
    let calls = t.run(true, answers);
    assert!(has_call(&calls, "savePlayQueue?id=s0&id=s1&id=s2&current=s1&position=0"), "{calls:?}");
    let saved: Value = serde_json::from_slice(&std::fs::read(t.dir.join("queue.json")).unwrap()).unwrap();
    assert_eq!((saved["user"].as_str(), saved["index"].as_i64()), (Some("ana"), Some(1)));
    // another user's queue is not opened
    let mut t2 = T::new("local2");
    write_local(&t2, "bob", &["s0"], 0, 0.0);
    t2.c.start();
    assert_eq!(t2.c.snapshot().index, -1);
}

#[test]
fn an_older_versions_half_written_queue_goes() {
    let mut t = T::new("half-queue");
    t.c.login.token.clear(); // logged out too
    std::fs::write(t.dir.join("queue.json.tmp"), "{").unwrap();
    t.c.start();
    assert!(!t.dir.join("queue.json.tmp").exists());
}

#[test]
fn persist_is_debounced_and_skipped_while_following() {
    let mut t = T::new("debounce");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(3), 0);
    t.c.next();
    t.c.toggle();
    let calls = t.run(true, answers);
    assert_eq!(calls.iter().filter(|c| c.starts_with("savePlayQueue?")).count(), 1, "{calls:?}");
    t.follow("root");
    t.c.set_crossfade(3); // refused while following anyway
    t.c.persist_queue();
    assert!(t.c.take_jobs().is_empty());
}

#[test]
fn persist_now_sends_save_and_stopped_report() {
    let mut t = T::new("persist-now");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(2), 0);
    t.at(20.0);
    t.advance(1500.0);
    t.c.tick();
    t.advance(1500.0);
    t.c.tick();
    t.run(false, answers); // the playing report went out
    let names: Vec<String> = t.c.persist_now().into_iter().map(|j| match j {
        Job::Api { method, query, .. } => format!("{method}?{}", crate::queue::encode_query(&query)),
        _ => String::new(),
    }).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names[0].starts_with("reportPlayback?mediaId=s0&mediaType=song&positionMs=20000&state=stopped"), "{names:?}");
    assert!(names[1].starts_with("savePlayQueue?id=s0&id=s1&current=s0&position=20000"), "{names:?}");
    assert!(t.dir.join("queue.json").exists());
    assert!(t.c.persist_now().iter().all(|j| matches!(j, Job::Api { method, .. } if method == "savePlayQueue")), "stopped is sent once");
}

#[test]
fn scrobble_now_playing_then_submission_at_half() {
    let mut t = T::new("scrobble");
    t.c.online = true;
    t.c.play(songs(2), 0);
    t.at(1.0);
    t.c.tick();
    let calls = t.run(false, answers);
    assert!(has_call(&calls, "scrobble?id=s0&submission=false"), "{calls:?}");
    t.at(99.0);
    t.c.tick();
    assert!(!has_call(&t.run(false, answers), "scrobble"));
    t.at(100.0);
    t.c.tick();
    t.c.tick();
    let calls = t.run(false, answers);
    assert_eq!(calls.iter().filter(|c| c.starts_with("scrobble?id=s0&submission=true&time=")).count(), 1, "{calls:?}");
    // off: nothing
    t.c.set_option("scrobble", false.into());
    t.c.jump(1);
    t.at(150.0);
    t.c.tick();
    assert!(!t.run(false, answers).iter().any(|c| c.contains("submission=true")));
}

#[test]
fn report_playback_gate_holds() {
    let mut t = T::new("report");
    t.c.online = true;
    t.c.playback_report = true;
    t.c.play(songs(2), 0);
    t.at(5.0);
    t.c.tick();
    assert!(!has_call(&t.run(false, answers), "reportPlayback"));
    t.advance(1001.0);
    t.c.tick();
    let calls = t.run(false, answers);
    assert!(has_call(&calls, "reportPlayback?mediaId=s0&mediaType=song&positionMs=5000&state=playing"), "{calls:?}");
    assert!(!has_call(&calls, "scrobble?id=s0&submission=false"), "the report is the now playing: {calls:?}");
}

/// What public_cover says for this getAlbumInfo2 answer, and whether the server was asked.
fn public_cover(online: bool, url: &str) -> (Option<String>, bool) {
    let mut t = T::new("public-cover");
    t.c.online = online;
    if online {
        t.c.client = Some(Arc::new(crate::subsonic::Subsonic::new(t.c.login.clone())));
    }
    let got: Arc<Mutex<Option<Option<String>>>> = Arc::default();
    let g = got.clone();
    t.c.public_cover("al1".into(), move |u| *g.lock().unwrap() = Some(u));
    let calls = t.run(true, |_, _| ok(json!({"albumInfo": {"smallImageUrl": "https://m.example.com/small", "largeImageUrl": url}})));
    let got = got.lock().unwrap().clone().expect("an answer in every case");
    (got, has_call(&calls, "getAlbumInfo2?id=al1"))
}

#[test]
fn a_public_cover_has_no_login_and_is_on_the_internet() {
    let link = "https://music.example.com/share/img/eyJ?size=1200";
    assert_eq!(public_cover(true, link), (Some(link.into()), true));
    assert_eq!(public_cover(true, "http://192.168.1.5:4533/share/img/eyJ?size=1200").0, None, "Discord can't open it");
    assert_eq!(public_cover(true, "https://music.example.com/rest/getCoverArt?u=ana&t=t0ken&s=s4lt").0, None, "never the login");
    for hidden in ["https://music.example.com/img/t0ken", "https://music.example.com/img?key=t%30ken"] {
        assert_eq!(public_cover(true, hidden).0, None, "{hidden}");
    }
    assert_eq!(public_cover(true, "").0, None);
    assert_eq!(public_cover(false, link), (None, false));
}

#[test]
fn the_end_is_reported_as_stopped() {
    // the last report once it has held for a second
    fn report(t: &mut T) -> String {
        t.c.tick();
        t.advance(1001.0);
        t.c.tick();
        t.run(false, answers).into_iter().rfind(|c| c.starts_with("reportPlayback")).unwrap_or_default()
    }
    for fails in [false, true] {
        let mut t = T::new(if fails { "report-error" } else { "report-end" });
        t.c.online = true;
        t.c.playback_report = true;
        t.c.play(songs(2), if fails { 0 } else { 1 });
        t.at(5.0);
        assert!(report(&mut t).contains("state=playing"));
        let reason = if fails { t.c.jump(1); EndReason::Error } else { EndReason::Eof }; // the last song: does not open, or ends
        ev(&mut t, 0, DeckEvent::EndFile { reason, error: "x".into() });
        let last = report(&mut t);
        assert!(last.contains("state=stopped"), "fails={fails}: {last:?}");
    }
}

fn similar(ids: &[&str]) -> Option<Value> {
    ok(json!({"similarSongs": {"song": ids.iter().map(|i| song(i)).collect::<Vec<_>>()}}))
}

#[test]
fn extend_without_dj_appends_similar_then_random() {
    let mut t = T::new("extend");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    t.run(false, |m, _| if m == "getSimilarSongs" { similar(&["s0", "x1", "x2"]) } else { None });
    assert_eq!(t.ids(), ["s0", "x1", "x2"]);
    // nothing new: random songs instead
    let mut t = T::new("extend-random");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    let calls = t.run(false, |m, _| match m {
        "getSimilarSongs" => similar(&["s0"]),
        "getRandomSongs" => ok(json!({"randomSongs": {"song": [song("r1")]}})),
        _ => None,
    });
    assert!(has_call(&calls, "getRandomSongs?size=10"), "{calls:?}");
    assert_eq!(t.ids(), ["s0", "r1"]);
    // nothing at all: waits 15 s
    let mut t = T::new("extend-none");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    t.run(false, |_, _| None);
    t.c.tick();
    assert!(t.c.take_jobs().is_empty());
    t.advance(15_000.0);
    t.c.tick();
    assert!(!t.c.take_jobs().is_empty());
}

#[test]
fn extend_dj_marks_picks() {
    let mut t = T::new("extend-dj");
    t.c.online = true;
    t.c.set_dj(true);
    t.c.play(songs(1), 0);
    t.c.tick();
    let pool: Vec<Value> = (0..30)
        .map(|i| {
            let mut s = song(&format!("p{i}"));
            s["artist"] = format!("Artist {i}").into(); // the picker spreads artists
            s
        })
        .collect();
    let calls = t.run(false, |m, _| match m {
        "getSimilarSongs" => ok(json!({"similarSongs": {"song": pool[..5]}})),
        "getRandomSongs" => ok(json!({"randomSongs": {"song": pool[5..]}})),
        _ => None,
    });
    assert!(has_call(&calls, "getSimilarSongs?id=s0&count=50"), "{calls:?}");
    assert!(has_call(&calls, "getRandomSongs?size=50&genre=Pop"), "{calls:?}");
    assert!(!has_call(&calls, "getRandomSongs?size=100"), "no wide random pool unless searching: {calls:?}");
    let q = t.c.snapshot().queue;
    assert_eq!(q.len(), 6, "a batch (5) ahead");
    assert!(q[1..].iter().all(|s| s["dj"] == true));
}

/// Navidrome is asked about the listener's own song and the DJ's last pick by turns: similar of similar does not walk
/// away from what the listener chose.
#[test]
fn extend_dj_asks_about_the_anchor() {
    let mut t = T::new("extend-dj-anchor");
    let pool: Vec<Value> = (0..60)
        .map(|i| {
            let mut s = song(&format!("p{i}"));
            s["artist"] = format!("Artist {i}").into();
            s
        })
        .collect();
    let answer = |m: &str, _: &_| match m {
        "getSimilarSongs" => ok(json!({"similarSongs": {"song": pool[..20]}})),
        "getRandomSongs" => ok(json!({"randomSongs": {"song": pool[20..]}})),
        _ => None,
    };
    dj_picks_from_pool(&mut t);
    let mut asked = vec![];
    for _ in 0..2 {
        let q = t.c.snapshot().queue;
        let last = q.last().unwrap()["id"].as_str().unwrap().to_string();
        t.c.jump(q.len() as i64 - 1);
        t.c.tick();
        let calls = t.run(false, answer);
        asked.push(if has_call(&calls, &format!("getSimilarSongs?id={last}&count=50")) { "last" } else if has_call(&calls, "getSimilarSongs?id=s0&count=50") { "anchor" } else { "?" });
    }
    assert_eq!(asked, ["last", "anchor"], "the first batch asked about s0 itself");
}

/// The DJ fills the queue after one song from a pool of 30 songs by 30 artists.
fn dj_picks_from_pool(t: &mut T) {
    t.c.online = true;
    t.c.set_dj(true);
    t.c.play(songs(1), 0);
    t.c.tick();
    let pool: Vec<Value> = (0..30)
        .map(|i| {
            let mut s = song(&format!("p{i}"));
            s["artist"] = format!("Artist {i}").into();
            s
        })
        .collect();
    t.run(false, |m, _| match m {
        "getSimilarSongs" => ok(json!({"similarSongs": {"song": pool[..5]}})),
        "getRandomSongs" => ok(json!({"randomSongs": {"song": pool[5..]}})),
        _ => None,
    });
}

#[test]
fn dj_picks_say_no_reason_and_keep_no_state_page() {
    let mut t = T::new("dj-state");
    dj_picks_from_pool(&mut t);
    let q = t.c.snapshot().queue;
    assert!(q.len() > 1 && q[1..].iter().all(|s| s["djWhy"].is_null()), "{q:?}");
    assert!(!t.c.ask(7, "djState", json!({})), "the DJ state page is gone");
}

#[test]
fn late_extend_after_new_play_dropped() {
    let mut t = T::new("extend-late");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    let jobs = t.c.take_jobs();
    t.c.play(vec![song("n0"), song("n1"), song("n2")], 0);
    for j in jobs {
        if let Job::Api { then, .. } = j {
            then(&mut t.c, Ok(similar(&["x1"]).unwrap()));
        }
    }
    assert_eq!(t.ids(), ["n0", "n1", "n2"]);
}

fn stations(m: &str, q: &[(String, String)]) -> Option<Value> {
    if m == "getInternetRadioStations" {
        return ok(json!({"internetRadioStations": {"internetRadioStation": [
            {"id": "1", "name": "Wave", "streamUrl": "https://radio.example.com/live?auth=pw", "homePageUrl": "https://radio.example.com"}]}}));
    }
    answers(m, q)
}

fn subwave_now(title: &str) -> crate::subwave::SubwaveSnapshot {
    crate::subwave::SubwaveSnapshot {
        active: true,
        now: json!({"title": title, "artist": "DJ", "id": "lib1", "duration": 180}),
        cover_url: String::new(),
        online: true,
        peeked: Map::new(),
        lyrics: Arc::new(json!({})),
        lyrics_state: String::new(),
        like_enabled: false,
        liked: false,
        like_blocked_ms: 0,
        request: json!({}),
        started_at: 0,
        server_at: 0,
        local_at: 0,
        buffer_ms: 0,
    }
}

#[test]
fn station_opens_subwave_and_resumes_queue_on_stop() {
    let mut t = T::new("station");
    t.c.online = true;
    t.c.play(songs(2), 0);
    t.at(30.0);
    t.c.play_station("1");
    t.run(false, stations);
    let s = t.c.snapshot();
    assert_eq!(s.station["name"], "Wave");
    assert!(s.playing);
    assert!(t.has("0 load https://radio.example.com/live?auth=pw paused=false"), "{:?}", t.log());
    assert_eq!(t.station.0.lock().unwrap().clone(), ["open https://radio.example.com https://radio.example.com/live?auth=pw"]);
    let p = t.published().last().cloned().unwrap();
    assert_eq!(p["station"], "1");
    assert!(!Value::Object(p.clone()).to_string().contains("auth=pw"), "peers never see the stream URL");
    t.c.on_subwave(&subwave_now("Song A"), 5000);
    assert_eq!(t.published().last().unwrap()["radio"], json!({"name": "Wave", "title": "Song A", "artist": "DJ"}));
    assert_eq!((t.c.radio_id.as_str(), t.c.radio_pos_ms), ("lib1", 5000.0));
    t.c.toggle();
    let s = t.c.snapshot();
    assert!(s.station.is_empty() && !s.playing);
    assert_eq!(s.position, 30.0);
    assert_eq!(t.station.0.lock().unwrap().last().unwrap(), "close");
}
#[test]
fn a_full_queue_drops_played_songs_for_new_ones() {
    let mut t = T::new("extend-full");
    t.c.online = true;
    t.c.play(songs(MAX_QUEUE), MAX_QUEUE as i64 - 1);
    t.c.tick();
    t.run(false, |m, _| if m == "getSimilarSongs" { similar(&["x1", "x2"]) } else { None });
    let ids = t.ids();
    assert_eq!((ids.len(), ids[0].as_str(), ids[MAX_QUEUE - 1].as_str()), (MAX_QUEUE, "s2", "x2"));
    assert_eq!((t.c.snapshot().index, t.current()), (MAX_QUEUE as i64 - 3, "s999".into()));
    // the listener's own songs too
    t.c.add(vec![song("mine")], 1);
    let ids = t.ids();
    assert_eq!((ids.len(), ids[0].as_str(), ids[MAX_QUEUE - 3].as_str()), (MAX_QUEUE, "s3", "mine"));
    assert_eq!(t.current(), "s999");
    // play now, then back: the queue as it was
    let was = t.ids();
    t.c.add(vec![song("now")], 0);
    assert_eq!((t.current(), t.ids().len() <= MAX_QUEUE), ("now".into(), true));
    t.c.prev();
    assert_eq!((t.ids(), t.current()), (was, "s999".into()));
}

#[test]
fn a_song_without_a_usable_id_takes_no_room() {
    let mut t = T::new("add-bad-id");
    t.c.online = true;
    t.c.play(songs(MAX_QUEUE), 500);
    let was = t.ids();
    t.c.add(vec![json!({"id": 123, "title": "a number is no Subsonic id"})], 2);
    assert!(t.ids() == was && t.c.snapshot().index == 500, "a played song went for nothing");
}

#[test]
fn a_queue_full_of_songs_to_come_says_so() {
    let mut t = T::new("add-full");
    t.c.online = true;
    t.c.play(songs(MAX_QUEUE), 0);
    assert!(!t.c.changes.refused);
    t.c.add(vec![song("x")], 2);
    assert!(t.c.changes.refused, "Android shows the status only then");
    assert_eq!((t.ids().len(), t.ids().contains(&"x".to_string())), (MAX_QUEUE, false));
    assert_eq!(t.c.snapshot().status, "Kuyruk dolu: en çok 1000 şarkı");
    // repeat all: the played ones come again, so they stay
    let mut t = T::new("add-full-repeat");
    t.c.online = true;
    t.c.play(songs(MAX_QUEUE), 500);
    t.c.set_repeat(1);
    t.c.add(vec![song("x")], 2);
    assert_eq!((t.ids()[0].as_str(), t.ids().len()), ("s0", MAX_QUEUE));
    assert_eq!(t.c.snapshot().status, "Kuyruk dolu: en çok 1000 şarkı");
}


#[test]
fn logout_during_station_unloads_stream() {
    let mut t = T::new("station-logout");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(1), 0);
    t.c.play_station("1");
    t.run(false, stations);
    t.c.logout();
    let loads: Vec<String> = t.log().into_iter().filter(|l| l.starts_with("0 load")).collect();
    assert_eq!(loads.last().unwrap(), "0 load s0 paused=true", "{loads:?}");
    assert_eq!(t.station.0.lock().unwrap().last().unwrap(), "close");
}

#[test]
fn on_state_applies_root_and_walks_past_finished_tracks() {
    let mut t = T::new("on-state");
    t.follow("root");
    let now = t.c.server_now();
    let state = json!({"type": "state", "queue": songs(3), "index": 0, "playing": true, "anchor": now - 250_000.0,
                       "xfade": 6, "position": 0, "shuffle": true, "repeat": 1, "station": ""});
    t.c.on_sync(&SyncEvent::StateReceived(state.as_object().cloned().unwrap()));
    let s = t.c.snapshot();
    assert_eq!((t.current(), s.playing, s.shuffle, s.repeat), ("s1".into(), true, true, 1));
    assert!((s.position - 56.0).abs() < 1e-6, "{}", s.position);
    assert!(t.has("0 load s1 paused=false"), "{:?}", t.log());
    assert!(!t.settings.get_bool("shuffle", false), "the root's modes are not saved as ours");
    // the same song again (re-anchor): no reload, a seek only past half a second
    t.clear();
    t.at(56.2);
    let mut again = state.clone();
    again["anchor"] = (now - 250_200.0).into();
    t.c.on_sync(&SyncEvent::StateReceived(again.as_object().cloned().unwrap()));
    assert!(t.log().iter().all(|l| !l.contains("load") && !l.contains("seek")), "{:?}", t.log());
    // ended: our own modes back
    t.follow("");
    t.c.on_sync(&SyncEvent::Ended("host-left".into()));
    assert!(!t.c.snapshot().shuffle);
    assert_eq!(t.c.snapshot().repeat, 0);
}

#[test]
fn on_state_station_opens_same_station() {
    let mut t = T::new("on-state-station");
    t.c.online = true;
    t.follow("root");
    let state = json!({"queue": songs(2), "index": 1, "playing": true, "anchor": 0, "xfade": 6, "position": 12, "station": "1"});
    t.c.on_sync(&SyncEvent::StateReceived(state.as_object().cloned().unwrap()));
    assert_eq!(t.c.snapshot().index, 1);
    t.run(false, stations);
    assert_eq!(t.c.snapshot().station["id"], "1");
}

#[test]
fn exclusive_turned_off_by_peer_crossfade() {
    let mut t = T::new("peer-xfade");
    t.c.set_exclusive(true);
    t.follow("root");
    let state = json!({"queue": songs(2), "index": 0, "playing": false, "anchor": 0, "xfade": 6, "position": 0, "station": ""});
    t.c.on_sync(&SyncEvent::StateReceived(state.as_object().cloned().unwrap()));
    let s = t.c.snapshot();
    assert!(!s.exclusive);
    assert_eq!(s.crossfade, 6);
    assert_eq!(s.status, "Exclusive kapandı: takip edilen kişi crossfade kullanıyor");
}

#[test]
fn own_crossfade_and_exclusive_come_back_after_following() {
    let root = json!({"queue": songs(2), "index": 0, "playing": false, "anchor": 0, "xfade": 9, "position": 0, "station": ""});
    let root = || SyncEvent::StateReceived(root.as_object().cloned().unwrap());
    let mut t = T::new("ended-xfade");
    t.c.set_crossfade(3);
    t.follow("root");
    t.c.on_sync(&root());
    assert_eq!(t.c.snapshot().crossfade, 9);
    t.follow("");
    t.c.on_sync(&SyncEvent::Ended("host-left".into()));
    assert_eq!(t.c.snapshot().crossfade, 3);
    assert_eq!(t.published().last().unwrap()["xfade"], 3);

    let mut t = T::new("ended-exclusive");
    t.c.set_exclusive(true);
    t.follow("root");
    t.c.on_sync(&root());
    assert!(!t.c.snapshot().exclusive);
    assert!(t.settings.get_bool("exclusive", false), "only while following");
    t.clear();
    t.follow("");
    t.c.on_sync(&SyncEvent::Ended("host-left".into()));
    let s = t.c.snapshot();
    assert_eq!((s.exclusive, s.crossfade, s.status.as_str()), (true, 0, ""), "nor does it still say that it is off");
    assert!(t.has("0 exclusive true") && t.has("1 exclusive true"), "{:?}", t.log());
}

#[test]
fn own_exclusive_coming_back_keeps_a_newer_status() {
    let root = json!({"queue": songs(2), "index": 0, "playing": false, "anchor": 0, "xfade": 9, "position": 0, "station": ""});
    let mut t = T::new("ended-status");
    t.c.set_exclusive(true);
    t.follow("root");
    t.c.on_sync(&SyncEvent::StateReceived(root.as_object().cloned().unwrap()));
    t.c.download_done(Err("disk".into()));
    t.follow("");
    t.c.on_sync(&SyncEvent::Ended("host-left".into()));
    let s = t.c.snapshot();
    assert_eq!((s.exclusive, s.status.as_str()), (true, "İndirme başarısız: disk"));
}

#[test]
fn own_exclusive_coming_back_clears_its_status_in_either_language() {
    for said in ["Exclusive kapandı: takip edilen kişi crossfade kullanıyor", "Exclusive off: a peer turned crossfade on"] {
        let mut t = T::new("ended-language");
        t.c.set_exclusive(true);
        t.c.use_exclusive(false);
        t.c.set_status(said); // the language may have changed since
        t.c.on_sync(&SyncEvent::Ended("host-left".into()));
        let s = t.c.snapshot();
        assert_eq!((s.exclusive, s.status.as_str()), (true, ""));
    }
}

#[test]
fn exclusive_switched_while_following_leaves_nothing_stale() {
    let root = json!({"queue": songs(2), "index": 0, "playing": false, "anchor": 0, "xfade": 9, "position": 0, "station": ""});
    let mut t = T::new("ended-switched");
    t.c.set_crossfade(3);
    t.c.set_exclusive(true);
    t.settings.set("crossfade", 3.into()); // as a file from before may hold it
    t.follow("root");
    t.c.on_sync(&SyncEvent::StateReceived(root.as_object().cloned().unwrap()));
    t.c.set_exclusive(true);
    assert_eq!(t.settings.get_i64("crossfade", 6), 0, "exclusive turns crossfade off, also while following");
    t.c.set_exclusive(false);
    t.follow("");
    t.c.on_sync(&SyncEvent::Ended("host-left".into()));
    let s = t.c.snapshot();
    assert_eq!((s.exclusive, s.crossfade, s.status.as_str()), (false, 0, ""));
}

#[test]
fn crossfade_picked_again_is_saved() {
    let mut t = T::new("xfade-saved");
    t.c.set_crossfade(0);
    t.settings.set("crossfade", 3.into()); // the file and what is in use differ
    t.c.set_crossfade(0);
    assert_eq!(t.settings.get_i64("crossfade", 6), 0);
}

#[test]
fn exclusive_ends_a_running_crossfade_at_full_volume() {
    let mut t = T::new("exclusive-fade");
    t.c.set_crossfade(4);
    t.c.play(songs(3), 0);
    t.at(197.0);
    t.c.advance();
    assert!(t.c.fading);
    t.clear();
    t.c.set_exclusive(true);
    assert!(!t.c.fading, "only one deck is left: nothing to fade with");
    assert!(t.has("0 stop") && t.has("1 volume 100.0"), "{:?}", t.log());
}

#[test]
fn logout_while_following_brings_own_modes_back() {
    let root = json!({"queue": songs(2), "index": 0, "playing": false, "anchor": 0, "xfade": 9, "position": 0, "station": "", "shuffle": true, "repeat": 1});
    let mut t = T::new("logout-following");
    t.c.set_exclusive(true);
    t.follow("root");
    t.c.on_sync(&SyncEvent::StateReceived(root.as_object().cloned().unwrap()));
    t.c.logout(); // the relay is left without an Ended
    let s = t.c.snapshot();
    assert_eq!((s.exclusive, s.crossfade, s.shuffle, s.repeat), (true, 0, false, 0));
    assert_eq!(s.status, "Çıkış yapıldı");
}

#[test]
fn commands_from_followers_act_here() {
    let mut t = T::new("commands");
    t.c.play(songs(3), 0);
    t.c.on_sync(&SyncEvent::CommandReceived { op: "jump".into(), args: json!({"i": 2}) });
    assert_eq!(t.current(), "s2");
    t.c.on_sync(&SyncEvent::CommandReceived { op: "add".into(), args: json!({"songs": [song("x")], "where": 2}) });
    assert_eq!(t.ids().last().unwrap(), "x");
    t.c.on_sync(&SyncEvent::Failed("denied".into()));
    assert_eq!(t.c.snapshot().status, "Takip edilen kişi kontrole izin vermiyor");
    let n = t.published().len();
    t.c.on_sync(&SyncEvent::Connected);
    assert_eq!(t.published().len(), n + 1);
}

/// A signed-in player that asks one thing: the calls it took and the answer.
fn asked(t: &mut T, what: &str, a: Value, answer: impl Fn(&str, &[(String, String)]) -> Option<Value>) -> (Vec<String>, Option<Value>) {
    assert!(t.c.ask(3, what, a), "{what}");
    let calls = t.run(false, |m, q| answer(m, q).or_else(|| answers(m, q)));
    let r = t.c.take_replies();
    assert!(r.len() == 1 && r[0].0 == 3 && r[0].2, "{what}: {r:?}");
    (calls, r[0].1.clone())
}

fn signed_in(name: &str) -> T {
    let mut t = T::new(name);
    t.c.start();
    t.run(false, answers);
    t
}

#[test]
fn a_clear_answers_with_the_songs_that_went() {
    let mut t = T::new("clear-ask");
    t.c.play(songs(4), 0);
    t.c.next(); // while the page still shows the first song
    let (_, r) = asked(&mut t, "clearUpcoming", json!({}), |_, _| None);
    let gone: Vec<Value> = r.unwrap().as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    assert_eq!((t.ids().join(" "), gone), ("s0 s1".into(), vec![json!("s2"), json!("s3")]));
    let (_, r) = asked(&mut t, "clearUpcoming", json!({}), |_, _| None);
    assert_eq!(r, Some(json!([])), "nothing left to clear");
}

#[test]
fn a_followers_clear_answers_with_what_the_root_took_out() {
    let mut t = T::new("clear-follow");
    t.follow("root");
    let root = |n: usize, index: i64| {
        let state = json!({"queue": songs(n), "index": index, "playing": false, "anchor": 0, "xfade": 0, "position": 0, "station": ""});
        SyncEvent::StateReceived(state.as_object().cloned().unwrap())
    };
    t.c.on_sync(&root(4, 0));
    t.clear();
    assert!(t.c.ask(1, "clearUpcoming", json!({})));
    assert_eq!(t.sent().last().unwrap().0, "clearUpcoming");
    t.c.on_sync(&root(6, 1)); // the root went on to the next song and got two more before the clear reached it
    t.c.on_sync(&root(5, 1)); // and took the last one out itself
    assert!(t.c.take_replies().is_empty(), "the clear is still to come");
    t.c.on_sync(&root(2, 1));
    let r = t.c.take_replies();
    let gone: Vec<Value> = r[0].1.as_ref().unwrap().as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    assert_eq!((r.len(), r[0].0, gone), (1, 1, vec![json!("s2"), json!("s3"), json!("s4")]));
    t.c.on_sync(&root(1, 0));
    assert!(t.c.take_replies().is_empty(), "the root's own clear is not ours to undo");
    // not carried out: denied, left, or no word for too long
    for (id, end) in [(2, SyncEvent::Failed("denied".into())), (3, SyncEvent::Ended("host-left".into()))] {
        t.c.on_sync(&root(4, 0));
        assert!(t.c.ask(id, "clearUpcoming", json!({})));
        t.c.on_sync(&end);
        assert_eq!(t.c.take_replies(), [(id, None, true)]);
    }
    t.c.on_sync(&root(4, 0));
    assert!(t.c.ask(4, "clearUpcoming", json!({})));
    let calls = t.run(true, answers); // the root says nothing at all
    assert!(calls.contains(&"timer 10000".into()), "{calls:?}");
    assert_eq!(t.c.take_replies(), [(4, None, true)]);
    // the wait of an answered clear does not end the next one's
    assert!(t.c.ask(5, "clearUpcoming", json!({})));
    t.c.on_sync(&root(1, 0));
    t.c.take_replies();
    let old = t.c.take_jobs();
    t.c.on_sync(&root(4, 0));
    assert!(t.c.ask(6, "clearUpcoming", json!({})));
    for j in old {
        if let Job::Timer { then, .. } = j {
            then(&mut t.c);
        }
    }
    assert!(t.c.take_replies().is_empty());
}

#[test]
fn only_named_questions_are_asked_and_an_old_logins_answer_is_dropped() {
    let mut t = T::new("ask");
    for what in ["getAlbum", "savePlayQueue", "deleteUser", "", "album/../star"] {
        assert!(!t.c.ask(1, what, json!({})), "{what}");
    }
    assert!(t.c.ask(2, "album", json!({"id": "al1"})));
    assert_eq!(t.c.take_replies(), [(2, None, true)], "offline: null at once");
    assert!(t.c.take_jobs().is_empty());
    t.c.start();
    t.run(false, answers);
    assert_eq!(asked(&mut t, "album", json!({"id": "al1"}), |_, _| None).1, None, "a failed call");
    // the login goes while a call is on its way: also in the middle of an artist's albums
    for (what, a) in [("album", json!({"id": "al1"})), ("play", json!({"kind": "artist", "item": {"id": "ar1"}}))] {
        let mut t = signed_in("ask-late");
        t.c.ask(4, what, a);
        let mut jobs = t.c.take_jobs();
        if what == "play" {
            let Some(Job::Api { then, .. }) = jobs.pop() else { panic!("no call") };
            then(&mut t.c, Ok(json!({"status": "ok", "artist": {"album": [{"id": "al1"}, {"id": "al2"}]}})));
            jobs = t.c.take_jobs();
            assert_eq!(jobs.len(), 2);
        }
        t.c.logout();
        for j in jobs {
            if let Job::Api { then, .. } = j {
                then(&mut t.c, Ok(json!({"status": "ok", "album": {"song": songs(1)}})));
            }
        }
        assert_eq!(t.c.take_replies(), [(4, None, false)], "{what}");
        assert!(t.c.snapshot().queue.is_empty());
    }
}

#[test]
fn long_lists_come_in_pages() {
    let mut t = signed_in("ask-pages");
    let albums = |n: usize| move |m: &str, _: &[(String, String)]| (m == "getAlbumList2").then(|| ok(json!({"albumList2": {"album": songs(n)}})).unwrap());
    let (calls, r) = asked(&mut t, "albums", json!({"order": "newest", "offset": 60}), albums(60));
    assert_eq!(calls, ["getAlbumList2?type=newest&size=60&offset=60"]);
    let r = r.unwrap();
    assert!(r["more"] == true && r["items"].as_array().unwrap().len() == 60);
    let (_, r) = asked(&mut t, "albums", json!({"order": "newest"}), albums(59));
    assert_eq!(r.unwrap()["more"], false, "the last page is not full");
    for (a, q) in [
        (json!({"order": "recent", "size": 20}), "type=recent&size=20&offset=0"),
        (json!({"genre": "R&B", "order": "recent"}), "type=byGenre&genre=R%26B&size=60&offset=0"),
        (json!({"order": "byYear", "starred": true}), "type=starred&size=60&offset=0"),
        (json!({"order": "byYear"}), "type=byYear&fromYear=9999&toYear=0&size=60&offset=0"),
        (json!({"order": "byYear", "descending": false}), "type=byYear&fromYear=0&toYear=9999&size=60&offset=0"),
    ] {
        assert_eq!(asked(&mut t, "albums", a, albums(1)).0, [format!("getAlbumList2?{q}")]);
    }
    let (calls, r) = asked(&mut t, "tracks", json!({"offset": 100}), |_, _| ok(json!({"searchResult3": {"song": songs(100)}})));
    assert_eq!(calls, ["search3?query=&songCount=100&songOffset=100&artistCount=0&albumCount=0"]);
    assert_eq!(r.unwrap()["more"], true);
    // an empty library has no list at all
    let (_, r) = asked(&mut t, "tracks", json!({}), |_, _| ok(json!({"searchResult3": {}})));
    assert_eq!(r, Some(json!({"items": [], "more": false})));
}

#[test]
fn pages_get_data_ready_to_draw() {
    let mut t = signed_in("ask-pages-data");
    let mut get = |what: &str, a: Value, reply: Value| asked(&mut t, what, a, |_, _| ok(reply.clone())).1.unwrap();

    let r = get("album", json!({"id": "al1"}), json!({"album": {"id": "al1", "name": "A", "genre": "Pop", "genres": [{"name": "Folk"}, {"name": "Rock"}],
        "song": [{"id": "a"}, {"id": "b", "discNumber": 2}]}}));
    assert_eq!((&r["genres"], &r["multiDisc"], &r["album"]["name"]), (&json!(["Folk", "Rock"]), &json!(true), &json!("A")));
    assert_eq!(r["songs"].as_array().unwrap().len(), 2);
    let r = get("album", json!({"id": "al1"}), json!({"album": {"id": "al1", "genre": "Pop", "song": {"id": "a", "discNumber": 1}}}));
    assert_eq!((&r["genres"], &r["multiDisc"], &r["songs"][0]["id"]), (&json!(["Pop"]), &json!(false), &json!("a")), "one song: no array");

    let r = get("artist", json!({"id": "ar1"}), json!({"artist": {"id": "ar1", "name": "X", "album": [{"id": "al1"}]}}));
    assert_eq!(r, json!({"artist": {"id": "ar1", "name": "X"}, "albums": [{"id": "al1"}]}));
    let bio = "Bir <b>grup</b> <A href=x>x</A> &amp; <a href='y'>Last.fm'de oku</a>. 1 < 2 ";
    let r = get("artistInfo", json!({"id": "ar1"}), json!({"artistInfo2": {"biography": bio, "similarArtist": [{"name": "?"}, {"id": "ar2", "name": "Y"}]}}));
    assert_eq!(r, json!({"bio": "Bir grup x &amp; . 1 < 2", "similar": [{"id": "ar2", "name": "Y"}]}));
    assert_eq!(get("artistInfo", json!({"id": "ar1"}), json!({"artistInfo2": {}})), json!({"bio": "", "similar": []}));

    let r = get("artists", json!({}), json!({"artists": {"index": [{"name": "A", "artist": [{"id": "1"}, {"id": "2"}]}, {"name": "B", "artist": [{"id": "3"}]}]}}));
    assert_eq!(r, json!([{"id": "1", "letter": "A"}, {"id": "2", "letter": "A"}, {"id": "3", "letter": "B"}]));

    let names = ["Şarkı", "Zeybek", "İlahi", "rock", "Indie", "Çocuk", "Caz", "Cumbia", "Sufi", "Électro", "Dans"];
    let genres: Vec<Value> = names.iter().map(|n| json!({"value": n})).collect();
    let r = get("genres", json!({}), json!({"genres": {"genre": genres}}));
    let sorted: Vec<&str> = r.as_array().unwrap().iter().map(|g| g["value"].as_str().unwrap()).collect();
    assert_eq!(sorted, ["Caz", "Cumbia", "Çocuk", "Dans", "Électro", "İlahi", "Indie", "rock", "Sufi", "Şarkı", "Zeybek"]);

    for (what, key) in [("favorites", "starred2"), ("search", "searchResult3")] {
        let r = get(what, json!({"text": "x"}), json!({key: {"song": [{"id": "s"}], "artist": [{"id": "a"}]}}));
        assert_eq!(r, json!({"songs": [{"id": "s"}], "albums": [], "artists": [{"id": "a"}]}), "{what}");
    }
    let me = "ana";
    let r = get("playlists", json!({}), json!({"playlists": {"playlist": [{"id": "1", "owner": me}, {"id": "2", "owner": "veli"}]}}));
    assert_eq!((&r[0]["mine"], &r[1]["mine"]), (&json!(true), &json!(false)));
    let r = get("playlist", json!({"id": "1"}), json!({"playlist": {"id": "1", "owner": me, "entry": [{"id": "a"}]}}));
    assert_eq!(r, json!({"playlist": {"id": "1", "owner": me}, "songs": [{"id": "a"}], "mine": true}));
    let r = asked(&mut t, "stations", json!({}), stations).1.unwrap();
    assert!(r[0].get("streamUrl").is_none() && r[0]["originUrl"] == "https://radio.example.com", "the address may hold a password: {r}");
}

#[test]
fn song_info_has_the_rows_a_song_fills() {
    let mut t = signed_in("ask-info");
    let song = json!({"id": "s1", "title": "Gone", "artist": "X", "artists": [{"name": "X"}, {"name": "Y"}], "path": "a/b.flac", "size": 47185920,
        "track": 0, "composer": "", "contributors": [{"role": "composer", "artist": {"name": "C"}}, {"role": "mix", "artist": {"name": "M"}}],
        "replayGain": {"trackGain": 0}});
    let (calls, r) = asked(&mut t, "songInfo", json!({"id": "s1"}), |_, _| ok(json!({"song": song})));
    assert_eq!(calls, ["getSong?id=s1"]);
    let r = r.unwrap();
    let rows: Vec<(&str, &Value)> = r.as_array().unwrap().iter().map(|x| (x["key"].as_str().unwrap(), &x["value"])).collect();
    assert_eq!(rows, [("title", &json!("Gone")), ("artists", &json!("X, Y")), ("composers", &json!("C")), ("path", &json!("a/b.flac")),
        ("size", &json!(47185920)), ("replayGain", &json!({"track": 0, "album": null}))]);
}

#[test]
fn an_item_plays_from_its_name_alone() {
    let mut t = signed_in("ask-play");
    fn reply(m: &str, q: &[(String, String)]) -> Option<Value> {
        let song = |id: &str, disc: i64, track: i64| json!({"id": id, "title": id, "discNumber": disc, "track": track, "duration": 200});
        match (m, q.first()?.1.as_str()) {
            ("getArtist", _) => ok(json!({"artist": {"album": [{"id": "new", "year": 2001, "name": "N"}, {"id": "gone", "year": 1990},
                {"id": "old", "year": 1980, "name": "Ö"}, {"id": "old2", "year": 1980, "name": "P"}]}})),
            ("getAlbum", "new") => ok(json!({"album": {"song": [song("n2", 1, 2), song("n1", 1, 1)]}})),
            ("getAlbum", "old") => ok(json!({"album": {"song": [song("o2", 2, 1), song("o1", 1, 9)]}})),
            ("getAlbum", "old2") => ok(json!({"album": {"song": song("p1", 1, 1)}})),
            ("getAlbum", "empty") => ok(json!({"album": {"id": "empty"}})),
            ("getSimilarSongs", _) => ok(json!({"similarSongs": {"song": [song("r1", 1, 1)]}})),
            ("getTopSongs", _) => ok(json!({"topSongs": {"song": [song("t1", 1, 1)]}})),
            _ => None,
        }
    }
    let queue = |t: &T| t.c.snapshot().queue.iter().map(|s| s["id"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(" ");
    let (_, r) = asked(&mut t, "play", json!({"kind": "artist", "item": {"id": "ar1"}}), reply);
    assert_eq!((queue(&t), r), ("o1 o2 p1 n1 n2".into(), Some(json!(true))), "by year and name, disc and track; a lost album is left out");
    let (calls, _) = asked(&mut t, "play", json!({"kind": "songRadio", "item": {"id": "s9", "title": "S"}}), reply);
    assert!(calls.contains(&"getSimilarSongs?id=s9&count=50".into()), "{calls:?}");
    assert_eq!(queue(&t), "s9 r1", "the song first");
    asked(&mut t, "play", json!({"kind": "album", "item": {"id": "old2"}, "how": "end"}), reply);
    assert_eq!(queue(&t), "s9 r1 p1");
    asked(&mut t, "play", json!({"kind": "artistTop", "item": {"id": "ar1", "name": "X"}, "how": "next"}), reply);
    assert_eq!(queue(&t), "s9 t1 r1 p1");
    let (_, r) = asked(&mut t, "play", json!({"kind": "album", "item": {"id": "empty"}}), reply);
    assert_eq!((queue(&t), r), ("s9 t1 r1 p1".into(), Some(json!(true))), "nothing to play: the queue stays");
    let (_, r) = asked(&mut t, "play", json!({"kind": "album", "item": {"id": "lost"}}), reply);
    assert_eq!((queue(&t), r), ("s9 t1 r1 p1".into(), None));
    // a song needs no server
    t.c.online = false;
    assert!(t.c.ask(9, "play", json!({"kind": "album", "item": {"id": "old"}})) && t.c.take_replies() == [(9, None, true)]);
}

/// With the DJ on a radio is its first song: the DJ goes on from there, not Navidrome's 50 as they come.
#[test]
fn the_dj_goes_on_with_a_radio() {
    let mut t = signed_in("ask-radio-dj");
    let by = |id: &str, artist: &str| json!({"id": id, "title": id, "artistId": artist, "genre": "Pop"});
    let reply = |m: &str, _: &[(String, String)]| match m {
        "getSimilarSongs" => ok(json!({"similarSongs": {"song": [by("r1", "x"), by("r2", "y")]}})),
        "getSimilarSongs2" => ok(json!({"similarSongs2": {"song": [by("o1", "x"), by("a1", "ar1"), by("a2", "ar1")]}})),
        _ => None,
    };
    let radio = |t: &mut T, kind: &str, id: &str| asked(t, "play", json!({"kind": kind, "item": {"id": id, "title": "S"}}), reply).0;
    t.c.set_dj(true);
    let calls = radio(&mut t, "songRadio", "s9");
    assert!(!calls.iter().any(|c| c.starts_with("getSimilarSongs")), "{calls:?}");
    assert_eq!(t.ids(), ["s9"]);
    t.c.tick();
    t.run(false, reply);
    let q = t.c.snapshot().queue;
    assert!(q.len() > 1 && q[1..].iter().all(|s| s["dj"] == true), "the DJ filled it: {q:?}");
    radio(&mut t, "artistRadio", "ar1");
    assert_eq!(t.ids(), ["a1"], "a song of the artist, not of a similar one");
    radio(&mut t, "artistRadio", "nobody");
    assert_eq!(t.ids(), ["o1"], "none of the artist: the first similar one");
    // where the DJ adds nothing, the whole list
    t.c.set_option("autoContinue", json!(false));
    radio(&mut t, "songRadio", "s9");
    assert_eq!(t.ids(), ["s9", "r1", "r2"]);
    t.c.set_option("autoContinue", json!(true));
    t.c.set_dj(false);
    radio(&mut t, "artistRadio", "ar1");
    assert_eq!(t.ids(), ["o1", "a1", "a2"]);
}

#[test]
fn playlists_and_shares_are_written() {
    let mut t = signed_in("ask-write");
    t.c.play(songs(2), 0);
    t.run(false, answers);
    let reply = |m: &str, _: &[(String, String)]| match m {
        "createPlaylist" | "updatePlaylist" | "deletePlaylist" => ok(json!({})),
        "getAlbum" => ok(json!({"album": {"song": songs(2)}})),
        "createShare" => ok(json!({"shares": {"share": [{"url": "https://m/share/abc"}]}})),
        _ => None,
    };
    let album = json!({"id": "al1"});
    for (what, a, last) in [
        ("playlistNew", json!({"name": "R&B +"}), "createPlaylist?name=R%26B%20%2B"),
        ("playlistNew", json!({"name": "Q", "kind": "queue"}), "createPlaylist?name=Q&songId=s0&songId=s1"),
        ("playlistNew", json!({"name": "S", "kind": "song", "item": {"id": "x"}}), "createPlaylist?name=S&songId=x"),
        ("playlistAdd", json!({"id": "p1", "kind": "album", "item": album}), "updatePlaylist?playlistId=p1&songIdToAdd=s0&songIdToAdd=s1"),
        ("playlistRemove", json!({"id": "p1", "index": 1}), "updatePlaylist?playlistId=p1&songIndexToRemove=1"),
        ("playlistRename", json!({"id": "p1", "name": "Y"}), "updatePlaylist?playlistId=p1&name=Y"),
        ("playlistDelete", json!({"id": "p1"}), "deletePlaylist?id=p1"),
    ] {
        let (calls, r) = asked(&mut t, what, a, reply);
        assert_eq!((calls.last().unwrap().as_str(), r), (last, Some(json!(true))), "{what}");
    }
    let (calls, r) = asked(&mut t, "playlistAdd", json!({"id": "p1", "kind": "album", "item": album}), |_, _| ok(json!({"album": {}})));
    assert_eq!((calls.len(), r), (1, None), "no songs: nothing was added");
    assert_eq!(asked(&mut t, "share", json!({"id": "s1"}), reply).1, Some(json!({"url": "https://m/share/abc"})));
    assert_eq!(asked(&mut t, "share", json!({"id": "s1"}), |_, _| ok(json!({"shares": {}}))).1, None);
}

#[test]
fn a_rating_or_favorite_reaches_the_queues_copy() {
    let mut t = signed_in("ask-star");
    t.c.play(songs(2), 0);
    t.run(false, answers);
    let mut call = |what: &str, a: Value| {
        let n = t.published().len();
        let (calls, _) = asked(&mut t, what, a, answers);
        (calls[0].clone(), t.c.snapshot().queue[1].clone(), t.published().len() - n)
    };
    let (c, s, n) = call("rate", json!({"id": "s1", "rating": 4}));
    assert_eq!((c.as_str(), &s["userRating"], n), ("setRating?id=s1&rating=4", &json!(4), 1));
    let (c, s, n) = call("star", json!({"kind": "album", "id": "s1", "on": true}));
    assert_eq!((c.as_str(), s.get("starred"), n), ("star?albumId=s1", None, 0), "an album of that id");
    let (c, s, n) = call("star", json!({"kind": "song", "id": "s1", "on": true}));
    assert_eq!((c.as_str(), s.get("starred").is_some(), n), ("star?id=s1", true, 1));
    let (c, s, n) = call("star", json!({"kind": "song", "id": "s1", "on": false}));
    assert_eq!((c.as_str(), s.get("starred"), n), ("unstar?id=s1", None, 1));
}

#[test]
fn a_queue_save_that_fails_says_nothing() {
    let mut t = T::new("save-quiet");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(1), 0);
    t.c.set_status("");
    let calls = t.run(true, |m, q| if m == "savePlayQueue" { None } else { answers(m, q) });
    assert!(has_call(&calls, "savePlayQueue"));
    assert_eq!(t.c.snapshot().status, "");
}

#[test]
fn demo_has_no_token() {
    let mut t = T::new("demo");
    t.c.demo();
    let s = t.c.snapshot();
    assert!(s.online && !s.signed_in);
    assert_eq!(s.queue.len(), 7);
    assert_eq!(s.status, "Demo · sunucu yok");
    assert_eq!(t.settings.get_string("token"), "t0ken", "in memory only");
    assert!(t.c.stream_url("x").is_empty(), "demo songs never reach a real server");
}

#[test]
fn demo_while_connecting_ignores_the_late_ping() {
    let mut t = empty("demo-late");
    t.c.login("http://music.example.com", "ana", "pw");
    t.c.demo();
    let calls = t.run(false, answers); // the ping asked before demo answers now
    assert!(!has_call(&calls, "getPlayQueue?"), "{calls:?}");
    let s = t.c.snapshot();
    assert_eq!(s.status, "Demo · sunucu yok");
    assert!(s.online && !s.connecting && s.http_warning.is_empty());
    assert_eq!(s.queue.len(), 7);
    assert!(t.settings.get_string("token").is_empty());
}

#[test]
fn demo_while_connecting_ignores_the_late_failure() {
    let mut t = empty("demo-late-fail");
    t.c.login("http://music.example.com", "ana", "pw");
    let token = t.c.login.token.clone();
    t.c.demo();
    t.run(false, |m, q| if m == "ping" { failed(0, &format!("refused t={token}")) } else { answers(m, q) });
    assert_eq!(t.c.snapshot().status, "Demo · sunucu yok", "neither the failure nor its token reaches the status");
}

#[test]
fn download_one_at_a_time() {
    let mut t = T::new("download");
    t.c.start();
    t.run(false, answers);
    t.c.download("al1", t.dir.join("a.zip"));
    assert!(matches!(t.c.take_jobs().as_slice(), [Job::Download { id, .. }] if id == "al1"));
    t.c.download("al2", t.dir.join("b.zip"));
    assert_eq!(t.c.snapshot().status, "Bir indirme zaten sürüyor.");
    t.c.download_done(Ok("a.zip".into()));
    assert_eq!(t.c.snapshot().status, "İndirildi: a.zip");
    t.c.download("al2", t.dir.join("b.zip"));
    assert_eq!(t.c.take_jobs().len(), 1);
}

#[test]
fn android_look_options_survive_a_restart() {
    let t = T::new("look");
    let mut c = t.c;
    c.set_option("amoled", true.into());
    c.set_option("gridColumns", 3.into());
    c.set_option("albumOrder", "recent".into());
    c.set_option("coverTap", "queue".into());
    c.set_option("tabs", "library,radio".into());
    c.set_option("coverQuality", "low".into());
    let again = T::with("look", t.dir.clone(), t.settings.clone());
    let o = again.c.snapshot().options;
    assert_eq!(o["amoled"], json!(true));
    assert_eq!(o["gridColumns"], json!(3));
    assert_eq!(o["albumOrder"], json!("recent"));
    assert_eq!(o["coverTap"], json!("queue"));
    assert_eq!(o["tabs"], json!("library,radio"));
    assert_eq!(o["coverQuality"], json!("low"));
}

#[test]
fn basic_theme_options_survive_a_restart() {
    let t = T::new("basic-look");
    let mut c = t.c;
    c.set_option("themeBg", "#f4f1ea".into());
    c.set_option("themeAccent", "#e0607e".into());
    c.set_option("accentFromCover", true.into());
    c.set_option("queuePinned", true.into());
    c.set_option("systemColors", true.into());
    let again = T::with("basic-look", t.dir.clone(), t.settings.clone());
    let o = again.c.snapshot().options;
    assert_eq!(o["themeBg"], json!("#f4f1ea"));
    assert_eq!(o["themeAccent"], json!("#e0607e"));
    assert_eq!(o["accentFromCover"], json!(true));
    assert_eq!(o["queuePinned"], json!(true));
    assert_eq!(o["systemColors"], json!(true));
}

// ---------------------------------------------------------------- the song cache, offline, transcodes

/// Online with a cache of 1 GB; nothing on disk yet.
fn caching(name: &str) -> T {
    let mut t = T::new(name);
    t.c.start();
    t.run(false, |m, _| (m == "ping").then(|| ok(json!({}))).flatten());
    assert!(t.c.is_online());
    t.c.set_option("offlineGb", json!(1));
    t.c.set_option("autoContinue", json!(false));
    t.c.set_crossfade(0);
    t
}

fn cached(calls: &[String]) -> Vec<String> {
    let id = |c: &String| c.strip_prefix("cache id=").map(|q| q.split('&').next().unwrap().to_string());
    calls.iter().filter_map(id).collect()
}

#[test]
fn songs_coming_up_are_cached_then_the_one_heard() {
    let mut t = caching("fill");
    t.c.set_option("offlineAhead", json!(2));
    t.c.play(songs(5), 0);
    t.at(10.0);
    let mut got = vec![];
    for _ in 0..4 {
        t.advance(1500.0);
        t.c.tick();
        got.extend(cached(&t.run(false, |_, _| None)));
    }
    assert_eq!(got, ["s1", "s2"], "the next two; the playing one is not worth it yet");
    t.at(150.0);
    for _ in 0..3 {
        t.advance(1500.0);
        t.at(150.0);
        t.c.tick();
        got.extend(cached(&t.run(false, |_, _| None)));
    }
    assert_eq!(got, ["s1", "s2", "s0"]);
    assert_eq!(t.c.snapshot().cache_bytes, 12);
    // the next song plays from the file
    t.clear();
    t.c.next();
    assert!(t.log().iter().any(|l| l.starts_with("0 load ") && l.contains(".raw ")), "{:?}", t.log());
    // the clear button: all but what plays and the one after it
    t.c.clear_song_cache();
    assert_eq!(t.c.snapshot().cache_bytes, 8);
}

#[test]
fn off_or_paused_nothing_is_cached() {
    let mut t = caching("off");
    t.c.play(songs(5), 0);
    t.at(10.0);
    t.c.toggle();
    t.advance(1500.0);
    t.c.tick();
    assert!(cached(&t.run(false, |_, _| None)).is_empty(), "paused");
    t.c.toggle();
    t.c.set_option("offlineGb", json!(0));
    t.advance(1500.0);
    t.c.tick();
    assert!(cached(&t.run(false, |_, _| None)).is_empty(), "off");
}

#[test]
fn offline_the_held_songs_play() {
    let mut t = caching("offline");
    let hold = |t: &T, id: &str| std::fs::write(t.c.songs.path("https://music.example.com", id, "raw"), b"x").unwrap();
    for id in ["s1", "s3"] {
        hold(&t, id);
    }
    t.c.play(songs(5), 0);
    t.run(true, |_, _| ok(json!({}))); // the queue goes to disk
    let mut t = T::with("offline", t.dir.clone(), t.settings.clone());
    t.c.start();
    assert!(!t.c.snapshot().offline, "still connecting");
    t.run(false, |_, _| None);
    let s = t.c.snapshot();
    assert!(s.offline && !s.online && s.status.starts_with("Çevrimdışı"), "{}", s.status);
    t.c.jump(2);
    assert_eq!(t.current(), "s0", "not held: stays");
    t.c.toggle();
    assert_eq!((t.current(), t.c.snapshot().playing), ("s1".into(), true));
    t.c.next();
    assert_eq!(t.current(), "s3");
    t.c.prev();
    assert_eq!(t.current(), "s1");
    t.c.deck_event(0, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert_eq!(t.current(), "s3");
    let k = t.c.cur;
    t.c.deck_event(k, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert!(!t.c.snapshot().playing, "nothing held after it");
    // the server is back
    t.c.connect_server();
    t.run(false, |m, _| (m == "ping").then(|| ok(json!({}))).flatten());
    assert!(t.c.is_online() && !t.c.snapshot().offline);
    assert_eq!(t.current(), "s3");
}

#[test]
fn without_held_songs_there_is_no_offline() {
    let mut t = caching("no-offline");
    t.c.play(songs(2), 0);
    t.run(true, |_, _| ok(json!({})));
    let mut t = T::with("no-offline", t.dir.clone(), t.settings.clone());
    t.c.start();
    t.run(false, |_, _| None);
    assert!(!t.c.snapshot().offline);
}

#[test]
fn a_live_transcode_seeks_by_a_new_stream() {
    let mut t = T::new("transcode");
    t.c.set_option("transcodeMobile", json!("opus-128"));
    t.c.play(songs(2), 0);
    assert!(!t.c.decks[0].live_transcode, "Wi-Fi: the original");
    t.c.set_mobile(true);
    t.clear();
    t.c.play(songs(2), 0);
    assert!(t.c.source("s0").url.contains("stream?id=s0&format=opus&maxBitRate=128&"), "{}", t.c.source("s0").url);
    t.c.deck_event(0, DeckEvent::FileLoaded);
    t.c.deck_event(0, DeckEvent::Duration(3.0));
    assert_eq!(t.c.snapshot().duration, 200.0, "the song's, not the stream's guess");
    t.c.seek(95.7);
    assert!(t.has("0 load s0 from 95 paused=false"), "{:?}", t.log());
    assert_eq!(t.c.snapshot().position, 95.7, "shown at once");
    t.c.deck_event(0, DeckEvent::FileLoaded);
    t.c.deck_event(0, DeckEvent::Position(Some(1.5)));
    assert_eq!(t.c.snapshot().position, 96.5);
    assert!(!t.log().iter().any(|l| l.contains("seek")), "{:?}", t.log());
    // small enough already: as it is
    let mut small = song("s9");
    small["bitRate"] = 96.into();
    t.c.play(vec![small], 0);
    assert!(!t.c.decks[0].live_transcode);
}

#[test]
fn the_audio_device_reaches_both_decks() {
    let mut t = T::new("device");
    t.c.set_option("audioDevice", json!("pipewire/dac"));
    assert!(t.has("0 device pipewire/dac") && t.has("1 device pipewire/dac"), "{:?}", t.log());
    let t = T::with("device", t.dir.clone(), t.settings.clone());
    assert!(t.has("0 device pipewire/dac") && t.has("1 device pipewire/dac"), "at start too: {:?}", t.log());
}

// ------------------------------------------------------------ songs that fail, end or are short

fn eof() -> DeckEvent {
    DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() }
}

fn long(id: &str, duration: i64) -> Value {
    json!({"id": id, "title": id, "artist": "A", "duration": duration})
}

#[test]
fn a_preload_that_failed_is_tried_once_more_when_it_plays() {
    let mut t = T::new("preload-error");
    t.c.online = true;
    t.c.play(songs(3), 0);
    t.at(180.0);
    t.clear();
    t.c.tick();
    for _ in 0..20 {
        ev(&mut t, 1, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
        t.at(181.0);
        t.c.tick();
    }
    assert_eq!(t.log().iter().filter(|l| l.starts_with("1 load")).count(), 1, "not on every tick");
    t.at(194.5);
    t.clear();
    t.c.tick();
    assert!(t.has("1 load s1 paused=true") && t.has("1 pause false"), "{:?}", t.log());
    ev(&mut t, 1, DeckEvent::EndFile { reason: EndReason::Error, error: "x".into() });
    assert_eq!(t.current(), "s2", "now it is an error like any other");
}

#[test]
fn play_after_the_queue_end_opens_the_song_again() {
    let mut t = T::new("after-end");
    t.c.play(songs(1), 0);
    t.at(199.0);
    ev(&mut t, 0, eof());
    assert!(!t.c.snapshot().playing);
    t.clear();
    t.c.toggle();
    assert!(t.has("0 load s0 paused=false"), "{:?}", t.log());
}

#[test]
fn a_song_shorter_than_the_crossfade_is_heard() {
    let mut t = T::new("short");
    t.c.play(vec![long("a", 4), song("b")], 0);
    let anchor = t.c.anchor;
    t.at(0.1);
    t.c.tick();
    assert_eq!(t.current(), "a");
    t.at(2.1);
    t.c.tick();
    assert_eq!((t.current(), t.c.anchor - anchor), ("b".into(), 2000.0));
    t.advance(2000.0);
    t.c.tick();
    assert!(!t.c.fading, "the fade is as short as the overlap");
    // joining or restoring does not walk past it either, nor past songs of unknown length
    t.c.apply(vec![long("x", 5), song("y")], 0, false, 6, 0.0, 0.0);
    assert_eq!(t.current(), "x");
    t.c.apply(vec![json!({"id": "p"}), json!({"id": "q"}), json!({"id": "r"})], 0, false, 6, 0.0, 12.0);
    assert_eq!((t.current(), t.c.snapshot().position), ("p".into(), 12.0));
}

#[test]
fn a_gapless_move_counts_as_heard() {
    let mut t = T::new("gapless-heard");
    t.c.set_dj(true);
    t.c.set_crossfade(0);
    t.c.play(songs(3), 0);
    t.at(190.0);
    t.c.tick();
    ev(&mut t, 0, DeckEvent::StartFile);
    assert_eq!(t.current(), "s1");
    assert!(heard_a(&mut t) > 0.0);
}

#[test]
fn a_seek_while_loading_is_kept() {
    let mut t = T::new("seek-loading");
    t.c.play(songs(1), 0);
    t.c.seek(60.0);
    assert_eq!(t.c.snapshot().position, 60.0);
    t.clear();
    ev(&mut t, 0, DeckEvent::FileLoaded);
    assert_eq!(t.log(), ["0 seek 60.0"]);
    t.clear();
    t.c.seek(-5.0);
    assert_eq!(t.log(), ["0 seek 0.0"], "mpv would count from the end");
}

#[test]
fn removing_the_last_song_leaves_the_one_before_it_paused() {
    let mut t = T::new("remove-last");
    t.c.play(songs(2), 1);
    t.c.remove(1);
    let s = t.c.snapshot();
    assert_eq!((t.current(), s.index, s.playing), ("s0".into(), 0, false));
    t.c.remove(0);
    assert_eq!(t.c.snapshot().index, -1);
}

#[test]
fn offline_a_song_not_held_leaves_the_queue_alone() {
    let mut t = T::new("offline-refuse");
    t.c.play(songs(2), 0);
    t.c.offline = true;
    t.c.play(vec![song("z")], 0);
    t.c.add(vec![song("z")], 0);
    assert_eq!(t.ids(), ["s0", "s1"]);
    assert_eq!(t.c.snapshot().status, "Çevrimdışı: bu şarkı inmemiş");
}

#[test]
fn a_new_quality_preloads_again() {
    let mut t = T::new("quality-preload");
    t.c.play(songs(2), 0);
    t.at(180.0);
    t.c.tick();
    for mobile in [true, false] {
        t.clear();
        t.c.set_mobile(mobile);
        t.c.tick();
        assert!(t.has("1 load s1 paused=true"), "{:?}", t.log());
    }
    t.clear();
    t.c.set_option("transcodeWifi", json!("opus-128"));
    t.c.tick();
    assert!(t.has("1 load s1 paused=true"), "{:?}", t.log());
}

#[test]
fn a_followed_station_keeps_the_roots_place() {
    let mut t = T::new("station-place");
    t.c.online = true;
    t.c.play(songs(3), 0);
    t.at(99.0);
    t.follow("root");
    let state = json!({"queue": songs(2), "index": 1, "playing": true, "anchor": 0, "xfade": 6, "position": 12, "station": "1"});
    t.c.on_sync(&SyncEvent::StateReceived(state.as_object().cloned().unwrap()));
    t.run(false, stations);
    assert_eq!((t.c.snapshot().station["id"].clone(), t.c.snapshot().position), (json!("1"), 12.0));
}

#[test]
fn pause_here_stops_the_queue_or_the_station() {
    let mut t = T::new("pause-here");
    t.c.online = true;
    t.c.play(songs(2), 0);
    t.at(30.0);
    t.c.pause_here();
    let s = t.c.snapshot();
    assert_eq!((s.playing, s.position), (false, 30.0));
    t.c.play_station("1");
    t.run(false, stations);
    t.c.pause_here();
    assert!(t.c.snapshot().station.is_empty() && !t.c.snapshot().playing);
    assert!(!t.sync.0.lock().unwrap().unfollowed);
}

#[test]
fn pause_here_leaves_the_root_playing() {
    for station in ["", "1"] {
        let mut t = T::new("pause-here-follower");
        t.c.online = true;
        t.follow("root");
        let state = json!({"queue": songs(2), "index": 1, "playing": true, "anchor": t.c.server_now(), "xfade": 6, "position": 0, "station": station});
        let state = SyncEvent::StateReceived(state.as_object().cloned().unwrap());
        t.c.on_sync(&state);
        t.run(false, stations);
        assert!(t.c.snapshot().playing);
        t.c.pause_here();
        assert!(!t.c.snapshot().playing && t.sync.0.lock().unwrap().unfollowed);
        assert!(t.sent().is_empty(), "nothing to the root: {:?}", t.sent());
        t.c.on_sync(&state); // was on its way
        t.run(false, stations);
        t.follow("");
        t.c.on_sync(&SyncEvent::Ended("unfollowed".into()));
        assert!(!t.c.snapshot().playing && t.c.snapshot().station.is_empty(), "{station}");
        // the next session starts as any other
        t.follow("root");
        t.c.on_sync(&state);
        t.run(false, stations);
        t.follow("");
        t.c.on_sync(&SyncEvent::Ended("host-left".into()));
        assert!(t.c.snapshot().playing, "{station}");
    }
}

// ------------------------------------------------------------ whose queue it is

#[test]
fn logout_leaves_no_queue_for_the_next_user() {
    let mut t = T::new("logout-queue");
    t.c.start();
    t.run(false, answers);
    t.c.play(songs(2), 0);
    t.c.tick();
    t.c.logout();
    let s = t.c.snapshot();
    assert!(s.queue.is_empty() && s.index == -1 && !t.c.extending);
    t.c.login("https://other.example.com", "bob", "pw");
    t.run(false, answers);
    t.c.on_sync(&SyncEvent::Connected);
    let calls = t.run(true, answers);
    assert!(!has_call(&calls, "savePlayQueue"), "{calls:?}");
}

#[test]
fn a_queue_that_could_not_be_fetched_is_not_overwritten() {
    let mut t = T::new("no-fetch");
    let down = |m: &str, q: &[(String, String)]| if m == "getPlayQueue" { None } else { answers(m, q) };
    t.c.start();
    t.run(false, down);
    t.c.on_sync(&SyncEvent::Connected);
    let calls = t.run(true, down);
    assert!(!has_call(&calls, "savePlayQueue"), "{calls:?}");
    let quit = t.c.persist_now();
    assert!(!quit.iter().any(|j| matches!(j, Job::Api { method, .. } if method == "savePlayQueue")));
}

#[test]
fn a_saved_queue_too_long_for_the_relay_is_cut_around_the_song() {
    let mut t = T::new("long-queue");
    t.c.start();
    t.run(false, |m, q| match m {
        "getPlayQueue" => ok(json!({"playQueue": {"entry": songs(1500), "current": "s1200", "position": 0}})),
        _ => answers(m, q),
    });
    assert_eq!((t.c.queue.len(), t.current()), (crate::queue::MAX_QUEUE, "s1200".into()));
}

#[test]
fn a_new_queue_does_not_wait_for_the_old_ones_songs() {
    let mut t = T::new("extend-reset");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    assert!(t.c.extending);
    t.c.play(vec![song("n0")], 0);
    assert!(!t.c.extending);
}

#[test]
fn an_unusable_saved_address_fails_like_a_server_down() {
    let dir = tmp("bad-url");
    let s: Arc<dyn Settings> = Arc::new(JsonSettings::open(dir.join("settings.json")));
    for (k, v) in [("url", "music.example.com"), ("user", "ana"), ("salt", "s"), ("token", "t")] {
        s.set(k, json!(v));
    }
    let mut t = T::with("bad-url", dir, s);
    t.c.start();
    let job = t.c.take_jobs().remove(0);
    let Job::Timer { then, .. } = job else { panic!("no call goes out") };
    then(&mut t.c);
    assert!(t.c.snapshot().login_failed && !t.c.snapshot().connecting);
}

// ------------------------------------------------------------------ the DJ's sitting

/// The sitting's weight for artist "A" (every test song's): + after songs heard in full, − after early skips.
fn heard_a(t: &mut T) -> f32 {
    let b = t.c.dj_brain();
    b.index.word_id("A").map_or(0.0, |a| b.session.weight(crate::dj::session::Tag::Artist(a)))
}



// a listener in the room pressing next is not the root skipping
#[test]
fn follower_next_learns_nothing() {
    let mut t = T::new("dj-follower-cmd");
    t.c.set_dj(true);
    t.c.play(songs(4), 0);
    t.at(5.0);
    t.c.on_sync(&SyncEvent::CommandReceived { op: "next".into(), args: json!({}) });
    t.at(5.0);
    t.c.on_sync(&SyncEvent::CommandReceived { op: "next".into(), args: json!({}) });
    assert_eq!(t.current(), "s2");
    let now = t.c.clock_ms;
    assert!(!t.c.dj_brain().session.searching(now, &Knobs::default()));
    assert_eq!(heard_a(&mut t), 0.0);
}

// late DJ replies for another account must not land in this account's index
#[test]
fn late_extend_reply_stays_out_of_the_next_account() {
    let mut t = T::new("dj-late");
    t.c.online = true;
    t.c.set_dj(true);
    t.c.play(songs(1), 0);
    t.c.tick();
    let jobs = t.c.take_jobs();
    t.c.logout();
    t.c.login("https://music.example.com", "bob", "pw");
    for j in jobs {
        if let Job::Api { then, method, .. } = j {
            let r = if method == "getSimilarSongs" { similar(&["late1", "late2"]).unwrap() } else { json!({"status": "ok"}) };
            then(&mut t.c, Ok(r));
        }
    }
    assert!(t.c.dj_brain().index.get("late1").is_none());
}

#[test]
fn full_listen_and_skip_streak() {
    let mut t = T::new("dj-streak");
    t.c.set_dj(true);
    t.c.play(songs(6), 0);
    t.at(195.0); // heard to the end
    t.c.next();
    assert!(heard_a(&mut t) > 0.0);
    // quick early skips: the 2nd turns search mode on
    for _ in 0..2 {
        t.at(5.0);
        t.c.next();
    }
    let now = t.c.clock_ms;
    assert!(t.c.dj_brain().session.searching(now, &Knobs::default()));
    assert!(heard_a(&mut t) < 0.0);
}

#[test]
fn catch_refills() {
    let mut t = T::new("dj-catch");
    t.c.set_dj(true);
    let dj = |id: &str| {
        let mut s = song(id);
        s["dj"] = true.into();
        s
    };
    t.c.play(vec![song("s0"), song("s1"), song("s2"), dj("d0"), dj("d1")], 0);
    t.at(5.0);
    t.c.next();
    t.at(5.0);
    t.c.next(); // search mode: the DJ's picks go
    assert_eq!(t.ids(), ["s0", "s1", "s2"]);
    t.c.add(vec![dj("d2"), dj("d3")], 3);
    let seq = t.c.extend_seq;
    t.at(110.0); // more than half of s2: it holds the listener
    t.c.next();
    let now = t.c.clock_ms;
    assert!(!t.c.dj_brain().session.searching(now, &Knobs::default()));
    assert!(t.c.extend_seq > seq, "picks made while searching make way");
}

#[test]
fn a_dj_pick_that_catches_the_listener_is_the_new_anchor() {
    let mut t = T::new("dj-catch-anchor");
    t.c.set_dj(true);
    let mut d = song("d0");
    d["dj"] = true.into();
    t.c.play(vec![song("s0"), song("s1"), d, song("e0")], 0);
    for _ in 0..2 {
        t.at(5.0);
        t.c.next(); // the 2nd turns search mode on
    }
    assert_eq!(t.current(), "d0");
    assert_eq!(crate::dj::anchor(&t.c.queue[..3]).unwrap()["id"], "s1");
    t.at(110.0); // more than half of it
    t.c.next();
    assert_eq!(crate::dj::anchor(&t.c.queue[..3]).unwrap()["id"], "d0");
    // how the listener took a song is theirs: people listening along do not get it
    assert!(super::state::song_json(&t.c.queue[2]).get("caught").is_none());
}

#[test]
fn following_learns_nothing() {
    let mut t = T::new("dj-follow");
    t.c.set_dj(true);
    t.c.play(songs(3), 0);
    t.follow("root");
    t.at(195.0);
    t.c.next();
    assert_eq!(heard_a(&mut t), 0.0);
}

#[test]
fn account_switch_keeps_sittings_apart() {
    let mut t = T::new("dj-account");
    t.c.set_dj(true);
    t.c.play(songs(3), 0);
    t.at(195.0);
    t.c.next();
    assert!(heard_a(&mut t) > 0.0);
    t.c.logout();
    t.c.login("https://music.example.com", "bob", "pw");
    assert!(t.c.dj_brain().session.is_empty(), "bob starts empty");
}

#[test]
fn silent_tail_not_skip() {
    let mut t = T::new("dj-silence");
    t.c.set_dj(true);
    // s0: 200 s, music for the first half, then silence
    let bins = 4096usize;
    let mut body = (bins as u16).to_le_bytes().to_vec();
    body.extend((0..bins).map(|i| if i < bins / 2 { 200u8 } else { 0 })); // peaks
    body.extend((0..bins).map(|i| if i < bins / 2 { 100u8 } else { 0 })); // rms
    let dir = t.dir.join("waveforms");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(crate::disk::hashed("https://music.example.com\ns0")), body).unwrap();
    t.c.play(songs(3), 0);
    t.at(120.0); // 60 % in: the music ended at 50 %
    t.c.next();
    assert!(heard_a(&mut t) > 0.0, "counted as heard in full");
}

#[test]
fn extra_from_index() {
    let mut t = T::new("dj-extra");
    t.c.online = true;
    t.c.set_dj(true);
    t.c.play(songs(1), 0);
    for id in ["i1", "i2", "i3"] {
        let mut s = song(id);
        s["artist"] = format!("X {id}").into();
        t.c.dj_brain().index.upsert(&s, 1);
    }
    t.c.tick();
    let calls = t.run(false, |m, q| match m {
        "getSong" => ok(json!({"song": song(&q.iter().find(|(k, _)| k == "id").unwrap().1)})),
        _ => None,
    });
    assert!(has_call(&calls, "getSong?id=i"), "{calls:?}");
    assert!(t.ids().iter().any(|id| id.starts_with('i')), "{:?}", t.ids());
}


#[test]
fn reset_dj_settings_restores() {
    let mut t = T::new("dj-settings-reset");
    t.c.set_option("djSmooth", json!(90));
    t.c.set_option("radioLanguage", json!(10));
    t.c.take_changes();
    t.c.reset_dj_settings();
    assert_eq!(t.c.options["djSmooth"], json!(50));
    assert_eq!(t.c.options["radioLanguage"], json!(80));
    assert!(t.c.take_changes().options);
}

// the queue's last song played to its end, nothing after it
#[test]
fn last_song_to_the_end_learns() {
    let mut t = T::new("dj-last");
    t.c.set_dj(true);
    t.c.set_option("autoContinue", json!(false));
    t.c.play(songs(1), 0);
    t.at(199.0);
    let k = t.c.cur;
    t.c.deck_event(k, DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
    assert!(!t.c.snapshot().playing);
    assert!(heard_a(&mut t) > 0.0);
}


// genre closeness is built off the player thread; a result for an account that is gone does not land
#[test]
fn genres_built_aside_land_for_their_account_only() {
    let mut t = T::new("dj-genres-aside");
    t.c.set_dj(true);
    let metal = |id: &str, g: &str| json!({"id": id, "artist": id, "genre": g});
    t.c.dj_brain().index.upsert(&metal("m", "Heavy Metal"), 1);
    t.c.dj_brain().index.upsert(&metal("r", "Hard Rock"), 1);
    t.c.dj_brain().index.save().unwrap();
    t.c.take_jobs();
    t.c.dj_rebuild_genres();
    let jobs = t.c.take_jobs();
    assert!(t.c.dj_brain().genres.neighbors("Heavy Metal").is_empty(), "not built on the player thread");
    t.c.logout();
    t.c.login("https://music.example.com", "bob", "pw");
    t.c.dj_brain();
    for j in jobs {
        if let Job::Work { run } = j {
            run()(&mut t.c);
        }
    }
    assert!(t.c.dj_brain().genres.neighbors("Heavy Metal").is_empty(), "ana's genres stay out of bob's brain");
    t.c.logout();
    t.c.login("https://music.example.com", "ana", "pw");
    t.c.dj_brain();
    for j in t.c.take_jobs() {
        if let Job::Work { run } = j {
            run()(&mut t.c);
        }
    }
    assert!(t.c.dj_brain().genres.neighbors("Heavy Metal").iter().any(|(n, _)| n == "Hard Rock"));
}

// ------------------------------------------------------------------ the DJ's library index

fn param<'a>(q: &'a [(String, String)], k: &str) -> &'a str {
    q.iter().find(|(key, _)| key == k).map_or("", |(_, v)| v.as_str())
}

fn library(q: &[(String, String)], total: usize) -> Option<Value> {
    let off: usize = param(q, "songOffset").parse().unwrap();
    let n: usize = param(q, "songCount").parse().unwrap();
    let songs: Vec<Value> = (off..total.min(off + n)).map(|i| song(&format!("L{i}"))).collect();
    ok(json!({"searchResult3": {"song": songs}}))
}

fn indexing(name: &str) -> T {
    let mut t = T::new(name);
    t.c.online = true;
    t.c.set_dj(true);
    t.c.play(songs(1), 0);
    t
}

#[test]
fn full_scan_pages() {
    let mut t = indexing("ix-full");
    t.c.tick();
    let calls = t.run(false, |m, q| if m == "search3" { library(q, 520) } else { None });
    assert!(has_call(&calls, "search3?query=&songCount=500&songOffset=0"), "{calls:?}");
    assert!(has_call(&calls, "search3?query=&songCount=500&songOffset=500"), "{calls:?}");
    let day = crate::dj::day(t.c.clock_ms);
    let b = t.c.dj_brain();
    assert!(b.index.get("L519").is_some() && b.index.get("L0").is_some());
    assert_eq!(b.index.full_day, day);
}

// after the walk re-with's package is asked for (its manifest first); nothing of the old /sounds and /library
#[test]
fn package_after_the_walk() {
    let mut t = indexing("ix-package-ask");
    t.c.tick();
    let calls = t.run(false, |m, q| if m == "search3" { library(q, 3) } else { None });
    assert!(calls.iter().any(|c| c == "package /re-with/manifest /re-with/package"), "{calls:?}");
    assert!(!calls.iter().any(|c| c.starts_with("relay /re-with/sounds") || c.starts_with("relay /re-with/library")), "{calls:?}");
}

#[test]
fn no_full_scan_on_mobile() {
    let mut t = indexing("ix-mobile");
    t.c.set_mobile(true);
    // songs seen in DJ pools land in the index, but it was never walked: still nothing on mobile data
    t.c.dj_brain().index.upsert(&song("seen"), 1);
    t.c.tick();
    let calls = t.run(false, |m, q| if m == "search3" { library(q, 10) } else { None });
    assert!(!has_call(&calls, "search3") && !has_call(&calls, "getAlbumList2"), "{calls:?}");
}

// Wi-Fi went away halfway through the walk: the next page waits
#[test]
fn full_scan_stops_on_mobile() {
    let mut t = indexing("ix-to-mobile");
    t.c.tick();
    let jobs = t.c.take_jobs();
    t.c.set_mobile(true);
    for j in jobs {
        if let Job::Api { then, method, query, .. } = j {
            let r = if method == "search3" { library(&query, 1200).unwrap() } else { json!({"status": "ok"}) };
            then(&mut t.c, Ok(r));
        }
    }
    let calls = t.run(false, |m, q| if m == "search3" { library(q, 1200) } else { None });
    assert!(!has_call(&calls, "search3"), "{calls:?}");
    assert!(t.c.dj_brain().index.get("L499").is_some() && t.c.dj_brain().index.full_day == 0);
}

// another account's index does not wait for the last one's schedule
#[test]
fn next_account_indexes_now() {
    let mut t = indexing("ix-account");
    t.c.tick();
    t.run(false, |m, q| if m == "search3" { library(q, 10) } else { None });
    assert!(t.c.index_next > t.c.clock_ms);
    t.c.logout();
    t.c.login("https://music.example.com", "bob", "pw");
    t.c.online = true;
    t.c.play(songs(1), 0);
    t.c.tick();
    let calls = t.run(false, |m, q| if m == "search3" { library(q, 10) } else { None });
    assert!(has_call(&calls, "search3"), "{calls:?}");
}

// demo songs are nobody's listening
#[test]
fn demo_learns_nothing() {
    let mut t = T::new("dj-demo");
    t.c.set_dj(true);
    t.c.demo();
    t.at(t.c.duration() - 1.0);
    t.c.next();
    assert!(t.c.dj_brain().session.is_empty());
}

// offline too: someone else's sign-in does not inherit the queue the DJ would learn from
#[test]
fn login_as_another_while_offline_drops_the_queue() {
    let mut t = T::new("relogin-offline");
    t.c.set_dj(true);
    t.c.play(songs(3), 0);
    assert!(!t.c.online);
    t.c.login("https://music.example.com", "ana", "pw");
    assert_eq!(t.c.queue.len(), 3, "the same account keeps it");
    t.c.login("https://music.example.com", "bob", "pw");
    assert!(t.c.queue.is_empty());
}

// "ok" without the result is no library: nothing is pruned and the walk is not complete
#[test]
fn malformed_page_prunes_nothing() {
    let mut t = indexing("ix-malformed");
    t.c.dj_brain().index.upsert(&song("keep"), 1);
    t.c.tick();
    t.run(false, |m, _| if m == "search3" { ok(json!({})) } else { None });
    let b = t.c.dj_brain();
    assert!(b.index.get("keep").is_some() && b.index.full_day == 0);
    t.c.index_next = 0.0;
    t.c.tick();
    t.run(false, |m, _| if m == "search3" { ok(json!({"searchResult3": {"song": "x"}})) } else { None });
    let b = t.c.dj_brain();
    assert!(b.index.get("keep").is_some() && b.index.full_day == 0);
}

// signing in as someone else while online: replies for the old account stay out of the new one's index
#[test]
fn login_while_online_fences_old_replies() {
    let mut t = indexing("ix-relogin");
    t.c.tick();
    let jobs = t.c.take_jobs();
    t.c.extending = true; // a DJ refill was out too
    t.c.login("https://music.example.com", "bob", "pw");
    for j in jobs {
        if let Job::Api { then, method, query, .. } = j {
            let r = if method == "search3" { library(&query, 10).unwrap() } else { json!({"status": "ok"}) };
            then(&mut t.c, Ok(r));
        }
    }
    assert!(t.c.dj_brain().index.get("L0").is_none());
    assert!(t.c.queue.is_empty() && !t.c.extending, "ana's queue and pending refill do not carry over");
}

#[test]
fn incremental_newest() {
    let mut t = indexing("ix-newest");
    t.set_now(20_000.0 * 86_400_000.0);
    let day = crate::dj::day(t.c.clock_ms);
    {
        let b = t.c.dj_brain();
        b.index.upsert(&json!({"id": "old", "albumId": "known"}), day);
        b.index.full_day = day;
    }
    t.c.tick();
    let calls = t.run(false, |m, q| match m {
        "getAlbumList2" => ok(json!({"albumList2": {"album": [{"id": "new1"}, {"id": "new2"}, {"id": "known"}, {"id": "older"}]}})),
        "getAlbum" => ok(json!({"album": {"song": [song(&format!("{}-s", param(q, "id")))]}})),
        _ => None,
    });
    assert!(has_call(&calls, "getAlbumList2?type=newest&size=50&offset=0"), "{calls:?}");
    let albums: Vec<&String> = calls.iter().filter(|c| c.starts_with("getAlbum?")).collect();
    assert_eq!(albums, ["getAlbum?id=new2", "getAlbum?id=new1"], "the oldest first: what is known has nothing missing under it");
    assert!(t.c.dj_brain().index.get("new2-s").is_some());
    assert!(!has_call(&calls, "search3"));
}

#[test]
fn an_album_known_by_one_song_does_not_end_the_refresh() {
    let mut t = indexing("ix-partial");
    t.set_now(20_000.0 * 86_400_000.0);
    let day = crate::dj::day(t.c.clock_ms);
    {
        let b = t.c.dj_brain();
        b.index.upsert(&json!({"id": "old", "albumId": "known"}), day);
        b.index.upsert(&json!({"id": "heard", "albumId": "new1"}), day); // played, or from a DJ pool
        b.index.full_day = day;
    }
    t.c.tick();
    let calls = t.run(false, |m, q| match m {
        "getAlbumList2" => ok(json!({"albumList2": {"album": [
            {"id": "new1", "songCount": 2}, {"id": "new2", "songCount": 1}, {"id": "known", "songCount": 1}, {"id": "older", "songCount": 1}]}})),
        "getAlbum" => ok(json!({"album": {"song": [song(&format!("{}-s", param(q, "id")))]}})),
        _ => None,
    });
    let albums: Vec<&String> = calls.iter().filter(|c| c.starts_with("getAlbum?")).collect();
    assert_eq!(albums, ["getAlbum?id=new2", "getAlbum?id=new1"]);
}

#[test]
fn an_album_that_did_not_come_is_asked_for_again() {
    let mut t = indexing("ix-gap");
    t.set_now(20_000.0 * 86_400_000.0);
    let day = crate::dj::day(t.c.clock_ms);
    {
        let b = t.c.dj_brain();
        b.index.upsert(&json!({"id": "old", "albumId": "known"}), day);
        b.index.full_day = day;
    }
    let answer = |down: bool| {
        move |m: &str, q: &[(String, String)]| match m {
            "getAlbumList2" => ok(json!({"albumList2": {"album": [
                {"id": "new1", "songCount": 1}, {"id": "new2", "songCount": 1}, {"id": "new3", "songCount": 1}, {"id": "known", "songCount": 1}]}})),
            "getAlbum" if down && param(q, "id") == "new2" => None,
            "getAlbum" => {
                let id = param(q, "id");
                ok(json!({"album": {"song": [{"id": format!("{id}-s"), "albumId": id}]}}))
            }
            _ => None,
        }
    };
    t.c.tick();
    t.run(false, answer(true));
    t.advance(16.0 * 60_000.0); // a failed refresh tries again after 15 minutes
    t.c.tick();
    t.run(false, answer(false));
    let ix = &t.c.dj_brain().index;
    for id in ["new1-s", "new2-s", "new3-s"] {
        assert!(ix.get(id).is_some(), "{id}");
    }
}

#[test]
fn weekly_full_drops_gone_songs_only_when_complete() {
    let mut t = indexing("ix-weekly");
    t.set_now(20_000.0 * 86_400_000.0);
    let day = crate::dj::day(t.c.clock_ms);
    {
        let b = t.c.dj_brain();
        b.index.upsert(&json!({"id": "gone"}), day);
        b.index.full_day = day - 8;
    }
    // the walk breaks half way: nothing is dropped
    t.c.tick();
    t.run(false, |m, q| if m == "search3" && param(q, "songOffset") == "0" { library(q, 900) } else { None });
    assert!(t.c.dj_brain().index.get("gone").is_some());
    // a whole walk later: dropped
    t.c.index_next = 0.0;
    t.c.tick();
    t.run(false, |m, q| if m == "search3" { library(q, 900) } else { None });
    let b = t.c.dj_brain();
    assert!(b.index.get("gone").is_none() && b.index.get("L899").is_some());
    assert_eq!(b.index.full_day, day);
}

#[test]
fn unset_theme_is_basic() {
    assert_eq!(empty("theme-unset").c.theme, "basic");
    let dir = tmp("theme-saved");
    let settings: Arc<dyn Settings> = Arc::new(JsonSettings::open(dir.join("settings.json")));
    settings.set("theme", json!("nothing"));
    assert_eq!(T::with("theme-saved", dir, settings.clone()).c.theme, "nothing");
    settings.set("theme", json!("kirigami")); // removed
    assert_eq!(T::with("theme-removed", tmp("theme-removed"), settings).c.theme, "basic");
}
