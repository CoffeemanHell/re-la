//! A song's levels from ffmpeg: its own process (a broken file can't take re-with down), lowest priority, at the
//! file's own sample rate and channels (no `-ac`: ffmpeg's mono-to-stereo mix is 3 dB down; the accumulator takes
//! any number of channels, a peak is the loudest of them). Its sound (tempo, key, energy) from a second decode, as
//! stereo at `sound::RATE`.
use super::sound::{self, Analyzer, Sound};
use super::{Accumulator, Levels};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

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
            .args(["-f", "f32le", "pipe:1"])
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

/// Streams the decoded samples to `take`; Err: ffmpeg's first error line.
async fn run(ffmpeg: &str, file: &Path, format: &[&str], mut take: impl FnMut(&[f32])) -> Result<(), String> {
    let mut child = spawn(ffmpeg, file, format).map_err(|e| format!("ffmpeg: {e}"))?;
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
    loop {
        let n = out.read(&mut buf[have..]).await.map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            break;
        }
        have += n;
        let whole = have / 4 * 4;
        samples.clear();
        samples.extend(buf[..whole].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
        take(&samples);
        buf.copy_within(whole..have, 0); // a sample split across reads waits for its other bytes
        have -= whole;
    }
    let status = child.wait().await.map_err(|e| format!("ffmpeg: {e}"))?;
    let errors = errors.await.unwrap_or_default();
    if !status.success() {
        let line = String::from_utf8_lossy(&errors).lines().next().unwrap_or_default().trim().to_string();
        return Err(if line.is_empty() { format!("ffmpeg {status}") } else { line });
    }
    Ok(())
}

/// Err: a short reason for the log ("timeout", "no audio" or ffmpeg's first error line). Past `limit` the
/// ffmpeg process is killed.
pub async fn levels(ffmpeg: &str, file: &Path, limit: Duration) -> Result<Levels, String> {
    let mut acc = Accumulator::new();
    let done = tokio::time::timeout(limit, run(ffmpeg, file, &[], |s| acc.push(s))).await;
    done.unwrap_or_else(|_| Err("timeout".into()))?;
    acc.finish().ok_or_else(|| "no audio".to_string())
}

/// The song's sound; Err as for `levels`. The analysis itself runs off the async threads.
pub async fn sound(ffmpeg: &str, file: &Path, limit: Duration) -> Result<Sound, String> {
    let rate = sound::RATE.to_string();
    let mut a = Analyzer::new();
    let done = tokio::time::timeout(limit, run(ffmpeg, file, &["-ac", "2", "-ar", &rate], |s| a.push(s))).await;
    done.unwrap_or_else(|_| Err("timeout".into()))?;
    tokio::task::spawn_blocking(move || a.finish()).await.map_err(|e| e.to_string())?.ok_or_else(|| "no audio".to_string())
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
        assert_eq!(levels("ffmpeg", &f, Duration::from_nanos(1)).await, Err("timeout".to_string()));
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

    fn camelot_name(k: u8) -> String {
        match k {
            0 => "?".into(),
            1..=12 => format!("{k}A"),
            _ => format!("{}B", k - 12),
        }
    }
}
