//! What the decks report and what the 50 ms tick does: positions, crossfade, gapless, drift, reports, the queue end.
use super::deck::{DeckEvent, EndReason};
use super::state::PlayerCore;
use crate::i18n::tr;
use crate::queue::{Drift, drift_action, insert_songs, next_index, play_report, scrobble_due, similar_append, text};
use crate::dj::{Knobs, extra_ids, pick};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

fn now_param(clock_ms: f64) -> (String, String) {
    ("time".into(), (clock_ms as i64).to_string())
}

fn q(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn songs_of(answer: Option<Value>, key: &str) -> Vec<Value> {
    answer.and_then(|a| a[key]["song"].as_array().cloned()).unwrap_or_default()
}

/// One refill of the queue's end, as it was when asked for.
#[derive(Clone)]
struct Refill {
    seed_id: String,
    generation: u64,
    seq: u64,
    dj: bool, // the mode that picks these songs, even if it changes before they arrive
}

/// What the DJ picks from, filled by the answers.
struct DjPool {
    r: Refill,
    w: Knobs,
    searching: bool,
    day: u32,
    extra: Vec<Value>,
    songs: Vec<Value>,
    similar: Vec<String>,
    pending: usize, // answers still out
}

impl PlayerCore {
    /// The tick runs the fade, drift and position while a song plays; else 1 s is enough.
    pub fn tick_ms(&self) -> u64 {
        if (self.playing && self.station.is_empty()) || self.fading { 50 } else { 1000 }
    }

    pub fn opt(&self, key: &str) -> bool {
        self.options.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn deck_event(&mut self, k: usize, e: DeckEvent) {
        let active = k == self.cur;
        let now = self.clock_ms;
        let d = &mut self.decks[k];
        match e {
            DeckEvent::Position(Some(v)) => {
                let v = v + d.base;
                // not a stale time-pos of the previous file, or of the place before a seek
                if !d.loading && (!d.seeking || (v - d.pos).abs() < 0.5 || now - d.seek_at > 3000.0) {
                    d.pos = v;
                    d.seeking = false;
                }
            }
            DeckEvent::Position(None) => d.pos = -1.0,
            DeckEvent::Duration(v) if !d.live_transcode => d.dur = v,
            DeckEvent::Duration(_) => {} // what is left of it, or a guess: the song's own is right
            DeckEvent::Bitrate(v) => d.bitrate = v.unwrap_or(0.0),
            DeckEvent::Prop(name, Some(v)) => {
                d.props.insert(name, v);
            }
            DeckEvent::Prop(name, None) => {
                d.props.remove(&name);
            }
            DeckEvent::StartFile => {
                if active && d.appended {
                    // gapless transition inside this deck
                    d.appended = false;
                    d.loading = true;
                    d.seeking = false;
                    d.pos = -1.0;
                    d.base = 0.0;
                    d.live_transcode = d.appended_live;
                    d.gain = d.appended_gain;
                    if d.live_transcode {
                        d.dur = 0.0; // the last song's
                    }
                    let (from_dur, i) = (d.appended_from_dur, d.appended_idx);
                    d.out.drop_first();
                    self.anchor += from_dur * 1000.0;
                    let turn = self.heard(true);
                    self.idx = i;
                    self.play += 1;
                    if self.valid(i) {
                        self.decks[k].id = self.song_id(i);
                    }
                    if turn {
                        self.drop_dj_picks();
                    }
                    self.apply_gains(true); // not known when it was appended, or its album's came since
                    self.gains_fetch();
                    self.state_changed();
                    self.timer(3000, |c| c.publish());
                }
            }
            DeckEvent::FileLoaded => {
                d.loading = false;
                let pending = d.pending_seek;
                d.pending_seek = 0.0;
                let there = if d.live_transcode { (pending - d.base).abs() < 2.0 } else { pending <= 0.05 };
                if !there {
                    self.seek_deck(k, pending); // the timeline goes straight there, no 0:00 in between
                }
                self.failed = 0;
            }
            DeckEvent::EndFile { reason, error } => self.end_file(k, active, reason, &error),
        }
        self.notify_position();
    }

    fn end_file(&mut self, k: usize, active: bool, reason: EndReason, error: &str) {
        if !active {
            self.decks[k].failed |= reason == EndReason::Error; // the crossfade preload: cross_to tries it once more
            return;
        }
        if self.decks[k].appended {
            return;
        }
        if !self.station.is_empty() {
            // a stream never advances the queue
            if reason == EndReason::Error {
                self.set_status(crate::i18n::tr("Yayın açılamadı", "Could not open the stream"));
            }
            if matches!(reason, EndReason::Error | EndReason::Eof) {
                self.stop_station();
            }
            return;
        }
        match reason {
            EndReason::Error => {
                if !self.online {
                    // opened from disk before connecting: restore_queue loads it again once connected
                    self.decks[k].id.clear();
                    let n = self.playable(self.idx + 1, 1);
                    if self.offline && self.playing && self.valid(n) {
                        self.load(n, 0.0);
                    }
                    return;
                }
                let title = if self.valid(self.idx) { text(&self.queue[self.idx as usize]["title"]) } else { String::new() };
                self.set_status(format!("{} {title}: {error}", tr("Çalınamadı:", "Can't play")));
                self.failed += 1;
                if self.failed >= 3 {
                    // three in a row (server down): stop here instead of running through the queue
                    self.failed = 0;
                    self.held = self.songs.held();
                    if let Some(i) = (self.idx + 1..self.queue.len() as i64).find(|i| self.holds(*i)) {
                        self.load(i, 0.0); // the network went away: what is on disk still plays
                    } else {
                        self.decks[k].id.clear(); // play opens this song again (toggle)
                        self.set_playing(false);
                    }
                    return self.publish();
                }
                // repeat one moves on too: this song would only fail again
                let n = next_index(self.idx, self.queue.len() as i64, i32::from(self.repeat == 1));
                if n >= 0 {
                    self.load(n, 0.0);
                } else {
                    self.failed = 0;
                    self.decks[k].id.clear(); // the last song: it stays, and play tries it again (toggle)
                    self.set_playing(false);
                }
                self.publish();
            }
            EndReason::Eof => {
                if self.upcoming() >= 0 {
                    self.advance();
                } else {
                    self.heard(true); // nothing comes after it to make way for
                    self.decks[k].id.clear(); // the deck is empty: play opens the song again (toggle), from its start
                    self.decks[k].pos = -1.0;
                    self.set_playing(false);
                    self.timer(3000, |c| c.publish()); // as after a song change: followers a little behind hear the end
                }
            }
            _ => {}
        }
    }

    /// positionChanged only when something it covers changed (paused: nothing to redraw).
    pub(super) fn notify_position(&mut self) {
        if !self.station.is_empty() || !self.valid(self.idx) {
            return; // a stream has no timeline
        }
        let now = (self.position(), self.duration(), self.bitrate(), self.signal_path());
        if now != self.pos_sent {
            self.pos_sent = now;
            self.changes.position = true;
        }
    }

    /// The crossfade out of a song: never more than half of it.
    pub(super) fn fade_of(&self, dur: f64) -> f64 {
        (self.xfade as f64).min(dur / 2.0).max(0.0)
    }

    pub(super) fn cross_to(&mut self, i: i64) {
        self.cur = 1 - self.cur;
        let k = self.cur;
        self.idx = i;
        self.play += 1;
        let id = self.song_id(i);
        if self.decks[k].id != id || self.decks[k].failed {
            self.load_deck(k, &id, 0.0, true); // normally preloaded by tick
        }
        self.decks[k].out.set_volume(0.0);
        self.set_speed(k, 1.0);
        self.decks[k].out.set_paused(false);
        self.fading = true;
        self.fade_start = self.clock_ms;
        self.state_changed();
    }

    /// Natural advance: the next track's 0:00 is scheduled on the shared timeline, so peers stay locked regardless of
    /// how long each one took to buffer.
    pub(super) fn advance(&mut self) {
        let turn = self.heard(true);
        self.fade_s = self.fade_of(self.duration());
        self.anchor += (self.duration() - self.fade_s) * 1000.0;
        let n = self.upcoming();
        self.cross_to(n);
        if turn {
            self.drop_dj_picks();
        }
        self.timer(((self.xfade + 3) * 1000) as u64, |c| c.publish());
    }

    pub fn tick(&mut self) {
        self.report_playback();
        if !self.station.is_empty() {
            return self.tick_station();
        }
        if self.fading {
            self.fade();
        }
        if !self.valid(self.idx) {
            return;
        }
        self.notify_position();
        self.fill_cache();
        self.top_up();
        self.index_refresh();

        let k = self.cur;
        let d = &self.decks[k];
        if !self.playing || d.loading || d.seeking || d.pos < 0.0 {
            return;
        }
        let (pos, dur) = (d.pos, self.duration());
        self.scrobble(pos, dur);
        if !self.prepare_next(k, pos, dur) {
            self.keep_in_step(k, pos);
        }
    }

    fn tick_station(&mut self) {
        // live stream: no timeline, crossfade or prefetch
        let info = self.stream_info();
        if info != self.stream_info_sent {
            self.stream_info_sent = info;
            self.changes.stream_info = true;
        }
        if self.online {
            // the station's track counts like a song's: now playing, then the play, each for the signed-in user
            let step = self.radio_plays.update(&self.radio_id.clone(), self.radio_pos_ms, self.radio_dur);
            let id = self.radio_id.clone();
            if step.now_playing && self.opt("nowPlaying") && !self.playback_report {
                self.api("scrobble", q(&[("id", &id), ("submission", "false")]), true, |_, _| {});
            }
            if step.count && self.opt("scrobble") {
                let mut p = q(&[("id", &id), ("submission", "true")]);
                p.push(now_param(self.clock_ms));
                self.api("scrobble", p, true, |_, _| {});
            }
        }
    }

    fn fade(&mut self) {
        let (inn, out, v) = (self.cur, 1 - self.cur, self.volume);
        let k = if self.fade_s > 0.0 { ((self.clock_ms - self.fade_start) / (self.fade_s * 1000.0)).min(1.0) } else { 1.0 };
        // equal-power curve; mpv volume is cubic (gain = (vol/100)^3), hence cbrt
        self.decks[out].out.set_volume(v * (k * PI / 2.0).cos().max(0.0).cbrt());
        self.decks[inn].out.set_volume(v * (k * PI / 2.0).sin().cbrt());
        if k >= 1.0 {
            self.fading = false;
            self.decks[out].out.stop();
            self.decks[out].id.clear();
        }
    }

    /// Songs are added here when the queue ends (see top_up).
    pub(super) fn keeps_going(&self) -> bool {
        self.opt("autoContinue") && self.repeat != 1 && !self.following()
    }

    /// The queue never runs dry, also while skipping or paused: with fewer than 2 songs ahead the DJ adds a batch (the
    /// listener's "songs each time"), without DJ the queue is topped up to 2.
    fn top_up(&mut self) {
        let ahead = self.queue.len() as i64 - self.idx - 1;
        let want = if self.dj { ahead + i64::from(self.knobs().batch) } else { 2 };
        if ahead < 2
            && self.online
            && !self.extending
            && self.keeps_going()
            && self.clock_ms >= self.extend_retry
        {
            self.extend((want - ahead) as i32);
        }
    }

    /// Scrobble: "now playing" when a song starts, the play once it counts. Each device for its own user.
    fn scrobble(&mut self, pos: f64, dur: f64) {
        if self.online && self.now_sent != Some(self.play) {
            self.now_sent = Some(self.play); // marked even when off, so switching on mid-song sends nothing late
            if self.opt("nowPlaying") && !self.playback_report {
                let id = self.song_id(self.idx);
                self.api("scrobble", q(&[("id", &id), ("submission", "false")]), true, |_, _| {});
            }
        }
        if self.online && self.scrobbled != Some(self.play) && scrobble_due(pos, dur) {
            self.scrobbled = Some(self.play);
            if self.opt("scrobble") {
                let id = self.song_id(self.idx);
                let mut p = q(&[("id", &id), ("submission", "true")]);
                p.push(now_param(self.clock_ms));
                self.api("scrobble", p, true, |_, _| {});
            }
        }
    }

    /// Readies the next song near the end of this one. True: the crossfade into it began.
    fn prepare_next(&mut self, k: usize, pos: f64, dur: f64) -> bool {
        let left = dur - pos;
        let n = self.upcoming();
        if n >= 0 && !self.fading && left < self.xfade as f64 + 15.0 {
            let next = self.song_id(n);
            if self.xfade == 0 {
                // gapless: queue next inside the same deck
                if !self.decks[k].appended {
                    let src = self.source(&next);
                    let d = &mut self.decks[k];
                    d.appended = true;
                    d.appended_live = src.live_transcode;
                    d.appended_idx = n;
                    d.appended_from_dur = dur;
                    let gain = self.gain_of(&next, n);
                    let now = gain.unwrap_or_else(|| self.typical_gain());
                    let d = &mut self.decks[k];
                    d.appended_gain = gain;
                    d.out.append(&src.url, now);
                }
            } else {
                // crossfade: preload next on the other deck, paused
                if self.decks[1 - k].id != next {
                    self.load_deck(1 - k, &next, 0.0, true);
                }
                if left <= self.fade_of(dur) {
                    self.advance();
                    return true;
                }
            }
        }
        false
    }

    /// Drift vs the shared timeline: small = nudge speed (scaletempo keeps pitch), large = seek. Alone, the timeline
    /// follows us. shortcut: the speed nudge is not bit-perfect while active (drift > 150 ms); it snaps back under 30 ms.
    fn keep_in_step(&mut self, k: usize, pos: f64) {
        let expected = (self.server_now() - self.anchor) / 1000.0;
        let shared = self.following() || self.sync.has_listeners();
        let off = pos - expected;
        // shortcut: a live transcode seeks by a new stream, in whole seconds and after the server's start: up to 5 s is
        // made up by speed, or it would seek forever. Seek inside the stream when followers on a transcode stay
        // audibly apart
        let nudge = self.decks[k].live_transcode && off.abs() < 5.0;
        match drift_action(off, shared) {
            Drift::Seek if nudge => self.set_speed(k, if off > 0.0 { 0.98 } else { 1.02 }),
            Drift::Seek => self.seek_deck(k, expected), // the drift check waits until it landed (seeking)
            Drift::Slow => self.set_speed(k, 0.98),
            Drift::Fast => self.set_speed(k, 1.02),
            Drift::Steady => self.set_speed(k, 1.0),
            Drift::Reanchor => {
                // sync_state takes the anchor from the deck; the relay hears it, so a late joiner starts in step
                self.set_speed(k, 1.0);
                self.publish();
            }
            Drift::Keep => {}
        }
    }

    /// OpenSubsonic playbackReport: song, state and position to the server on each change, so Navidrome's now playing
    /// (and its plugins, e.g. Discord) sees pauses and seeks. Plays are still counted by our own scrobble.
    fn report_playback(&mut self) {
        if !self.online || !self.playback_report || !self.opt("nowPlaying") {
            return;
        }
        let d = &self.decks[self.cur];
        let over = d.id.is_empty() && !self.playing; // the queue's end, or a last song that did not open: it stays current
        let song = self.station.is_empty() && self.valid(self.idx) && !over;
        let radio = !self.station.is_empty() && !self.radio_id.is_empty() && self.radio_pos_ms > 0.0; // a library track the listener reached
        if song && (d.loading || d.pos < 0.0) {
            return; // wait for the real position
        }
        // The station moved to a new track but the listener still hears the old one (stream buffer): leave the server as it is.
        if !self.station.is_empty() && !self.radio_id.is_empty() && !radio {
            return;
        }
        let id = if song { self.song_id(self.idx) } else if radio { self.radio_id.clone() } else { self.report.sent.id.clone() };
        let state = if !song && !radio { "stopped" } else if self.playing { "playing" } else { "paused" };
        if id.is_empty() {
            return;
        }
        let pos = if song { d.pos * 1000.0 } else if radio { self.radio_pos_ms } else { 0.0 };
        let clock = self.clock_ms;
        if !self.report.due(&play_report(&id, state, pos, clock), clock, 1000.0) {
            return;
        }
        let p = q(&[
            ("mediaId", &id),
            ("mediaType", "song"),
            ("positionMs", &(pos.round() as i64).to_string()),
            ("state", state),
            ("ignoreScrobble", "true"),
        ]);
        self.api("reportPlayback", p, true, |_, _| {});
    }

    /// Queue end. DJ off: Navidrome's getSimilarSongs as it comes (random songs when it has nothing new). DJ on:
    /// Navidrome's similar songs as the backbone, with songs of the seed's genre and the index's best fits (getSong)
    /// for when it has few, picked by dj::pick; a listener looking for something else also gets a wider pool. Only the
    /// root extends; followers get the songs with its next state.
    pub(super) fn extend(&mut self, need: i32) {
        // DJ: Navidrome is asked about the listener's own last song (the anchor) and the last song queued by turns (see
        // dj::seed); the picks follow on from the last song queued. Without DJ the current song.
        let seed = if self.dj {
            self.seed_turn += 1;
            crate::dj::seed(&self.queue, self.seed_turn - 1).cloned().unwrap_or_default()
        } else {
            self.queue[self.idx as usize].clone()
        };
        self.extend_seq += 1;
        let r = Refill { seed_id: text(&seed["id"]), generation: self.generation, seq: self.extend_seq, dj: self.dj };
        self.extending = true;
        if r.dj { self.extend_dj(r, need) } else { self.extend_plain(r) }
    }

    /// Appends what is still new; nothing new (network down, tiny library) tries again in 15 s.
    fn refill(&mut self, r: &Refill, songs: &[Value]) {
        if r.seq != self.extend_seq {
            return; // superseded: a skip streak wants looser picks
        }
        self.extending = false;
        let seed_there = self.queue.iter().any(|s| text(&s["id"]) == r.seed_id);
        if r.generation != self.generation || !seed_there || !self.valid(self.idx) {
            return; // logged out or a new queue was played meanwhile
        }
        let mut add = similar_append(&self.queue, songs);
        if r.dj {
            let batch = i64::from(self.knobs().batch);
            let room = (batch + 1 - (self.queue.len() as i64 - self.idx - 1)).max(0) as usize; // skips while waiting
            add.truncate(room);
        } else {
            for s in &mut add {
                s["auto"] = true.into(); // automatic, not a DJ pick: no DJ badge, but "back" and skips may drop it
            }
        }
        if add.is_empty() {
            self.extend_retry = self.clock_ms + 15000.0;
            return;
        }
        self.make_room(add.len());
        insert_songs(Arc::make_mut(&mut self.queue), -1, &add, 2);
        self.queue_edited();
    }

    fn extend_plain(&mut self, r: Refill) {
        self.api("getSimilarSongs", q(&[("id", &r.seed_id)]), true, move |c, a| {
            let songs = songs_of(a, "similarSongs");
            if !similar_append(&c.queue, &songs).is_empty() {
                return c.refill(&r, &songs);
            }
            c.api("getRandomSongs", q(&[("size", "10")]), true, move |c, a| c.refill(&r, &songs_of(a, "randomSongs")));
        });
    }

    fn extend_dj(&mut self, r: Refill, need: i32) {
        let w = Knobs { batch: need, ..self.knobs() };
        let (now, day) = (self.clock_ms, crate::dj::day(self.clock_ms));
        let searching = self.dj_brain().session.searching(now, &w);
        let at = ((self.idx + 1).max(0) as usize).min(self.queue.len());
        let history = self.queue[..at].to_vec();
        let extra = extra_ids(&self.brain.as_ref().unwrap().1, &history, &self.queue[at..], &w, day, &mut self.rng);
        // bare ({"id"}): fetched only if picked; after Navidrome's songs, so a song both sent stays whole
        let extra: Vec<Value> = extra.iter().map(|id| serde_json::json!({ "id": id })).collect();
        let mut calls = vec![("getSimilarSongs", q(&[("id", &r.seed_id), ("count", "50")]), "similarSongs", true)];
        // songs of the genre where the music is now (the last song queued), whichever song Navidrome is asked about
        let genre = self.queue.last().map(|m| text(&m["genre"]).to_string()).unwrap_or_default();
        if !genre.is_empty() {
            calls.push(("getRandomSongs", q(&[("size", "50"), ("genre", &genre)]), "randomSongs", false));
        }
        if searching {
            calls.push(("getRandomSongs", q(&[("size", "100")]), "randomSongs", false)); // something else
        }
        let pool = DjPool { r, w, searching, day, extra, songs: vec![], similar: vec![], pending: calls.len() };
        let pool = Arc::new(Mutex::new(pool));
        for (method, params, key, is_similar) in calls {
            let pool = pool.clone();
            self.api(method, params, true, move |c, a| {
                let mut p = pool.lock().unwrap();
                let got = songs_of(a, key);
                if is_similar {
                    p.similar.extend(got.iter().map(|s| text(&s["id"])));
                }
                p.songs.extend(got);
                p.pending -= 1;
                if p.pending == 0 {
                    c.dj_picks(&mut p);
                }
            });
        }
    }

    /// Every answer is in: the DJ picks from them.
    fn dj_picks(&mut self, p: &mut DjPool) {
        if p.r.generation != self.generation || p.r.seq != self.extend_seq {
            return; // another account or a new direction: these songs are not for this index
        }
        let at = ((self.idx + 1).max(0) as usize).min(self.queue.len());
        p.songs.append(&mut p.extra);
        let pool = similar_append(&self.queue, &p.songs);
        self.dj_brain();
        let brain = &mut self.brain.as_mut().unwrap().1;
        let picked = pick(brain, &pool, &self.queue[..at], &self.queue[at..], &p.similar, &p.r.seed_id, &p.w, p.searching, p.day, &mut self.rng);
        self.fetch_bare(&p.r, picked);
    }

    /// Picks from the index came bare: fetch them whole, keep the order, drop the ones that fail.
    fn fetch_bare(&mut self, r: &Refill, picked: Vec<Value>) {
        let bare: Vec<usize> = (0..picked.len()).filter(|&i| crate::dj::bare(&picked[i])).collect();
        if bare.is_empty() {
            return self.refill_dj(r, picked);
        }
        let ids: Vec<String> = bare.iter().map(|&i| text(&picked[i]["id"])).collect();
        let done = Arc::new(Mutex::new((picked, bare.len()))); // the picks, and the fetches still out
        for (i, id) in bare.into_iter().zip(ids) {
            let (done, r) = (done.clone(), r.clone());
            self.api("getSong", q(&[("id", &id)]), true, move |c, a| {
                let mut d = done.lock().unwrap();
                if let Some(song) = a.map(|a| a["song"].clone()).filter(Value::is_object) {
                    let why = d.0[i]["djWhy"].clone();
                    d.0[i] = song;
                    d.0[i]["djWhy"] = why;
                } else if let Some(b) = c.brain.as_mut().filter(|_| r.generation == c.generation) {
                    b.1.gone.insert(id);
                }
                d.1 -= 1;
                if d.1 == 0 && r.generation == c.generation && r.seq == c.extend_seq {
                    c.refill_dj(&r, std::mem::take(&mut d.0));
                }
            });
        }
    }

    fn refill_dj(&mut self, r: &Refill, picked: Vec<Value>) {
        let mut songs: Vec<Value> = picked.into_iter().filter(|s| !crate::dj::bare(s)).collect();
        for s in &mut songs {
            s["dj"] = true.into(); // so a skip streak can swap the DJ's own picks, never the listener's
        }
        self.refill(r, &songs);
    }

    /// Keeps the DJ's library index fresh: the whole library (search3, 500 a page) when it is empty or a week old and
    /// the network is not metered; otherwise the newest albums down to the first one it knows. Every 6 hours.
    pub(super) fn index_refresh(&mut self) {
        if !self.dj || !self.online || self.index_busy || self.clock_ms < self.index_next || self.following() {
            return;
        }
        let day = crate::dj::day(self.clock_ms);
        let mobile = self.mobile;
        let ix = &self.dj_brain().index;
        // songs from DJ pools land in the index too: only a whole walk makes it the library's
        let (never, stale) = (ix.full_day == 0, ix.full_day.saturating_add(7) <= day);
        if never && mobile {
            self.index_next = self.clock_ms + 15.0 * 60_000.0; // until Wi-Fi
            return;
        }
        self.index_busy = true;
        if (never || stale) && !mobile {
            self.index_page(0, HashSet::new());
        } else {
            self.index_newest(0, vec![]);
        }
    }

    fn index_done(&mut self, ok: bool) {
        self.index_busy = false;
        self.index_next = self.clock_ms + if ok { 6.0 * 3_600_000.0 } else { 15.0 * 60_000.0 };
        let _ = self.dj_brain().index.save();
        self.dj_rebuild_genres();
        self.library_fetch();
    }

    /// The loudness gain (dB) the song plays at: 0 with normalization off; its album's when the queue plays the album in
    /// a row (the song before or after it is from the same album), else its own. None: re-with's gain not known (yet).
    /// `at`: the queue place the deck plays it from, when that holds it.
    pub(super) fn gain_of(&self, id: &str, at: i64) -> Option<f64> {
        if !self.options.get("loudness").and_then(Value::as_bool).unwrap_or(true) || id.starts_with("station:") {
            return Some(0.0);
        }
        let (own, album) = *self.gains.get(id)?;
        // a song may be in the queue twice: the deck's place, else the nearest
        let i = Some(at).filter(|&i| self.valid(i) && self.song_id(i) == id).or_else(|| {
            (0..self.queue.len() as i64).filter(|&i| self.song_id(i) == id).min_by_key(|i| (i - self.idx).abs())
        });
        Some(f64::from(if i.is_some_and(|i| self.album_in_a_row(i)) { album.unwrap_or(own) } else { own }))
    }

    /// The gain for a song re-with has not measured yet: the median of the songs it has (0 dB with none), so it is
    /// not louder than the rest by the median's dB (-7 dB on a typical library) while a first pass runs. Never above
    /// 0 dB: without its own peak, a boost could clip the song.
    pub(super) fn typical_gain(&self) -> f64 {
        let mut g: Vec<f32> = self.gains.values().map(|g| g.0).collect();
        if g.is_empty() {
            return 0.0;
        }
        let mid = g.len() / 2;
        f64::from(*g.select_nth_unstable_by(mid, f32::total_cmp).1).min(0.0)
    }

    /// The song at queue index `i` has another song of its album right before or after it (not itself again).
    fn album_in_a_row(&self, i: i64) -> bool {
        let album_of = |i: i64| self.valid(i).then(|| text(&self.queue[i as usize]["albumId"])).filter(|a| !a.is_empty());
        let other = |j: i64| album_of(i).is_some_and(|a| album_of(j) == Some(a)) && self.song_id(j) != self.song_id(i);
        other(i - 1) || other(i + 1)
    }

    /// The queue place deck `k` plays from: the playing one, else the next (preloaded).
    pub(super) fn deck_at(&self, k: usize) -> i64 {
        if k == self.cur { self.idx } else { self.upcoming() }
    }

    /// Sets the decks' gains: `all`, every one again (the setting or re-with's gains changed); else only those not
    /// known at load, only a changed one reaching the deck. A gain
    /// still unknown plays at the typical gain and stays unknown, so re-with's answer still sets it.
    pub(super) fn apply_gains(&mut self, all: bool) {
        for k in 0..2 {
            let id = self.decks[k].id.clone();
            if id.is_empty() || (!all && self.decks[k].gain.is_some()) {
                continue;
            }
            let g = self.gain_of(&id, self.deck_at(k));
            if g.is_none() && !all {
                continue;
            }
            let now = g.unwrap_or_else(|| self.typical_gain());
            let d = &mut self.decks[k];
            if g.is_none() || d.gain != g {
                d.out.set_gain(now);
            }
            d.gain = g;
        }
    }

    /// re-with's gains for the songs around the playing one that have none yet, or no album gain while the queue
    /// plays their album in a row (re-with has none until every song of the album is measured). An older re-with (no
    /// /gains) or none: the songs play at 0 dB.
    pub(super) fn gains_fetch(&mut self) {
        self.gains_fetch_at(0);
    }

    /// `attempt`: how many asks in a row failed (no answer). shortcut: an ask that fails is repeated 3 times, after 5,
    /// 15 and 45 s, then left to the next song change; an older re-with (no /gains) is so asked 4 times per song.
    fn gains_fetch_at(&mut self, attempt: u32) {
        if !self.online || self.login.token.is_empty() || !self.options.get("loudness").and_then(Value::as_bool).unwrap_or(true) {
            return;
        }
        // an album gain asked for again at most every 10 minutes: one song of the album may never be measured
        let now = self.clock_ms;
        let again = |c: &Self, id: &str| c.gains_asked.get(id).is_none_or(|t| now - t >= 600_000.0);
        let ids: Vec<String> = (self.idx - 1..=self.idx + 5)
            .filter(|&i| self.valid(i))
            .filter(|&i| {
                let id = self.song_id(i);
                self.gains.get(&id).is_none_or(|g| g.1.is_none() && self.album_in_a_row(i) && again(self, &id))
            })
            .map(|i| self.song_id(i))
            .collect();
        for id in ids.iter().filter(|id| self.gains.contains_key(*id)) {
            self.gains_asked.insert(id.clone(), now);
        }
        if ids.is_empty() {
            return;
        }
        let relay = text(self.options.get("relayUrl").unwrap_or(&Value::Null));
        let Some(url) = crate::relay::url(&self.login.server, &relay, &["gains"]) else { return };
        let generation = self.generation;
        let epoch = self.gains_epoch;
        let asked = ids.clone();
        let then = move |c: &mut PlayerCore, r: Option<Vec<u8>>| {
            if generation != c.generation || epoch != c.gains_epoch {
                return; // another account's, or older than the library answer since
            }
            let Some(b) = r else {
                for id in &asked {
                    c.gains_asked.remove(id); // it failed: the retry may ask for its album gains again
                }
                if attempt < 3 {
                    c.timer(5000 * 3u64.pow(attempt), move |c| {
                        if generation == c.generation {
                            c.gains_fetch_at(attempt + 1); // asks for what is still missing around the playing song
                        }
                    });
                }
                return;
            };
            c.gains_got(crate::relay::gains(&b));
        };
        let body = serde_json::to_vec(&ids).unwrap_or_default();
        self.jobs.push(super::Job::Relay { url, login: self.login.clone(), body, then: Box::new(then) });
    }

    fn gains_got(&mut self, gains: Vec<(String, (f32, Option<f32>))>) {
        for (id, (own, album)) in gains {
            // an older answer (out of order) has no album gain where a newer one had
            let album = album.or_else(|| self.gains.get(&id).and_then(|g| g.1));
            self.gains.insert(id, (own, album));
        }
        self.apply_gains(true); // an album gain may have come for a deck already at its own
        self.save_package_soon();
    }

    pub(super) fn package_file(&self) -> std::path::PathBuf {
        self.cache_dir.join("package.json")
    }

    /// What the last run kept of re-with's package, from disk, for this login: the gains (the first song of a start,
    /// also offline or before the relay answers, opens at its own gain instead of the typical one), the manifest's etag
    /// and the hash of every song held. re-with's answers replace them as they come.
    pub(super) fn load_local_package(&mut self) {
        let Ok(bytes) = std::fs::read(self.package_file()) else { return };
        let Ok(o) = serde_json::from_slice::<Value>(&bytes) else { return };
        if text(&o["server"]) != self.login.server || text(&o["user"]) != self.login.user {
            return;
        }
        self.gains = crate::relay::gains(o["gains"].to_string().as_bytes()).into_iter().collect();
        self.package_etag = text(&o["etag"]);
        self.package_have = o["have"].as_object().map_or_else(Default::default, |m| {
            m.iter().filter_map(|(id, h)| Some((id.clone(), h.as_str()?.to_string()))).collect()
        });
        self.changes.options = true;
    }

    /// package.json, debounced 5 s: an answer or two per song change would else write the whole library each time.
    /// shortcut: ~90 bytes a song (7 500 songs: 700 KB), rewritten whole; a split file when libraries get far bigger.
    fn save_package_soon(&mut self) {
        if self.login.token.is_empty() {
            return;
        }
        self.gains_save_seq += 1;
        let seq = self.gains_save_seq;
        self.timer(5000, move |c| {
            if seq != c.gains_save_seq {
                return; // newer one pending, or logged out meanwhile
            }
            let gains: serde_json::Map<String, Value> = c.gains.iter().map(|(id, (own, album))| (id.clone(), json!([own, album]))).collect();
            let body = json!({"server": c.login.server, "user": c.login.user, "etag": c.package_etag, "have": c.package_have, "gains": gains});
            let _ = std::fs::create_dir_all(&c.cache_dir);
            let _ = crate::disk::write_atomic(&c.package_file(), body.to_string().as_bytes());
        });
    }

    /// re-with's package, after each walk: what changed in the songs this login sees (waveforms, sounds, gains), checked
    /// against the hashes of its manifest (`waveform::sync`, in the background). Waveforms go to the disk cache, so the
    /// seek bar and the DJ's reading of a song find them at once. A re-with without /manifest, or none: nothing comes,
    /// the gains are asked for per song and waveforms as they play. shortcut: a phone on mobile data fetches the waveforms too (~50 MB for 7 500 songs, once); no
    /// metered-link check yet.
    pub(super) fn library_fetch(&mut self) {
        if !self.online || self.login.token.is_empty() {
            return;
        }
        let relay = text(self.options.get("relayUrl").unwrap_or(&Value::Null));
        let (Some(manifest), Some(package)) = (
            crate::relay::url(&self.login.server, &relay, &["manifest"]),
            crate::relay::url(&self.login.server, &relay, &["package"]),
        ) else {
            return;
        };
        let generation = self.generation;
        let then = move |c: &mut PlayerCore, r: Option<crate::waveform::Package>| {
            if generation != c.generation {
                return; // another account's
            }
            if let Some(p) = r {
                c.package_got(p);
            }
        };
        self.jobs.push(super::Job::Package {
            manifest,
            package,
            login: self.login.clone(),
            etag: self.package_etag.clone(),
            have: self.package_have.clone(),
            then: Box::new(then),
        });
    }

    /// What a sync brought, applied: its sounds to the index, its gains to the songs, the songs it dropped gone.
    pub(super) fn package_got(&mut self, p: crate::waveform::Package) {
        for id in &p.removed {
            self.gains.remove(id);
        }
        let (mut sounds, mut gains) = (serde_json::Map::new(), serde_json::Map::new());
        for r in &p.records {
            let json = |t: &str| (!t.is_empty()).then(|| serde_json::from_str::<Value>(t).ok()).flatten();
            match json(&r.gain) {
                Some(g) => gains.insert(r.id.clone(), g),
                None => self.gains.remove(&r.id).and(None), // a song that lost its gain
            };
            if let Some(s) = json(&r.sound) {
                sounds.insert(r.id.clone(), s);
            }
        }
        let mut have = p.have;
        let found = crate::relay::sounds(Value::Object(sounds.clone()).to_string().as_bytes());
        let ix = &mut self.dj_brain().index;
        // a sound that did not read, or for a song the index has not got yet (a walk cut short), is not held: the next
        // sync asks for it again
        let mut whole = p.complete;
        let read: HashSet<&String> = found.iter().map(|(f, _)| f).collect();
        for id in sounds.keys().filter(|id| !read.contains(id)) {
            have.remove(id);
            whole = false;
        }
        let mut stored = vec![];
        for (id, s) in found {
            if ix.get(&id).is_some() {
                ix.set_sound(&id, s);
                stored.push(id);
            } else {
                have.remove(&id);
                whole = false;
            }
        }
        if ix.save().is_err() {
            // not on the disk: not held either, or the next start would not ask for them again
            for id in stored {
                have.remove(&id);
            }
            whole = false;
        }
        for (id, g) in crate::relay::gains(Value::Object(gains).to_string().as_bytes()) {
            self.gains.insert(id, g);
        }
        self.package_etag = if whole { p.etag } else { String::new() };
        self.package_have = have;
        self.changes.options = true; // the settings show what is held
        self.gains_epoch += 1; // a /gains answer asked for before this is older than it
        self.apply_gains(true);
        self.gains_asked.clear(); // the asks it made stale count for nothing: one more each (snapshots come 6 h apart)
        self.save_package_soon();
        self.gains_fetch(); // what the dropped answers held and the package lacks, asked for again
    }

    fn index_page(&mut self, offset: usize, mut ids: HashSet<String>) {
        const PAGE: usize = 500;
        const MAX_SONGS: usize = 1_000_000;
        let generation = self.generation;
        let off = offset.to_string();
        let query = q(&[("query", ""), ("songCount", "500"), ("songOffset", &off), ("artistCount", "0"), ("albumCount", "0")]);
        self.api("search3", query, true, move |c, r| {
            if generation != c.generation {
                return c.index_busy = false;
            }
            // half a walk, or "ok" with no result in it: nothing is dropped
            let Some(res) = r.as_ref().map(|r| &r["searchResult3"]).filter(|v| v.is_object()) else { return c.index_done(false) };
            let day = crate::dj::day(c.clock_ms);
            let songs = match res.get("song") {
                None => vec![], // the last page was full
                Some(Value::Array(a)) => a.clone(),
                Some(_) => return c.index_done(false),
            };
            let ix = &mut c.dj_brain().index;
            for s in &songs {
                ix.upsert(s, day);
                ids.insert(text(&s["id"]));
            }
            if songs.len() == PAGE {
                if c.mobile {
                    return c.index_done(false); // on mobile data now: the rest waits for Wi-Fi
                }
                if offset + PAGE < MAX_SONGS {
                    return c.index_page(offset + PAGE, ids);
                }
                // a server that never stops: keep what came, prune nothing, count it as walked
            } else {
                let brain = c.dj_brain();
                brain.index.retain(&ids); // the end: songs the walk did not meet are gone
                brain.gone.clear();
            }
            c.dj_brain().index.full_day = day;
            c.index_done(true);
        });
    }

    /// Newest albums first, a page of 50 at a time, until one the index has whole (20 pages at most); then the ones before
    /// it, `todo`, the oldest first: when one does not come, the next refresh goes on from there.
    fn index_newest(&mut self, page: usize, mut todo: Vec<String>) {
        const SIZE: usize = 50;
        let generation = self.generation;
        let off = (page * SIZE).to_string();
        self.api("getAlbumList2", q(&[("type", "newest"), ("size", "50"), ("offset", &off)]), true, move |c, r| {
            if generation != c.generation {
                return c.index_busy = false;
            }
            let Some(r) = r else { return c.index_done(false) };
            let albums = r["albumList2"]["album"].as_array().cloned().unwrap_or_default();
            let ix = &c.dj_brain().index;
            for a in &albums {
                let id = text(&a["id"]);
                if ix.has_album(&id, a["songCount"].as_u64().unwrap_or(1).max(1) as usize) {
                    return c.index_albums(todo);
                }
                todo.push(id);
            }
            if albums.len() == SIZE && page + 1 < 20 { c.index_newest(page + 1, todo) } else { c.index_albums(todo) }
        });
    }

    fn index_albums(&mut self, mut todo: Vec<String>) {
        let Some(id) = todo.pop() else { return self.index_done(true) };
        let generation = self.generation;
        self.api("getAlbum", q(&[("id", &id)]), true, move |c, r| {
            if generation != c.generation {
                return c.index_busy = false;
            }
            let Some(r) = r else { return c.index_done(false) };
            let day = crate::dj::day(c.clock_ms);
            let ix = &mut c.dj_brain().index;
            for s in r["album"]["song"].as_array().into_iter().flatten() {
                ix.upsert(s, day);
            }
            c.index_albums(todo);
        });
    }
}
