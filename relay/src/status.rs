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
    Empty,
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
            Phase::Empty => "empty",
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
    /// of `total`, how many need a waveform, a sound and a loudness measurement
    pub need_wave: usize,
    pub need_sound: usize,
    pub need_loud: usize,
    /// sounds that could not be worked out this pass (the waveform may still have been made)
    pub sound_failed: usize,
    pub pass_start: Option<Instant>,
    pub last_error: Option<String>,
}

impl Progress {
    /// `stored`: songs with a waveform, a sound or a loudness; `counts`: (waveforms, sounds, silent ones among the
    /// sounds, loudness measurements).
    pub fn json(&self, stored: Option<usize>, counts: Option<(usize, usize, usize, usize)>) -> Value {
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
            "need_loud": self.need_loud,
            "sound_failed": self.sound_failed,
            "waves": counts.map(|c| c.0),
            "sounds": counts.map(|c| c.1),
            "silent": counts.map(|c| c.2),
            "louds": counts.map(|c| c.3),
        })
    }
}

/// One song being worked on.
#[derive(Debug)]
pub struct Working {
    pub id: String,
    /// "artist – title"
    pub title: String,
    /// "download", "sound", "waveform" or "loudness"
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

/// How a line reads: as it is, all well, worth a look, wrong. The live screen colours it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Warn,
    Bad,
}

/// One snapshot in words: what the live screen and the printed text both show.
#[derive(Debug, Default)]
pub struct View {
    /// "re-with 0.2.0"
    pub title: String,
    /// "3 sa 12 dk açık · 59 MB"
    pub meta: String,
    pub navidrome: String,
    pub sync: String,
    pub phase: (String, Tone),
    /// (songs seen, songs in the pass)
    pub progress: Option<(u64, u64)>,
    /// (label, text, tone): this pass, rate, errors, on disk
    pub rows: Vec<(&'static str, String, Tone)>,
    /// (song, step, time on it)
    pub working: Vec<(String, &'static str, String)>,
}

/// The snapshot in words; any field may be missing.
pub fn view(v: &Value) -> View {
    let n = |x: &Value| x.as_u64();
    let w = &v["waveforms"];
    let mut meta = vec![];
    if let Some(u) = n(&v["uptime_s"]) {
        meta.push(format!("{} açık", span(u)));
    }
    if let Some(kb) = n(&v["rss_kb"]) {
        meta.push(format!("{} MB", kb / 1024));
    }
    let scan = match w["scanning"].as_bool() {
        Some(true) => "taranıyor",
        Some(false) => "tarama yok",
        None => "bilinmiyor",
    };
    let last = w["last_scan"].as_str().and_then(day_time).map(|t| format!(" · son tarama {t}")).unwrap_or_default();
    let (total, done, failed) = (n(&w["total"]).unwrap_or(0), n(&w["done"]).unwrap_or(0), n(&w["failed"]).unwrap_or(0));
    let sound_failed = n(&w["sound_failed"]).unwrap_or(0);
    let phase = match w["phase"].as_str().unwrap_or("off") {
        "waiting" => ("bekliyor: Navidrome'un taraması bitince başlar", Tone::Plain),
        "listing" => ("Navidrome'dan şarkı listesi alınıyor", Tone::Plain),
        "working" => ("çalışıyor: şarkılar indirilip işleniyor", Tone::Good),
        "unreachable" => ("Navidrome'a ulaşılamıyor; kalan şarkılar bir sonraki denemede", Tone::Bad),
        "empty" => ("duruyor: Navidrome hiç şarkı göstermiyor; re-with hesabının kütüphane iznine bak (diskteki analizler duruyor)", Tone::Bad),
        "downloads-off" => ("duruyor: Navidrome'da indirme kapalı (EnableDownloads)", Tone::Bad),
        "current" if failed + sound_failed > 0 => {
            ("tur bitti, bazı şarkılar yapılamadı (aşağıda); Navidrome yeniden tarayınca yeniden denenir, bozuk dosyalar değişince ya da bir hafta sonra", Tone::Warn)
        }
        "current" => ("güncel: her şarkı hazır; Navidrome yeniden tarayınca değişenler işlenir", Tone::Good),
        _ => ("kapalı (dalga formu ayarı yok)", Tone::Plain),
    };
    let seen = done + failed;
    let mut rows = vec![];
    let (nw, ns, nl) = (n(&w["need_wave"]).unwrap_or(0), n(&w["need_sound"]).unwrap_or(0), n(&w["need_loud"]).unwrap_or(0));
    if total > 0 && nw + ns + nl > 0 {
        let needs = [(nw, "dalga formu"), (ns, "ses analizi"), (nl, "loudness")].into_iter().filter(|(k, _)| *k > 0);
        let parts: Vec<String> = std::iter::once(format!("{total} şarkı")).chain(needs.map(|(k, what)| format!("{k} {what}"))).collect();
        rows.push(("bu tur", parts.join(" · "), Tone::Plain));
    }
    let working: Vec<(String, &'static str, String)> = w["working"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| {
                    let step = match x[1].as_str() {
                        Some("download") => "indiriliyor",
                        Some("sound") => "ses analizi",
                        Some("waveform") => "dalga formu",
                        Some("loudness") => "loudness",
                        _ => "",
                    };
                    (x[0].as_str().unwrap_or("?").to_string(), step, span(n(&x[2]).unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default();
    if w["phase"] == "working"
        && let Some(p) = n(&w["pass_s"]).filter(|p| *p > 0 && seen > 0)
    {
        let left = total.saturating_sub(seen) * p / seen;
        let at_once = if working.len() > 1 { format!(" · {} şarkı aynı anda", working.len()) } else { String::new() };
        rows.push(("hız", format!("~{}/dk · kalan ~{}{at_once}", seen * 60 / p, span(left)), Tone::Plain));
    }
    if failed > 0 {
        let last = w["last_error"].as_str().map(|e| format!(" · son: {e}")).unwrap_or_default();
        rows.push(("hata", format!("{failed}{last}"), Tone::Bad));
    }
    if sound_failed > 0 {
        rows.push(("ses hatası", format!("{sound_failed} (dalga formu yine yapıldı; Navidrome'un sonraki taramasında yeniden denenir)"), Tone::Warn));
    }
    match (n(&w["waves"]), n(&w["sounds"])) {
        (Some(wv), Some(sn)) => {
            let silent = n(&w["silent"]).filter(|s| *s > 0).map(|s| format!(" ({s} sessiz)")).unwrap_or_default();
            let louds = n(&w["louds"]).map(|l| format!(" · {l} loudness")).unwrap_or_default();
            rows.push(("diskte", format!("{wv} dalga formu · {sn} ses{silent}{louds}"), Tone::Plain));
        }
        _ => {
            if let Some(s) = n(&w["stored"]) {
                rows.push(("diskte", format!("{s} şarkı"), Tone::Plain));
            }
        }
    }
    let (on, groups) = (n(&v["sync"]["online"]).unwrap_or(0), n(&v["sync"]["groups"]).unwrap_or(0));
    View {
        title: format!("re-with {}", v["version"].as_str().unwrap_or("?")),
        meta: meta.join(" · "),
        navidrome: format!("{scan}{last}"),
        sync: format!("{on} çevrimiçi · {groups} grup"),
        phase: (phase.0.to_string(), phase.1),
        progress: (total > 0).then_some((seen.min(total), total)),
        rows,
        working,
    }
}

/// What every analysed song gets, under the phase.
const WHAT: &str = "her şarkı için dalga formu, ses (tempo, ton, enerji) ve loudness";

fn percent(seen: u64, total: u64) -> u64 {
    (seen * 100 + total / 2) / total
}

/// The screen for one snapshot as plain text: piped, or `status --once`.
pub fn render(v: &Value) -> String {
    let v = view(v);
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(if v.meta.is_empty() { v.title } else { format!("{} · {}", v.title, v.meta) });
    line(format!("Navidrome    {}", v.navidrome));
    line(String::new());
    line(format!("Analiz       {}", v.phase.0));
    line(format!("  ({WHAT})"));
    if let Some((seen, total)) = v.progress {
        let fill = (seen * 20 / total).min(20) as usize;
        line(format!("  {}{}  {seen} / {total}  %{}", "█".repeat(fill), "░".repeat(20 - fill), percent(seen, total)));
    }
    for (label, text, _) in &v.rows {
        line(format!("  {label:<11}{text}"));
    }
    for (i, (title, step, took)) in v.working.iter().enumerate() {
        let label = if i == 0 { "şimdi" } else { "" };
        let step = if step.is_empty() { String::new() } else { format!(" · {step}") };
        line(format!("  {label:<11}{title}{step} ({took})"));
    }
    line(String::new());
    line(format!("Senkron      {}", v.sync));
    out
}

/// The live screen.
pub fn draw(f: &mut ratatui::Frame, v: &View) {
    use ratatui::layout::{Constraint, Layout};
    use ratatui::style::{Color, Style, Stylize};
    use ratatui::text::{Line, Span};
    use ratatui::widgets::{Block, Gauge, Padding, Paragraph, Row, Table, Wrap};
    let tone = |t: Tone| match t {
        Tone::Plain => Style::default(),
        Tone::Good => Style::default().fg(Color::Green),
        Tone::Warn => Style::default().fg(Color::Yellow),
        Tone::Bad => Style::default().fg(Color::Red),
    };
    let label = |s: &str| Span::from(format!("{s:<11}")).dim();
    let boxed = |title: Line<'static>| Block::bordered().title(title).padding(Padding::horizontal(1));
    let lines: Vec<Line> = v.rows.iter().map(|(l, t, s)| Line::from(vec![label(l), Span::styled(t.as_str(), tone(*s))])).collect();
    let rows_p = Paragraph::new(lines).wrap(Wrap { trim: false });
    // borders and padding take 4 columns; a long row wraps onto more lines
    let rows_h = rows_p.line_count(f.area().width.saturating_sub(4)) as u16;
    let analysis_h = 2 + 1 + u16::from(v.progress.is_some()) + rows_h;
    let [head, server, analysis, now, foot] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(4), Constraint::Length(analysis_h), Constraint::Min(3), Constraint::Length(1)])
            .areas(f.area());

    f.render_widget(Line::from(vec![Span::from(v.title.as_str()).bold(), Span::from(format!("  {}", v.meta)).dim()]), head);

    let server_lines = vec![Line::from(vec![label("Navidrome"), Span::from(v.navidrome.as_str())]), Line::from(vec![label("Senkron"), Span::from(v.sync.as_str())])];
    f.render_widget(Paragraph::new(server_lines).block(boxed(Line::from(" Sunucu "))), server);

    let block = boxed(Line::from(vec![Span::from(" Analiz · "), Span::styled(format!("{} ", v.phase.0), tone(v.phase.1))]));
    let inner = block.inner(analysis);
    f.render_widget(block, analysis);
    let [what, gauge, rows] = Layout::vertical([Constraint::Length(1), Constraint::Length(u16::from(v.progress.is_some())), Constraint::Fill(1)]).areas(inner);
    f.render_widget(Line::from(WHAT).dim().italic(), what);
    if let Some((seen, total)) = v.progress {
        let g = Gauge::default()
            .ratio(seen as f64 / total as f64)
            .label(format!("{seen} / {total} · %{}", percent(seen, total)))
            .gauge_style(Style::default().fg(Color::Green).bg(Color::DarkGray));
        f.render_widget(g, gauge);
    }
    f.render_widget(rows_p, rows);

    let block = boxed(Line::from(format!(" Şimdi işlenen ({}) ", v.working.len())));
    if v.working.is_empty() {
        f.render_widget(Paragraph::new(Line::from("—").dim()).block(block), now);
    } else {
        let rows = v.working.iter().map(|(t, s, took)| Row::new(vec![t.clone(), s.to_string(), took.clone()]));
        let t = Table::new(rows, [Constraint::Fill(1), Constraint::Length(12), Constraint::Length(10)])
            .header(Row::new(vec!["şarkı", "adım", "süre"]).dim())
            .block(block);
        f.render_widget(t, now);
    }
    f.render_widget(Line::from("q / Esc: çık · her saniye yenilenir").dim(), foot);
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

/// `re-with status`: a live screen on a terminal (q, Esc or Ctrl-C quits), printed once when piped or `once`.
#[cfg(unix)]
pub fn client(path: &Path, once: bool) -> std::process::ExitCode {
    use std::io::IsTerminal;
    if once || !std::io::stdout().is_terminal() {
        return match read(path) {
            Ok(v) => {
                print!("{}", render(&v));
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("re-with çalışmıyor ({}: {e})", path.display());
                std::process::ExitCode::FAILURE
            }
        };
    }
    let mut term = ratatui::init(); // raw mode and the alternate screen; a panic puts the terminal back too
    let r = live(&mut term, path);
    ratatui::restore();
    match r {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("re-with status: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
fn live(term: &mut ratatui::DefaultTerminal, path: &Path) -> std::io::Result<()> {
    use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
    loop {
        let v = match read(path) {
            Ok(v) => view(&v),
            // e.g. restarting: keep trying
            Err(e) => View { title: "re-with".into(), phase: (format!("çalışmıyor ({}: {e})", path.display()), Tone::Bad), ..View::default() },
        };
        term.draw(|f| draw(f, &v))?;
        if event::poll(Duration::from_secs(1))?
            && let Event::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
            && (matches!(k.code, KeyCode::Char('q') | KeyCode::Esc) || (k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)))
        {
            return Ok(());
        }
    }
}

#[cfg(not(unix))]
pub fn client(_: &Path, _: bool) -> std::process::ExitCode {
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
    fn live_screen_draws_the_view() {
        let v = json!({
            "version": "0.2.9", "uptime_s": 125, "rss_kb": 40960, "sync": {"online": 2, "groups": 0},
            "waveforms": {"phase": "working", "scanning": false, "total": 10, "done": 4, "failed": 1, "pass_s": 50,
                "working": [["Artist – Song", "loudness", 3]], "last_error": "x: bad", "need_loud": 10, "waves": 9, "sounds": 9, "louds": 4}
        });
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 24)).unwrap();
        t.draw(|f| draw(f, &view(&v))).unwrap();
        let b = t.backend().buffer();
        let text: String = (0..b.area.height).map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol()).collect::<String>() + "\n").collect();
        for want in ["re-with 0.2.9", "2 dk 5 sn açık · 40 MB", "çalışıyor", "5 / 10 · %50", "10 loudness", "Artist – Song", "loudness", "2 çevrimiçi · 0 grup", "hata", "q / Esc"] {
            assert!(text.contains(want), "no {want:?} in:\n{text}");
        }
        // a wrapped row gets its lines: the disk counts below it stay on screen
        let mut v = v.clone();
        v["waveforms"]["sound_failed"] = json!(1);
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        t.draw(|f| draw(f, &view(&v))).unwrap();
        let b = t.backend().buffer();
        let text: String = (0..b.area.height).map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol()).collect::<String>() + "\n").collect();
        assert!(text.contains("ses hatası") && text.contains("diskte"), "{text}");
        // a tiny terminal must not panic
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(20, 5)).unwrap();
        t.draw(|f| draw(f, &view(&v))).unwrap();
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
