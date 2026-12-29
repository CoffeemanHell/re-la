//! Follows Navidrome's library scans: after each one (and at start) every song without a current waveform, sound or
//! loudness is made, `workers` songs at a time (each downloaded once for all three); songs gone from the library lose
//! theirs.
use super::decode::Fault;
use super::navidrome::{Account, Fetch, Navidrome};
use super::sound::Sound;
use super::{Store, decode, safe_id};
use crate::status::{Phase, Progress, Working};
use futures_util::StreamExt;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The longest one song's decode may take.
const DECODE_LIMIT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub struct WaveformConfig {
    pub dir: PathBuf,
    pub account: Account,
    pub ffmpeg: String,
    /// How often Navidrome's scan status is asked.
    pub poll: Duration,
    /// Songs worked on at once: as many as there are cores makes a pass as fast as the machine allows; ffmpeg runs
    /// at the lowest priority, so Navidrome's own work goes first.
    pub workers: usize,
}

/// Songs whose file ffmpeg can't decode, by id: Navidrome's row of it then (`Song::row`), when, and why. Not fetched
/// again until the row changes, `BROKEN_FOR` is over (a pass of its own then) or re-with starts anew.
type Broken = Arc<Mutex<HashMap<String, (u64, tokio::time::Instant, String)>>>;

/// A file repaired without a trace in Navidrome's row is found after this long.
const BROKEN_FOR: Duration = Duration::from_secs(7 * 24 * 3600);

/// Opens the folder and starts the scanner; the store is shared with the endpoint, `progress` with
/// `re-with status`. Must run inside tokio.
pub fn start(
    cfg: WaveformConfig,
    http: reqwest::Client,
    navidrome: String,
    progress: Arc<Mutex<Progress>>,
) -> std::io::Result<Arc<Mutex<Store>>> {
    let store = Arc::new(Mutex::new(Store::open(cfg.dir)?));
    let nd = Arc::new(Navidrome::new(http, navidrome, cfg.account));
    let (s, ffmpeg, poll, workers) = (store.clone(), cfg.ffmpeg, cfg.poll, cfg.workers);
    progress.lock().unwrap().phase = Phase::Waiting;
    tokio::spawn(async move {
        let mut seen: Option<Option<String>> = None; // lastScan of the last whole pass; None: none yet
        let broken = Broken::default();
        let mut rest = Phase::Waiting; // what the screen says between passes
        loop {
            let status = nd.scan_status().await;
            {
                let mut p = progress.lock().unwrap();
                p.scanning = status.as_ref().map(|s| s.0);
                match &status {
                    Some((_, last)) => {
                        p.last_scan.clone_from(last);
                        if p.phase == Phase::Unreachable {
                            // a pass cut short is not done: only the last whole pass's phase may come back
                            p.phase = if seen.as_ref() == Some(last) { rest } else { Phase::Waiting };
                        }
                    }
                    None => p.phase = Phase::Unreachable,
                }
            }
            {
                let mut b = broken.lock().unwrap();
                let n = b.len();
                b.retain(|_, (_, at, _)| at.elapsed() < BROKEN_FOR);
                if b.len() < n {
                    seen = None; // tried again now, not only after Navidrome's next scan
                }
            }
            if let Some((false, last)) = status
                && seen.as_ref() != Some(&last)
                && pass(&nd, &s, &ffmpeg, workers, &last, &progress, &broken).await
            {
                seen = Some(last);
                rest = progress.lock().unwrap().phase;
            }
            tokio::time::sleep(poll).await;
        }
    });
    Ok(store)
}

/// One pass over the library after the scan that ended at `last`. false: not done (no list, a scan started
/// meanwhile, Navidrome went away), try again at the next poll.
async fn pass(
    nd: &Arc<Navidrome>,
    store: &Arc<Mutex<Store>>,
    ffmpeg: &str,
    workers: usize,
    last: &Option<String>,
    progress: &Arc<Mutex<Progress>>,
    broken: &Broken,
) -> bool {
    let set = |phase| progress.lock().unwrap().phase = phase;
    {
        // a new pass: the last one's numbers and errors would read as this one's
        let mut p = progress.lock().unwrap();
        let (scanning, last_scan) = (p.scanning, p.last_scan.take());
        *p = Progress { phase: Phase::Listing, scanning, last_scan, ..Progress::default() };
    }
    let Some(songs) = nd.songs().await else {
        set(Phase::Unreachable);
        return false;
    };
    // a scan that started while the pages were read may have shifted them: such a list must delete nothing
    if nd.scan_status().await.as_ref().is_none_or(|(scanning, l)| *scanning || l != last) {
        set(Phase::Waiting);
        return false;
    }
    if songs.is_empty() && !store.lock().unwrap().ids().is_empty() {
        // the account lost its libraries, or the music disk is not mounted: hours of work are not thrown away for that
        set(Phase::Empty);
        return false;
    }
    let todo: Vec<_> = {
        let mut st = store.lock().unwrap();
        let live: HashSet<&str> = songs.iter().map(|s| s.id.as_str()).collect();
        for id in st.ids() {
            if !live.contains(id.as_str()) {
                st.remove(&id);
            }
        }
        st.set_albums(songs.iter().map(|s| (s.id.as_str(), s.album.as_str())));
        for s in &songs {
            if st.sound_key(&s.id).is_some() && !st.sound_current(&s.id, &s.key) {
                st.forget_sound(&s.id); // made from another file: not served, even if this pass ends early
            }
            if !st.loud_current(&s.id, &s.key) {
                st.forget_loud(&s.id);
            }
        }
        songs
            .iter()
            .filter(|s| safe_id(&s.id) && (!st.wave_current(&s.id, &s.key) || !st.sound_current(&s.id, &s.key) || !st.loud_current(&s.id, &s.key)))
            .cloned()
            .collect()
    };
    let (skipped, todo): (Vec<_>, Vec<_>) = {
        let b = broken.lock().unwrap();
        todo.into_iter().partition(|s| b.get(&s.id).is_some_and(|(row, ..)| *row == s.row))
    };
    if !todo.is_empty() {
        eprintln!("waveforms: {} songs to make", todo.len());
    }
    let needs = {
        let st = store.lock().unwrap();
        let wave = todo.iter().filter(|s| !st.wave_current(&s.id, &s.key)).count();
        let loud = todo.iter().filter(|s| !st.loud_current(&s.id, &s.key)).count();
        (wave, todo.iter().filter(|s| !st.sound_current(&s.id, &s.key)).count(), loud)
    };
    {
        let mut p = progress.lock().unwrap();
        (p.phase, p.total, p.done, p.failed, p.sound_failed) = (Phase::Working, skipped.len() + todo.len(), 0, skipped.len(), 0);
        p.last_error = skipped.last().and_then(|s| Some(format!("{}: {}", s.title, broken.lock().unwrap().get(&s.id)?.2)));
        (p.need_wave, p.need_sound, p.need_loud) = needs;
        p.pass_start = Some(Instant::now());
    }
    let work = store.lock().unwrap().work_dir();
    let ctx = Arc::new(Ctx { nd: nd.clone(), store: store.clone(), ffmpeg: ffmpeg.into(), progress: progress.clone(), work, broken: broken.clone(), stopping: Default::default() });
    // `workers` songs at once (each its own ffmpeg, niced). The first one that finds Navidrome gone stops the pass:
    // no new song starts, the ones under way finish. Each is a task of its own: the samples are measured in here, which
    // on one task would be one core for all of them.
    let run = |song| {
        let ctx = ctx.clone();
        tokio::spawn(async move { ctx.one(song).await })
    };
    let mut runs = futures_util::stream::iter(todo).map(run).buffer_unordered(workers.max(1));
    let mut stop = None;
    while let Some(r) = runs.next().await {
        let r = r.unwrap_or_else(|e| {
            ctx.failed(e.to_string()); // a panic: that song's alone
            Ok(())
        });
        if let Err(s) = r {
            ctx.stopping.store(true, std::sync::atomic::Ordering::Relaxed);
            // Navidrome gone wins over downloads off: that pass is not done and must be tried again
            if !matches!(stop, Some(Stop::Unreachable(_))) {
                stop = Some(s);
            }
        }
    }
    drop(runs);
    let mut p = progress.lock().unwrap();
    p.working.clear();
    match stop {
        Some(Stop::Unreachable(e)) => {
            eprintln!("waveforms: Navidrome unreachable ({e}); the pass goes on at the next poll");
            p.phase = Phase::Unreachable;
            false // not done: the songs left wait for Navidrome, not for its next scan
        }
        Some(Stop::Disabled) => {
            eprintln!("waveforms: Navidrome has downloads disabled (EnableDownloads); nothing can be made");
            p.phase = Phase::DownloadsOff;
            true // tried; the next scan tries again
        }
        None => {
            p.phase = Phase::Current;
            true
        }
    }
}

/// Why a pass stops before its end.
enum Stop {
    Unreachable(String),
    Disabled,
}

struct Ctx {
    nd: Arc<Navidrome>,
    store: Arc<Mutex<Store>>,
    ffmpeg: String,
    progress: Arc<Mutex<Progress>>,
    work: PathBuf,
    broken: Broken,
    stopping: std::sync::atomic::AtomicBool,
}

impl Ctx {
    fn step(&self, id: &str, step: &'static str) {
        if let Some(w) = self.progress.lock().unwrap().working.iter_mut().find(|w| w.id == id) {
            w.step = step;
        }
    }

    fn failed(&self, e: String) {
        let mut p = self.progress.lock().unwrap();
        p.failed += 1;
        p.last_error = Some(e);
    }

    /// One song: downloaded once, then its sound, its waveform and its loudness, each only if missing.
    async fn one(&self, song: super::navidrome::Song) -> Result<(), Stop> {
        if self.stopping.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(()); // the pass is over: left for the next one
        }
        let w = Working { id: song.id.clone(), title: song.title.clone(), step: "download", started: Instant::now() };
        self.progress.lock().unwrap().working.push(w);
        let r = self.make(&song).await;
        self.progress.lock().unwrap().working.retain(|w| w.id != song.id);
        r
    }

    async fn make(&self, song: &super::navidrome::Song) -> Result<(), Stop> {
        let (store, ffmpeg) = (&self.store, self.ffmpeg.as_str());
        let file = self.work.join(&song.id);
        let (need_wave, need_sound, need_loud) = {
            let st = store.lock().unwrap();
            (!st.wave_current(&song.id, &song.key), !st.sound_current(&song.id, &song.key), !st.loud_current(&song.id, &song.key))
        };
        let fetched = self.nd.download(&song.id, &file).await;
        if fetched.is_ok() && need_sound {
            self.step(&song.id, "sound");
            // its own result: a song whose sound can't be worked out still gets its waveform, and the other way round
            let made = match decode::sound(ffmpeg, &file, DECODE_LIMIT).await {
                // nothing to hear (silence, a few seconds): kept as such, not tried again every pass
                Err(Fault::File(e)) if e == "no audio" => Ok(Sound { bpm: 0.0, key: 0, energy: -1.0, intro: -1.0, outro: -1.0, lufs: -70.0, steady: 0.0, print: [0.0; super::sound::PRINT] }),
                r => r.map_err(|e| e.to_string()),
            };
            if let Err(e) = made.and_then(|s| store.lock().unwrap().save_sound(&song.id, &song.key, &s).map_err(|e| e.to_string())) {
                eprintln!("sound {}: {e}", song.id);
                let mut p = self.progress.lock().unwrap();
                p.sound_failed += 1;
                p.last_error = Some(format!("{} (ses): {e}", song.title));
            }
        }
        let mut lost = None; // the loudness save's error
        let made = match fetched {
            Ok(()) if !need_wave && !need_loud => {
                let _ = std::fs::remove_file(&file);
                self.progress.lock().unwrap().done += 1;
                return Ok(());
            }
            Ok(()) => {
                self.step(&song.id, if need_wave { "waveform" } else { "loudness" });
                let made = match decode::native(ffmpeg, &file, need_wave, need_loud, DECODE_LIMIT).await {
                    Ok((levels, loud)) => {
                        // its own result, as the sound's: a loudness that can't be saved still lets the waveform be
                        lost = match loud.map(|l| store.lock().unwrap().save_loud(&song.id, &song.key, &l)) {
                            Some(Err(e)) => {
                                eprintln!("loudness {}: {e}", song.id);
                                Some(format!("{} (loudness): {e}", song.title))
                            }
                            _ => None,
                        };
                        if !need_wave {
                            let _ = std::fs::remove_file(&file);
                            match lost.take() {
                                Some(e) => self.failed(e),
                                None => self.progress.lock().unwrap().done += 1,
                            }
                            return Ok(());
                        }
                        levels.ok_or_else(|| Fault::File("no audio".into()))
                    }
                    Err(e) => Err(e),
                };
                // a download that came short says nothing about the file
                if let Err(Fault::File(why)) = &made
                    && tokio::fs::metadata(&file).await.is_ok_and(|m| m.len() == song.key.size)
                {
                    self.broken.lock().unwrap().insert(song.id.clone(), (song.row, tokio::time::Instant::now(), why.clone()));
                }
                made.map_err(|e| e.to_string())
            }
            Err(Fetch::Unreachable(e)) => {
                let _ = std::fs::remove_file(&file);
                return Err(Stop::Unreachable(e));
            }
            Err(Fetch::Disabled) => {
                let _ = std::fs::remove_file(&file);
                return Err(Stop::Disabled);
            }
            Err(e) => Err(e.to_string()),
        };
        let _ = std::fs::remove_file(&file);
        let saved = made.and_then(|l| store.lock().unwrap().save(&song.id, &song.key, &l).map_err(|e| e.to_string()));
        match saved {
            // a loudness that could not be saved fails the song too, counted once
            Ok(()) => match lost {
                Some(e) => self.failed(e),
                None => self.progress.lock().unwrap().done += 1,
            },
            Err(e) => {
                eprintln!("waveform {}: {e}", song.id);
                self.failed(format!("{}: {e}", song.title));
            }
        }
        Ok(())
    }
}
