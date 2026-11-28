//! What re-with is doing, for `re-with status` on the server: a unix socket (never TCP, so Caddy cannot reach it)
//! that answers every connection with one JSON snapshot.
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Off,
    Waiting,
    Listing,
    Working,
    Unreachable,
    DownloadsOff,
    Current,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Off => "off",
            Phase::Waiting => "waiting",
            Phase::Listing => "listing",
            Phase::Working => "working",
            Phase::Unreachable => "unreachable",
            Phase::DownloadsOff => "downloads-off",
            Phase::Current => "current",
        }
    }
}

/// The waveform scanner's state, in memory only.
#[derive(Debug, Default)]
pub struct Progress {
    pub phase: Phase,
    pub scanning: Option<bool>,
    pub last_scan: Option<String>,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    /// the songs being worked on now, oldest first
    pub working: Vec<Working>,
    /// of `total`, how many need a waveform and how many a sound
    pub need_wave: usize,
    pub need_sound: usize,
    /// sounds that could not be worked out this pass (the waveform may still have been made)
    pub sound_failed: usize,
    pub pass_start: Option<Instant>,
    pub last_error: Option<String>,
}

impl Progress {
    /// `stored`: songs with a waveform or a sound; `counts`: (waveforms, sounds, silent ones among the sounds).
    pub fn json(&self, stored: Option<usize>, counts: Option<(usize, usize, usize)>) -> Value {
        let secs = |i: &Instant| i.elapsed().as_secs();
        json!({
            "phase": self.phase.as_str(),
            "scanning": self.scanning,
            "last_scan": self.last_scan,
            "total": self.total,
            "done": self.done,
            "failed": self.failed,
            "working": self.working.iter().map(|w| json!([w.title, w.step, secs(&w.started)])).collect::<Vec<_>>(),
            "pass_s": self.pass_start.as_ref().map(secs),
            "last_error": self.last_error,
            "stored": stored,
            "need_wave": self.need_wave,
            "need_sound": self.need_sound,
            "sound_failed": self.sound_failed,
            "waves": counts.map(|c| c.0),
            "sounds": counts.map(|c| c.1),
            "silent": counts.map(|c| c.2),
        })
    }
}

/// One song being worked on.
#[derive(Debug)]
pub struct Working {
    pub id: String,
    /// "artist – title"
    pub title: String,
    /// "download", "sound" or "waveform"
    pub step: &'static str,
    pub started: Instant,
}

/// This process's resident memory in kB (Linux), None elsewhere.
pub fn rss_kb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse().ok()
}

/// Listens at `path` (a stale file there is removed first). Must run inside tokio.
#[cfg(unix)]
pub fn serve(path: &Path, snapshot: impl Fn() -> Value + Send + Sync + 'static) -> std::io::Result<()> {
    let _ = std::fs::remove_file(path);
    let listener = tokio::net::UnixListener::bind(path)?;
    let snapshot = Arc::new(snapshot);
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await; // e.g. out of file descriptors
                continue;
            };
            let body = snapshot().to_string();
            // a reader that never reads costs one task for 2 s, never the relay
            tokio::spawn(async move {
                use tokio::io::AsyncWriteExt;
                let _ = tokio::time::timeout(Duration::from_secs(2), s.write_all(body.as_bytes())).await;
            });
        }
    });
    Ok(())
}

/// No unix sockets: no status (re-with runs on Linux; Windows only builds it for re-la's tests).
#[cfg(not(unix))]
pub fn serve(_: &Path, _: impl Fn() -> Value + Send + Sync + 'static) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// "3 sa 12 dk", "4 dk 5 sn", "12 sn".
fn span(s: u64) -> String {
    match s {
        0..60 => format!("{s} sn"),
        60..3600 => format!("{} dk {} sn", s / 60, s % 60),
        _ => format!("{} sa {} dk", s / 3600, s % 3600 / 60),
    }
}

/// "22.11 14:02" from an RFC 3339 time (as Navidrome gives it, UTC or with its offset).
fn day_time(t: &str) -> Option<String> {
    Some(format!("{}.{} {}", t.get(8..10)?, t.get(5..7)?, t.get(11..16)?))
}

/// The screen for one snapshot; any field may be missing.
pub fn render(v: &Value) -> String {
    let n = |x: &Value| x.as_u64();
    let w = &v["waveforms"];
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    let mut head = format!("re-with {}", v["version"].as_str().unwrap_or("?"));
    if let Some(u) = n(&v["uptime_s"]) {
        head += &format!(" · {} açık", span(u));
    }
    if let Some(kb) = n(&v["rss_kb"]) {
        head += &format!(" · {} MB", kb / 1024);
    }
    line(head);
    let scan = match w["scanning"].as_bool() {
        Some(true) => "taranıyor",
        Some(false) => "tarama yok",
        None => "bilinmiyor",
    };
    let last = w["last_scan"].as_str().and_then(day_time).map(|t| format!(" · son tarama {t}")).unwrap_or_default();
    line(format!("Navidrome    {scan}{last}"));
    line(String::new());

    let phase = match w["phase"].as_str().unwrap_or("off") {
        "waiting" => "bekliyor: Navidrome'un taraması bitince başlar",
        "listing" => "Navidrome'dan şarkı listesi alınıyor",
        "working" => "çalışıyor: şarkılar indirilip işleniyor",
        "unreachable" => "Navidrome'a ulaşılamıyor; kalan şarkılar bir sonraki denemede",
        "downloads-off" => "duruyor: Navidrome'da indirme kapalı (EnableDownloads)",
        "current" if n(&w["failed"]).unwrap_or(0) + n(&w["sound_failed"]).unwrap_or(0) > 0 => {
            "tur bitti, bazı şarkılar yapılamadı (aşağıda); Navidrome yeniden tarayınca yeniden denenir"
        }
        "current" => "güncel: her şarkı hazır; Navidrome yeniden tarayınca değişenler işlenir",
        _ => "kapalı (dalga formu ayarı yok)",
    };
    line(format!("Analiz       {phase}"));
    line("  (her şarkı için dalga formu ve ses: tempo, ton, ses yüksekliği, enerji)".into());
    let (total, done, failed) = (n(&w["total"]).unwrap_or(0), n(&w["done"]).unwrap_or(0), n(&w["failed"]).unwrap_or(0));
    let seen = done + failed;
    if let Some(fill) = (seen * 20).checked_div(total) {
        let fill = fill.min(20) as usize;
        let bar = "█".repeat(fill) + &"░".repeat(20 - fill);
        line(format!("  {bar}  {seen} / {total}  %{}", (seen * 100 + total / 2) / total));
    }
    let (nw, ns) = (n(&w["need_wave"]).unwrap_or(0), n(&w["need_sound"]).unwrap_or(0));
    if total > 0 && nw + ns > 0 {
        line(format!("  bu tur     {total} şarkı · {nw} dalga formu · {ns} ses analizi"));
    }
    let working = w["working"].as_array().cloned().unwrap_or_default();
    for (i, x) in working.iter().enumerate() {
        let step = match x[1].as_str() {
            Some("download") => " · indiriliyor",
            Some("sound") => " · ses analizi",
            Some("waveform") => " · dalga formu",
            _ => "",
        };
        let label = if i == 0 { "  şimdi      " } else { "             " };
        line(format!("{label}{}{step} ({})", x[0].as_str().unwrap_or("?"), span(n(&x[2]).unwrap_or(0))));
    }
    if w["phase"] == "working"
        && let Some(p) = n(&w["pass_s"]).filter(|p| *p > 0 && seen > 0)
    {
        let left = total.saturating_sub(seen) * p / seen;
        let at_once = if working.len() > 1 { format!(" · {} şarkı aynı anda", working.len()) } else { String::new() };
        line(format!("  hız        ~{}/dk · kalan ~{}{at_once}", seen * 60 / p, span(left)));
    }
    if failed > 0 {
        let last = w["last_error"].as_str().map(|e| format!(" · son: {e}")).unwrap_or_default();
        line(format!("  hata       {failed}{last}"));
    }
    if let Some(f) = n(&w["sound_failed"]).filter(|f| *f > 0) {
        line(format!("  ses hatası {f} (dalga formu yine yapıldı; Navidrome'un sonraki taramasında yeniden denenir)"));
    }
    match (n(&w["waves"]), n(&w["sounds"])) {
        (Some(wv), Some(sn)) => {
            let silent = n(&w["silent"]).filter(|s| *s > 0).map(|s| format!(" ({s} sessiz)")).unwrap_or_default();
            line(format!("  diskte     {wv} dalga formu · {sn} ses{silent}"));
        }
        _ => {
            if let Some(s) = n(&w["stored"]) {
                line(format!("  diskte     {s} şarkı"));
            }
        }
    }
    line(String::new());
    let (on, groups) = (n(&v["sync"]["online"]).unwrap_or(0), n(&v["sync"]["groups"]).unwrap_or(0));
    line(format!("Senkron      {on} çevrimiçi · {groups} grup"));
    out
}

/// One snapshot from the running re-with's socket.
#[cfg(unix)]
pub fn read(path: &Path) -> std::io::Result<Value> {
    use std::io::Read;
    let mut s = std::os::unix::net::UnixStream::connect(path)?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut b = vec![];
    s.read_to_end(&mut b)?;
    serde_json::from_slice::<Value>(&b).map_err(std::io::Error::other)
}

#[cfg(not(unix))]
pub fn read(_: &Path) -> std::io::Result<Value> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// `re-with status`: redraws every second on a terminal, prints once otherwise.
#[cfg(unix)]
pub fn client(path: &Path) -> std::process::ExitCode {
    use std::io::{IsTerminal, Write};
    let live = std::io::stdout().is_terminal();
    loop {
        let got = read(path);
        let screen = match got {
            Ok(v) => render(&v),
            Err(e) if !live => {
                eprintln!("re-with çalışmıyor ({}: {e})", path.display());
                return std::process::ExitCode::FAILURE;
            }
            Err(e) => format!("re-with çalışmıyor ({}: {e})\n", path.display()), // e.g. restarting: keep trying
        };
        if !live {
            print!("{screen}");
            return std::process::ExitCode::SUCCESS;
        }
        print!("\x1b[H\x1b[2J{screen}\nÇıkmak için Ctrl-C");
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(not(unix))]
pub fn client(_: &Path) -> std::process::ExitCode {
    eprintln!("re-with status needs unix sockets");
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_working() {
        let v = json!({
            "version": "0.1.0", "uptime_s": 11520, "rss_kb": 60416,
            "sync": {"online": 3, "groups": 1},
            "waveforms": {"phase": "working", "scanning": false, "last_scan": "2026-11-22T14:02:00Z",
                "total": 7268, "done": 3118, "failed": 2, "working": [["Artist – Song", "sound", 12], ["Other – One", "download", 1]],
                "pass_s": 4920, "last_error": "Bad – One: ffmpeg: invalid data", "stored": 3120,
                "need_wave": 12, "need_sound": 7268, "sound_failed": 1, "waves": 7268, "sounds": 3100, "silent": 2}
        });
        let s = render(&v);
        for want in ["3120 / 7268", "%43", "Artist – Song · ses analizi (12 sn)", "Other – One · indiriliyor (1 sn)", "2 şarkı aynı anda", "Bad – One: ffmpeg", "3 çevrimiçi · 1 grup", "59 MB",
            "12 dalga formu · 7268 ses analizi", "7268 dalga formu · 3100 ses (2 sessiz)", "ses hatası 1"] {
            assert!(s.contains(want), "no {want:?} in:\n{s}");
        }
    }

    #[test]
    fn render_empty() {
        let s = render(&json!({}));
        assert!(s.contains("kapalı"), "{s}");
    }

    #[test]
    fn render_zero_total() {
        let v = json!({"waveforms": {"phase": "current", "total": 0, "done": 0, "failed": 0, "pass_s": 0}});
        assert!(render(&v).contains("güncel"));
        let v = json!({"waveforms": {"phase": "current", "total": 3, "done": 3, "failed": 0, "sound_failed": 1}});
        assert!(!render(&v).contains("her şarkı hazır"));
    }
}
