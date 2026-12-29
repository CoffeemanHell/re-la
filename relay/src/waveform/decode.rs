//! A song's levels from ffmpeg: its own process (a broken file can't take re-with down), lowest priority, at the
//! file's own sample rate and channels (no `-ac`: ffmpeg's mono-to-stereo mix is 3 dB down; the accumulator takes
//! any number of channels, a peak is the loudest of them). Its loudness from the same decode (the WAV header says
//! the rate and the speakers). Its sound (tempo, key, energy) from a second decode, as stereo at `sound::RATE`.
use super::loudness::{Format, Loudness, Meter};
use super::mood::Spectrum;
use super::sound::{self, Analyzer, Sound};
use super::{Accumulator, Levels};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

/// Why a song could not be worked out.
#[derive(Debug, PartialEq)]
pub enum Fault {
    /// its file: the same one fails again
    File(String),
    /// this run (a timeout, no ffmpeg): worth another try
    Run(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Fault::File(why) | Fault::Run(why)) = self;
        f.write_str(why)
    }
}

fn spawn(ffmpeg: &str, file: &Path, format: &[&str]) -> std::io::Result<Child> {
    let run = |nice: bool| {
        let mut c = if nice {
            let mut c = Command::new("nice");
            c.args(["-n", "19", ffmpeg]);
            c
        } else {
            Command::new(ffmpeg)
        };
        c.args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args(["-map", "0:a:0"])
            .args(format)
            .args(["-c:a", "pcm_f32le", "-map_metadata", "-1", "-bitexact", "-f", "wav", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    };
    match run(true) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => run(false), // no `nice` here
        r => r,
    }
}

/// The format in ffmpeg's WAV header and where the samples start; None while the header is not whole yet.
fn wav_header(b: &[u8]) -> Option<(Format, usize)> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?));
    let u32_at = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut f) = (12, Format::default());
    loop {
        let (id, size) = (b.get(at..at + 4)?, u32_at(at + 4)? as usize);
        match id {
            b"fmt " => {
                f.channels = u16_at(at + 10)?;
                f.rate = u32_at(at + 12)?;
                f.mask = if size >= 40 { u32_at(at + 28)? } else if f.channels == 2 { 0b11 } else { 0 };
            }
            b"data" => return (f.channels > 0 && f.rate > 0).then_some((f, at + 8)),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
}

/// Streams the decoded samples to `take` with their format; Err: ffmpeg's first error line.
async fn run(ffmpeg: &str, file: &Path, format: &[&str], mut take: impl FnMut(Format, &[f32])) -> Result<(), Fault> {
    let mut child = spawn(ffmpeg, file, format).map_err(|e| Fault::Run(format!("ffmpeg: {e}")))?;
    let mut err = child.stderr.take().expect("piped");
    // read alongside stdout: a chatty ffmpeg must not block on a full stderr pipe
    let errors = tokio::spawn(async move {
        let mut b = Vec::new();
        let mut chunk = [0u8; 4096];
        while let Ok(n) = err.read(&mut chunk).await {
            if n == 0 {
                break;
            }
            if b.len() < 4096 {
                b.extend_from_slice(&chunk[..n]);
            }
        }
        b
    });
    let mut out = child.stdout.take().expect("piped");
    let (mut buf, mut have) = (vec![0u8; 1 << 16], 0usize);
    let mut samples = Vec::with_capacity(buf.len() / 4);
    let mut fmt = None;
    loop {
        let n = out.read(&mut buf[have..]).await.map_err(|e| Fault::Run(format!("read: {e}")))?;
        if n == 0 {
            break;
        }
        have += n;
        let f = match fmt {
            Some(f) => f,
            None => match wav_header(&buf[..have]) {
                Some((f, at)) => {
                    buf.copy_within(at..have, 0);
                    have -= at;
                    *fmt.insert(f)
                }
                None if have == buf.len() => return Err(Fault::Run("ffmpeg: no WAV header".into())),
                None => continue,
            },
        };
        let whole = have / 4 * 4;
        samples.clear();
        samples.extend(buf[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
        take(f, &samples);
        buf.copy_within(whole..have, 0); // a sample split across reads waits for its other bytes
        have -= whole;
    }
    let status = child.wait().await.map_err(|e| Fault::Run(format!("ffmpeg: {e}")))?;
    let errors = errors.await.unwrap_or_default();
    if !status.success() {
        let line = String::from_utf8_lossy(&errors).lines().next().unwrap_or_default().trim().to_string();
        let why = if line.is_empty() { format!("ffmpeg {status}") } else { line };
        // killed, or `nice` found no ffmpeg to run (125 to 127): not the file's fault
        let ran = status.code().is_some_and(|c| !(125..=127).contains(&c));
        return Err(if ran { Fault::File(why) } else { Fault::Run(why) });
    }
    Ok(())
}

/// Err: a short reason for the log ("timeout", "no audio" or ffmpeg's first error line). Past `limit` the
/// ffmpeg process is killed.
pub async fn levels(ffmpeg: &str, file: &Path, limit: Duration) -> Result<Levels, Fault> {
    native(ffmpeg, file, true, false, limit).await?.0.ok_or_else(|| Fault::File("no audio".into()))
}

/// One decode at the file's own rate and channels for its levels with their colours and cutoff (`wave`) and its
/// loudness (`loud`), each only if asked. Levels None: no audio; loudness None only if not asked (silence still has a peak, and no gain).
pub async fn native(ffmpeg: &str, file: &Path, wave: bool, loud: bool, limit: Duration) -> Result<(Option<Levels>, Option<Loudness>), Fault> {
    let mut acc = wave.then(Accumulator::new);
    let (mut meter, mut spectrum): (Option<Meter>, Option<Spectrum>) = (None, None);
    let take = |f: Format, s: &[f32]| {
        if let Some(a) = acc.as_mut() {
            a.push(s);
            spectrum.get_or_insert_with(|| Spectrum::new(f)).push(s);
        }
        if loud {
            meter.get_or_insert_with(|| Meter::new(f)).push(s);
        }
    };
    let done = tokio::time::timeout(limit, run(ffmpeg, file, &[], take)).await;
    done.unwrap_or_else(|_| Err(Fault::Run("timeout".into())))?;
    let loudness = loud.then(|| meter.map(Meter::finish).unwrap_or_default());
    let mut levels = acc.and_then(Accumulator::finish);
    if let (Some(l), Some(s)) = (levels.as_mut(), spectrum) {
        l.mood = s.finish();
    }
    Ok((levels, loudness))
}

/// The song's sound; Err as for `levels`. The analysis itself runs off the async threads.
pub async fn sound(ffmpeg: &str, file: &Path, limit: Duration) -> Result<Sound, Fault> {
    let rate = sound::RATE.to_string();
    let mut a = Analyzer::new();
    let done = tokio::time::timeout(limit, run(ffmpeg, file, &["-ac", "2", "-ar", &rate], |_, s| a.push(s))).await;
    done.unwrap_or_else(|_| Err(Fault::Run("timeout".into())))?;
    tokio::task::spawn_blocking(move || a.finish()).await.map_err(|e| Fault::Run(e.to_string()))?.ok_or_else(|| Fault::File("no audio".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rwf-decode-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A 3 s 440 Hz mono sine at half scale, 96 kHz, in the format the name's extension says.
    fn sine(d: &Path, name: &str) -> PathBuf {
        let out = d.join(name);
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(440*2*PI*t):s=96000:d=3"])
            .arg(&out)
            .status()
            .expect("ffmpeg needed for these tests")
            .success();
        assert!(ok);
        out
    }

    const LIMIT: Duration = Duration::from_secs(60);

    #[tokio::test]
    async fn decodes_flac() {
        let d = dir("flac");
        let l = levels("ffmpeg", &sine(&d, "x.flac"), LIMIT).await.unwrap();
        assert!(l.peaks[100..4000].iter().all(|&p| (125..=131).contains(&p)), "{:?}", &l.peaks[100..108]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[tokio::test]
    async fn decodes_m4a_with_index_at_end() {
        let d = dir("m4a");
        let l = levels("ffmpeg", &sine(&d, "x.m4a"), LIMIT).await.unwrap();
        assert!(l.peaks[2000] > 100, "{}", l.peaks[2000]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[tokio::test]
    async fn garbage_is_an_error() {
        let d = dir("garbage");
        let f = d.join("x.mp3");
        std::fs::write(&f, (0..1024u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect::<Vec<_>>()).unwrap();
        assert!(levels("ffmpeg", &f, LIMIT).await.is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[tokio::test]
    async fn timeout_kills() {
        let d = dir("timeout");
        let f = sine(&d, "x.flac");
        assert_eq!(levels("ffmpeg", &f, Duration::from_nanos(1)).await, Err(Fault::Run("timeout".into())));
        let _ = std::fs::remove_dir_all(d);
    }

    /// The analysis against the BPM (and key) tags of real files: SOUND_EVAL=<file with one path per line>
    /// cargo test --offline -p re-with --release sound_eval -- --ignored --nocapture
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn sound_eval() {
        let list = std::fs::read_to_string(std::env::var("SOUND_EVAL").expect("SOUND_EVAL")).unwrap();
        let files: Vec<PathBuf> = list.lines().filter(|l| !l.trim().is_empty()).map(PathBuf::from).collect();
        let tag = |f: &Path, k: &str| -> String {
            let o = Command::new("ffprobe").args(["-v", "quiet", "-show_entries", &format!("format_tags={k}"), "-of", "default=nw=1:nk=1"]).arg(f).output().unwrap();
            String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or_default().trim().to_string()
        };
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
        let mut tasks = vec![];
        for f in files {
            let sem = sem.clone();
            tasks.push(tokio::spawn(async move {
                let _p = sem.acquire().await.unwrap();
                let t = std::time::Instant::now();
                let s = sound("ffmpeg", &f, LIMIT).await;
                (f, s, t.elapsed())
            }));
        }
        let (mut n, mut exact, mut octave, mut third, mut keys, mut key_n, mut secs) = (0, 0, 0, 0, 0, 0, 0.0);
        // SOUND_TSV=<file>: every result with its tags, for the DJ's real-library test (rela-core dj::scenarios)
        let mut tsv = std::env::var("SOUND_TSV").ok().map(|p| std::fs::File::create(p).unwrap());
        for t in tasks {
            let (f, s, took) = t.await.unwrap();
            let Ok(s) = s else { continue };
            secs += took.as_secs_f64();
            let want: f64 = tag(&f, "BPM").parse().unwrap_or(0.0);
            let key = tag(&f, "initialkey");
            let r = f64::from(s.bpm) / want;
            let close = |m: f64| (r / m - 1.0).abs() < 0.04;
            let verdict = if want <= 0.0 {
                "-"
            } else if close(1.0) {
                exact += 1;
                "ok"
            } else if close(2.0) || close(0.5) {
                octave += 1;
                "x2"
            } else if close(1.5) || close(2.0 / 3.0) || close(4.0 / 3.0) || close(0.75) {
                third += 1;
                "3:2"
            } else {
                "WRONG"
            };
            if want > 0.0 {
                n += 1;
            }
            if let Some(out) = tsv.as_mut() {
                use std::io::Write;
                let clean = |s: String| s.replace(['\t', '\n'], " ");
                let (artist, title, album, genre) = (clean(tag(&f, "ARTIST")), clean(tag(&f, "TITLE")), clean(tag(&f, "ALBUM")), clean(tag(&f, "GENRE")));
                let mood = [tag(&f, "MOOD"), tag(&f, "mood")].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
                let print: Vec<String> = s.print.iter().map(f32::to_string).collect();
                writeln!(out, "{}\t{artist}\t{title}\t{album}\t{genre}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", f.display(), s.bpm, s.key, s.energy, s.intro, s.outro, s.steady, print.join(","), clean(mood), s.lufs).unwrap();
            }
            if !key.is_empty() {
                key_n += 1;
                keys += usize::from(key.eq_ignore_ascii_case(&camelot_name(s.key)));
            }
            println!("{verdict:5} tag {want:>5.0} got {:>6.1} steady {:.2}  key {:>3} (tag {key:>3})  energy {:.2} ({:.2}->{:.2})  {:>5.1} LUFS  {}", s.bpm, s.steady, camelot_name(s.key), s.energy, s.intro, s.outro, s.lufs, f.display());
        }
        println!("\n{n} with a BPM tag: {exact} within 4 %, {octave} half/double, {third} 3:2 or 4:3, {} other", n - exact - octave - third);
        println!("key tags: {keys}/{key_n} the same; {secs:.0} s of analysis in all");
    }

    /// Our loudness against ffmpeg's ebur128 filter on real files: LOUD_EVAL=<file with one path per line>
    /// cargo test --offline -p re-with --release loudness_eval -- --ignored --nocapture
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn loudness_eval() {
        let list = std::fs::read_to_string(std::env::var("LOUD_EVAL").expect("LOUD_EVAL")).unwrap();
        let (mut n, mut worst_i, mut worst_tp) = (0, 0f64, 0f64);
        for f in list.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from) {
            let Ok((_, Some(l))) = native("ffmpeg", &f, false, true, LIMIT).await else { continue };
            let Some(i) = super::Loudness::integrated([&l]) else { continue };
            let tp = 20.0 * f64::from(l.peak).log10();
            let o = Command::new("ffmpeg").args(["-nostats", "-i"]).arg(&f).args(["-map", "0:a:0", "-af", "ebur128=peak=true", "-f", "null", "-"]).output().unwrap();
            let err = String::from_utf8_lossy(&o.stderr);
            let last = |key: &str| err.lines().rev().find_map(|l| l.trim().strip_prefix(key)?.split_whitespace().next()?.parse::<f64>().ok());
            let (Some(fi), Some(ftp)) = (last("I:"), last("Peak:")) else { continue };
            n += 1;
            worst_i = worst_i.max((i - fi).abs());
            worst_tp = worst_tp.max((tp - ftp).abs());
            println!("I {i:>6.2} ffmpeg {fi:>6.2}   TP {tp:>6.2} ffmpeg {ftp:>6.2}   {}", f.display());
        }
        println!("\n{n} files: integrated within {worst_i:.2} LU, true peak within {worst_tp:.2} dB of ffmpeg");
    }

    /// The cutoff of real files: MOOD_EVAL=<file with one path per line>
    /// cargo test --offline -p re-with --release mood_eval -- --ignored --nocapture
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn mood_eval() {
        let list = std::fs::read_to_string(std::env::var("MOOD_EVAL").expect("MOOD_EVAL")).unwrap();
        for f in list.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from) {
            let t = std::time::Instant::now();
            match native("ffmpeg", &f, true, false, LIMIT).await {
                Ok((Some(l), _)) => {
                    println!("cutoff {:>5}  {:>5.1} s  {}", l.mood.cutoff, t.elapsed().as_secs_f64(), f.display());
                    // MOOD_DUMP=<dir>: each song's levels and colours as JSON, to draw them
                    if let Ok(d) = std::env::var("MOOD_DUMP") {
                        let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        let j = serde_json::json!({"peaks": l.peaks, "rms": l.rms, "mood": l.mood.rgb, "cutoff": l.mood.cutoff});
                        std::fs::write(Path::new(&d).join(format!("{name}.json")), j.to_string()).unwrap();
                    }
                }
                r => println!("{r:?}  {}", f.display()),
            }
        }
    }

    fn camelot_name(k: u8) -> String {
        match k {
            0 => "?".into(),
            1..=12 => format!("{k}A"),
            _ => format!("{}B", k - 12),
        }
    }
}
