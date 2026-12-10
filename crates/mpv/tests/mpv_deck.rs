//! The mpv deck on real libmpv, audio to the null output: a generated WAV plays to the end, gapless append moves on.
use rela_core::player::{DeckEvent, DeckSink, EndReason};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A mono 16-bit 44.1 kHz sine WAV of the given length.
fn wav(name: &str, seconds: f64) -> PathBuf {
    let rate = 44_100u32;
    let n = (seconds * rate as f64) as u32;
    let mut b = Vec::with_capacity(44 + n as usize * 2);
    b.extend(b"RIFF");
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let v = ((i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 8000.0) as i16;
        b.extend(v.to_le_bytes());
    }
    let p = std::env::temp_dir().join(format!("rela-mpv-{}-{name}.wav", std::process::id()));
    std::fs::write(&p, b).unwrap();
    p
}

fn deck() -> (Box<dyn rela_core::player::Deck>, mpsc::Receiver<DeckEvent>) {
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let sink: DeckSink = std::sync::Arc::new(move |k, e| {
        assert_eq!(k, 3);
        let _ = tx.lock().unwrap().send(e);
    });
    (rela_mpv::mpv_deck(3, sink, "null"), rx)
}

/// Events until pred matches one (that one included), or panics after 10 s.
fn until(rx: &mpsc::Receiver<DeckEvent>, pred: impl Fn(&DeckEvent) -> bool) -> Vec<DeckEvent> {
    let end = Instant::now() + Duration::from_secs(10);
    let mut seen = vec![];
    while let Ok(e) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        let hit = pred(&e);
        seen.push(e);
        if hit {
            return seen;
        }
    }
    panic!("timed out; saw {seen:?}");
}

#[test]
fn plays_a_wav_to_the_end() {
    let f = wav("one", 1.5);
    let (mut d, rx) = deck();
    d.load(f.to_str().unwrap(), false, 0.0);
    let seen = until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    assert!(seen.contains(&DeckEvent::StartFile), "{seen:?}");
    let seen = until(&rx, |e| matches!(e, DeckEvent::EndFile { .. }));
    assert!(seen.iter().any(|e| matches!(e, DeckEvent::Duration(d) if (d - 1.5).abs() < 0.01)), "{seen:?}");
    assert!(seen.iter().any(|e| matches!(e, DeckEvent::Position(Some(p)) if *p > 0.5)), "{seen:?}");
    assert!(seen.iter().any(|e| matches!(e, DeckEvent::Prop(k, Some(v)) if k == "audio-params/samplerate" && v == "44100")), "{seen:?}");
    assert_eq!(seen.last().unwrap(), &DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
}

#[test]
fn append_starts_next_without_end_file() {
    let (a, b) = (wav("a", 1.0), wav("b", 1.0));
    let (mut d, rx) = deck();
    d.load(a.to_str().unwrap(), false, 0.0);
    until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    d.append(b.to_str().unwrap(), 0.0);
    // mpv ends the first file (eof) and starts the appended one in the same deck: the core ignores that end while it
    // has appended
    let seen = until(&rx, |e| matches!(e, DeckEvent::StartFile));
    assert!(!seen.iter().any(|e| matches!(e, DeckEvent::EndFile { reason: EndReason::Error, .. })), "{seen:?}");
    // an idle gap is mpv with nothing loaded between the end and the next start; newer mpv (the Windows build) does
    // clear the first file's properties before its end-file, which is no gap
    let mut after_end = seen.iter().skip_while(|e| !matches!(e, DeckEvent::EndFile { .. }));
    assert!(!after_end.any(|e| matches!(e, DeckEvent::Position(None))), "no idle gap: {seen:?}");
    d.drop_first();
    let seen = until(&rx, |e| matches!(e, DeckEvent::EndFile { .. }));
    assert_eq!(seen.last().unwrap(), &DeckEvent::EndFile { reason: EndReason::Eof, error: String::new() });
}

#[test]
fn a_missing_file_is_an_error_with_mpv_text() {
    let (mut d, rx) = deck();
    d.load("/nonexistent/re-la.flac", false, 0.0);
    let seen = until(&rx, |e| matches!(e, DeckEvent::EndFile { .. }));
    match seen.last().unwrap() {
        DeckEvent::EndFile { reason: EndReason::Error, error } => assert!(!error.is_empty()),
        e => panic!("{e:?}"),
    }
}

#[test]
fn dropping_a_deck_ends_its_threads() {
    let a = wav("drop", 5.0);
    let (mut d, rx) = deck();
    d.load(a.to_str().unwrap(), false, 0.0);
    until(&rx, |e| matches!(e, DeckEvent::Position(Some(_))));
    let (done, gone) = mpsc::channel();
    std::thread::spawn(move || {
        drop(d);
        let _ = done.send(());
    });
    gone.recv_timeout(Duration::from_secs(2)).expect("the deck went away within 2 s");
}

/// The file over HTTP with ranges, as the server streams a song; its URL.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn serve(file: &std::path::Path) -> String {
    use std::io::{BufRead, BufReader, Write};
    let body = std::sync::Arc::new(std::fs::read(file).unwrap());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/song.wav", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let body = body.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut s = s;
                loop {
                    let (mut from, mut to, mut line) = (0, body.len() - 1, String::new());
                    while line != "\r\n" {
                        line.clear();
                        if r.read_line(&mut line).unwrap_or(0) == 0 {
                            return;
                        }
                        if let Some((a, b)) = line.to_lowercase().strip_prefix("range: bytes=").and_then(|v| v.trim().split_once('-')) {
                            from = a.parse().unwrap();
                            to = b.parse().unwrap_or(to).min(to);
                        }
                    }
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {from}-{to}/{}\r\nContent-Length: {}\r\n\r\n",
                        body.len(),
                        to + 1 - from
                    );
                    if s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body[from..=to])).is_err() {
                        return;
                    }
                }
            });
        }
    });
    url
}

/// MB this process holds through malloc.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn held() -> i64 {
    #[repr(C)]
    struct Mallinfo2([usize; 10]); // [4] hblkhd: mmapped, [7] uordblks: in use
    unsafe extern "C" {
        fn mallinfo2() -> Mallinfo2;
    }
    // SAFETY: glibc's (2.33 or newer) own; a struct of ten size_t by value
    let m = unsafe { mallinfo2() }.0;
    ((m[4] + m[7]) >> 20) as i64
}

#[test]
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn a_streamed_song_is_let_go_and_one_on_disk_is_not_copied() {
    let f = wav("big", 900.0); // 76 MB
    let url = serve(&f);
    let (mut d, rx) = deck();
    let start = held();
    let wait = |ok: &dyn Fn(i64) -> bool, what: &str| {
        let end = Instant::now() + Duration::from_secs(10);
        while !ok(held() - start) {
            assert!(Instant::now() < end, "{what}: {} MB", held() - start);
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    d.load(&url, false, 0.0);
    until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    wait(&|mb| mb > 60, "the stream is read ahead whole");
    d.load(f.to_str().unwrap(), false, 0.0);
    until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    wait(&|mb| mb < 25, "the stream is gone, the file is not in memory");
    std::thread::sleep(Duration::from_secs(1));
    wait(&|mb| mb < 25, "and stays out");
}

/// Not a check: a load for heaptrack (crates/rela_desktop/extras/leak-check.sh). Decks come and go, each gets 50 volume
/// changes and plays a short file twice, gapless, to the end, for RELA_SOAK_SECS seconds.
#[test]
#[ignore]
fn soak() {
    let secs = std::env::var("RELA_SOAK_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    let a = wav("soak", 0.3);
    let url = a.to_str().unwrap();
    let end = Instant::now() + Duration::from_secs(secs);
    let mut rounds = 0;
    while Instant::now() < end {
        let (mut d, rx) = deck();
        for v in 0..50 {
            d.set_volume(f64::from(v));
        }
        d.load(url, false, 0.0);
        d.append(url, 0.0); // the gapless path: the second plays on without an EndFile for the first
        until(&rx, |e| matches!(e, DeckEvent::EndFile { .. }));
        let _ = d.audio_log();
        rounds += 1;
    }
    eprintln!("soak: {rounds} decks");
}

/// The loudness gain rides on each file: mpv puts it on when that file starts, the appended one's too.
#[test]
fn gain_follows_the_file() {
    let (a, b) = (wav("ga", 1.0), wav("gb", 1.0));
    let (mut d, rx) = deck();
    let gain = |d: &dyn rela_core::player::Deck| {
        let log = d.audio_log();
        log.split_whitespace().find_map(|w| w.strip_prefix("volume-gain=")).unwrap_or_default().parse::<f64>().unwrap_or(f64::NAN)
    };
    d.load(a.to_str().unwrap(), false, -6.5);
    until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    assert!((gain(&*d) + 6.5).abs() < 1e-6, "{}", d.audio_log());
    d.append(b.to_str().unwrap(), 2.25);
    until(&rx, |e| matches!(e, DeckEvent::StartFile));
    until(&rx, |e| matches!(e, DeckEvent::FileLoaded));
    assert!((gain(&*d) - 2.25).abs() < 1e-6, "{}", d.audio_log());
    d.set_gain(-1.0);
    let end = Instant::now() + Duration::from_secs(2);
    while (gain(&*d) + 1.0).abs() > 1e-6 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10)); // set on the command thread
    }
    assert!((gain(&*d) + 1.0).abs() < 1e-6, "{}", d.audio_log());
}
