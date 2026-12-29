//! Waveforms end to end: a stub Navidrome (scan status, search3, download), real ffmpeg, the real scanner. And the
//! transcoding profiles, which need the same account.
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::{get, post}};
use md5::{Digest, Md5};
use re_with::waveform::{Account, BINS, Navidrome, Store, WaveformConfig, start};
use re_with::{Config, app};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

const PASSWORD: &str = "pw";
const NO_SIZE: u64 = u64::MAX;

#[derive(Default)]
struct Lib {
    scanning: bool,
    last_scan: String,
    songs: Vec<(String, u64, String)>, // id, size (NO_SIZE: the row has none), suffix
    audio: HashMap<String, Vec<u8>>,
    fail_search: bool,
    downloads_off: bool,
    downloads: usize,
    hidden: Vec<String>, // getSong says "not found", search3 leaves out for "ana" (another user's library)
    crash: Option<String>, // download of this id drops the connection (Navidrome going away)
    cut: Option<String>,   // download of this id breaks off in the middle (a file the disk can't read), Navidrome stays up
    listings: usize,       // of the transcoding profiles
    scan_on_list: bool,    // a scan starts while search3 is being read
    length: u32,           // the songs' duration, as Navidrome read it
}

type Shared = Arc<Mutex<Lib>>;
type Q = Query<HashMap<String, String>>;

fn authed(q: &HashMap<String, String>) -> bool {
    let (Some(t), Some(s)) = (q.get("t"), q.get("s")) else { return false };
    let want: String = Md5::digest(format!("{PASSWORD}{s}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    matches!(q.get("u").map(String::as_str), Some("re-with" | "ana")) && *t == want
}

fn ok(body: serde_json::Value) -> Response {
    let mut r = json!({"subsonic-response": {"status": "ok", "version": "1.16.1"}});
    r["subsonic-response"].as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
    Json(r).into_response()
}

fn failed(code: u32) -> Response {
    Json(json!({"subsonic-response": {"status": "failed", "error": {"code": code, "message": "no"}}})).into_response()
}

async fn scan_status(State(l): State<Shared>, Query(q): Q) -> Response {
    if !authed(&q) {
        return failed(40);
    }
    let l = l.lock().unwrap();
    ok(json!({"scanStatus": {"scanning": l.scanning, "count": l.songs.len(), "lastScan": l.last_scan}}))
}

async fn search3(State(l): State<Shared>, Query(q): Q) -> Response {
    if !authed(&q) {
        return failed(40);
    }
    let mut l = l.lock().unwrap();
    if l.fail_search {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let shifted = l.scan_on_list; // a scan starts now: rows move, the last song falls off this read
    if shifted {
        l.scanning = true;
    }
    let n: usize = q["songCount"].parse().unwrap();
    let off: usize = q.get("songOffset").map_or(0, |o| o.parse().unwrap());
    let page: Vec<_> = l
        .songs
        .iter()
        .skip(off)
        .take(n)
        .take(if shifted { l.songs.len() - 1 } else { usize::MAX })
        .filter(|s| q["u"] != "ana" || !l.hidden.contains(&s.0))
        .map(|(id, size, suffix)| json!({"id": id, "title": id, "size": (*size != NO_SIZE).then_some(size), "suffix": suffix, "albumId": "al", "duration": l.length}))
        .collect();
    ok(json!({"searchResult3": {"song": page}}))
}

async fn download(State(l): State<Shared>, Query(q): Q) -> Response {
    if !authed(&q) {
        return failed(40);
    }
    let mut l = l.lock().unwrap();
    if l.downloads_off {
        return failed(50);
    }
    if l.crash.as_ref() == Some(&q["id"]) {
        drop(l);
        panic!("stub Navidrome drops the connection"); // hyper closes it without an answer
    }
    l.downloads += 1;
    if l.cut.as_ref() == Some(&q["id"]) {
        let parts = futures_util::stream::unfold(0, |n| async move {
            if n == 0 {
                return Some((Ok(vec![0u8; 100]), 1));
            }
            tokio::time::sleep(Duration::from_millis(50)).await; // the first part is on its way
            Some((Err(std::io::Error::other("bad sector")), 2))
        });
        return ([("content-type", "audio/flac")], axum::body::Body::from_stream(parts)).into_response();
    }
    match l.audio.get(&q["id"]) {
        Some(b) => ([("content-type", "audio/flac")], b.clone()).into_response(),
        None => failed(70),
    }
}

async fn get_song(State(l): State<Shared>, Query(q): Q) -> Response {
    if !authed(&q) {
        return failed(40);
    }
    let l = l.lock().unwrap();
    if l.hidden.contains(&q["id"]) || !l.songs.iter().any(|s| s.0 == q["id"]) {
        return failed(70);
    }
    ok(json!({"song": {"id": q["id"]}}))
}

async fn login(Json(b): Json<serde_json::Value>) -> Response {
    if b != json!({"username": "re-with", "password": PASSWORD}) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({"token": "jwt"})).into_response()
}

async fn transcoding(State(l): State<Shared>, h: axum::http::HeaderMap) -> Response {
    if h.get("x-nd-authorization").is_none_or(|v| v != "Bearer jwt") {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    l.lock().unwrap().listings += 1;
    Json(json!([{"id": "1", "name": "Opus", "targetFormat": "opus", "defaultBitRate": 320, "command": ""}])).into_response()
}

async fn serve(router: Router) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    format!("http://{addr}")
}

async fn navidrome(lib: Shared) -> String {
    let r = Router::new()
        .route("/rest/getScanStatus", get(scan_status))
        .route("/rest/search3", get(search3))
        .route("/rest/download", get(download))
        .route("/rest/getSong", get(get_song))
        .route("/rest/ping", get(|Query(q): Q| async move { if authed(&q) { ok(json!({})) } else { failed(40) } }))
        .route("/auth/login", post(login))
        .route("/api/transcoding", get(transcoding))
        .with_state(lib);
    serve(r).await
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rwf-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// One second of a sine in the format of `ext`, loud as `amp`.
fn audio(dir: &Path, ext: &str, amp: f32) -> Vec<u8> {
    let out = dir.join(format!("src-{amp}.{ext}"));
    let src = format!("aevalsrc={amp}*sin(440*2*PI*t):s=44100:d=1");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", &src])
        .arg(&out)
        .status()
        .expect("ffmpeg needed for these tests")
        .success();
    assert!(ok);
    std::fs::read(out).unwrap()
}

fn account() -> Account {
    Account { user: "re-with".into(), password: PASSWORD.into() }
}

async fn run(name: &str, lib: Shared) -> (PathBuf, Arc<Mutex<Store>>) {
    let base = navidrome(lib).await;
    let dir = temp(name).join("waveforms");
    let cfg = WaveformConfig { dir: dir.clone(), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 3 }; // several at once, as on a server
    let store = start(cfg, reqwest::Client::new(), base, Default::default()).unwrap();
    (dir, store)
}

fn song(lib: &mut Lib, src: &Path, id: &str, ext: &str, amp: f32) {
    let b = audio(src, ext, amp);
    lib.songs.push((id.into(), b.len() as u64, ext.into()));
    lib.audio.insert(id.into(), b);
}

/// Waits until the folder holds exactly `ids` (sorted), or panics after 20 s.
async fn until(dir: &Path, ids: &[&str]) {
    let want: Vec<String> = ids.iter().map(|i| format!("{i}.wf")).collect();
    let mut got = vec![];
    for _ in 0..200 {
        got = std::fs::read_dir(dir)
            .map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".wf")).collect())
            .unwrap_or_default();
        got.sort();
        if got == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("waveforms: want {want:?}, got {got:?}");
}

fn new_lib(src: &Path, songs: &[(&str, &str, f32)]) -> Shared {
    let mut l = Lib { last_scan: "2026-11-22T10:00:00Z".into(), ..Lib::default() };
    for (id, ext, amp) in songs {
        song(&mut l, src, id, ext, *amp);
    }
    Arc::new(Mutex::new(l))
}

#[tokio::test]
async fn processes_the_library_at_start() {
    let src = temp("start-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "m4a", 0.25)]);
    let (dir, store) = run("start", lib).await;
    until(&dir, &["a", "b"]).await;
    let a = re_with::waveform::decode(&store.lock().unwrap().read("a").unwrap()).unwrap().1;
    assert!((125..=130).contains(&a.peaks[2000]), "{}", a.peaks[2000]);
    assert!(std::fs::read_dir(dir.join(".work")).unwrap().next().is_none(), "work files left behind");
}

#[tokio::test]
async fn new_scan_processes_new_and_removes_gone() {
    let src = temp("rescan-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    let (dir, _store) = run("rescan", lib.clone()).await;
    until(&dir, &["a", "b"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.songs.retain(|s| s.0 != "a");
        song(&mut l, &src, "c", "flac", 0.75);
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    until(&dir, &["b", "c"]).await;
}

#[tokio::test]
async fn a_broken_file_is_fetched_again_only_once_it_changes() {
    let src = temp("broken-src");
    let good = audio(&src, "flac", 0.25);
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    {
        let mut l = lib.lock().unwrap();
        l.songs.push(("bad".into(), good.len() as u64, "flac".into()));
        l.audio.insert("bad".into(), vec![0; good.len()]);
        l.songs.push(("short".into(), good.len() as u64, "flac".into()));
        l.audio.insert("short".into(), good[..4].to_vec()); // it came short: not the file's fault
        l.songs.push(("gone".into(), 9, "flac".into())); // its download fails: asked for again
    }
    let base = navidrome(lib.clone()).await;
    let dir = temp("broken").join("waveforms");
    let cfg = WaveformConfig { dir: dir.clone(), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    let progress = Arc::new(Mutex::new(re_with::status::Progress::default()));
    let _store = start(cfg, reqwest::Client::new(), base, progress.clone()).unwrap();
    let passed = async |scan: &str| {
        for _ in 0..200 {
            {
                let p = progress.lock().unwrap();
                if p.phase == re_with::status::Phase::Current && p.last_scan.as_deref() == Some(scan) {
                    return (p.total, p.done, p.failed);
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no pass after {scan}");
    };
    let (total, done, failed) = passed("2026-11-22T10:00:00Z").await;
    assert_eq!((total, done, failed, lib.lock().unwrap().downloads), (4, 1, 3, 4));
    {
        let mut l = lib.lock().unwrap();
        l.audio.insert("short".into(), good.clone());
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    let (total, done, failed) = passed("2026-11-22T11:00:00Z").await;
    assert_eq!((total, done, failed), (3, 1, 2), "a skipped file still counts as failed");
    assert_eq!(lib.lock().unwrap().downloads, 6, "only the ones whose download went wrong");
    {
        let mut l = lib.lock().unwrap();
        l.songs.retain(|s| s.0 != "gone");
        l.audio.insert("bad".into(), good); // repaired, its size as before
        l.length = 1; // Navidrome can read it now too
        l.last_scan = "2026-11-22T12:00:00Z".into();
    }
    let (_, done, failed) = passed("2026-11-22T12:00:00Z").await;
    assert_eq!((done, failed), (1, 0));
    until(&dir, &["a", "bad", "short"]).await;
}

#[tokio::test]
async fn a_file_repaired_without_a_trace_is_found_after_a_week() {
    let src = temp("week-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let good = audio(&src, "flac", 0.25);
    {
        let mut l = lib.lock().unwrap();
        l.songs.insert(0, ("bad".into(), good.len() as u64, "flac".into()));
        l.audio.insert("bad".into(), vec![0; good.len()]);
    }
    let (dir, _store) = run("week", lib.clone()).await;
    until(&dir, &["a"]).await;
    tokio::time::sleep(Duration::from_millis(500)).await; // the pass is over
    lib.lock().unwrap().audio.insert("bad".into(), good); // the same row, no new scan
    tokio::time::sleep(Duration::from_millis(500)).await;
    until(&dir, &["a"]).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(7 * 24 * 3600)).await;
    tokio::time::resume();
    until(&dir, &["a", "bad"]).await;
}

#[tokio::test]
async fn no_rescan_while_scanning_or_same_last_scan() {
    let src = temp("quiet-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let (dir, _store) = run("quiet", lib.clone()).await;
    until(&dir, &["a"]).await;
    {
        let mut l = lib.lock().unwrap();
        song(&mut l, &src, "b", "flac", 0.25); // same lastScan: not looked at
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    {
        let mut l = lib.lock().unwrap();
        l.scanning = true;
        l.last_scan = "2026-11-22T11:00:00Z".into(); // a new scan, still running
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    until(&dir, &["a"]).await;
    lib.lock().unwrap().scanning = false;
    until(&dir, &["a", "b"]).await;
}

#[tokio::test]
async fn failed_listing_deletes_nothing() {
    let src = temp("fail-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    let (dir, _store) = run("fail", lib.clone()).await;
    until(&dir, &["a", "b"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.fail_search = true;
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
    until(&dir, &["a", "b"]).await;
}

#[tokio::test]
async fn an_empty_listing_deletes_nothing() {
    let src = temp("empty-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    let (dir, _store) = run("empty", lib.clone()).await;
    until(&dir, &["a", "b"]).await;
    let songs = {
        let mut l = lib.lock().unwrap();
        l.last_scan = "2026-11-22T11:00:00Z".into();
        std::mem::take(&mut l.songs) // re-with's user lost its libraries: an ok answer with nothing in it
    };
    tokio::time::sleep(Duration::from_millis(800)).await;
    until(&dir, &["a", "b"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.songs = songs; // given back, without a new scan
        song(&mut l, &src, "c", "flac", 0.75);
    }
    until(&dir, &["a", "b", "c"]).await;
}

#[tokio::test]
async fn changed_size_reprocesses() {
    let src = temp("size-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let (dir, store) = run("size", lib.clone()).await;
    until(&dir, &["a"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.songs.clear();
        l.audio.clear();
        song(&mut l, &src, "a", "flac", 0.25);
        l.songs[0].1 += 1; // a new file under the same id
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    for _ in 0..200 {
        let p = store.lock().unwrap().read("a").and_then(|b| re_with::waveform::decode(&b)).map(|(_, l)| l.peaks[2000]);
        if p.is_some_and(|p| p < 70) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("a was not made again");
}

#[tokio::test]
async fn unsafe_id_is_skipped() {
    let src = temp("unsafe-src");
    let lib = new_lib(&src, &[("../evil", "flac", 0.5), ("a", "flac", 0.5)]);
    let (dir, _store) = run("unsafe", lib.clone()).await;
    until(&dir, &["a"]).await;
    assert_eq!(lib.lock().unwrap().downloads, 1, "the unsafe id was downloaded");
    assert!(!dir.parent().unwrap().join("evil.wf").exists());
}

#[tokio::test]
async fn downloads_disabled_stops_the_pass() {
    let src = temp("off-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    lib.lock().unwrap().downloads_off = true;
    let (dir, _store) = run("off", lib.clone()).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    until(&dir, &[]).await;
    {
        let mut l = lib.lock().unwrap();
        l.downloads_off = false;
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    until(&dir, &["a"]).await;
}

#[tokio::test]
async fn pages_through_the_library() {
    let mut l = Lib::default();
    for i in 0..1100 {
        l.songs.push((format!("s{i}"), i, "mp3".into()));
    }
    let base = navidrome(Arc::new(Mutex::new(l))).await;
    let nd = Navidrome::new(reqwest::Client::new(), base, account());
    let songs = nd.songs().await.unwrap();
    assert_eq!(songs.len(), 1100);
    assert_eq!(songs[1099].id, "s1099");
    assert_eq!(songs[1099].key.size, 1099);
    assert_eq!(songs[1099].key.suffix, "mp3");
}

#[tokio::test]
async fn rows_left_out_do_not_shift_the_pages() {
    let mut l = Lib::default();
    for i in 0..1100 {
        l.songs.push((format!("s{i}"), if i < 500 { NO_SIZE } else { i }, "mp3".into())); // a whole page without sizes
    }
    l.songs.push(("s1099".into(), 1099, "mp3".into())); // a row that comes twice
    let base = navidrome(Arc::new(Mutex::new(l))).await;
    let nd = Navidrome::new(reqwest::Client::new(), base, account());
    let songs = tokio::time::timeout(Duration::from_secs(10), nd.songs()).await.expect("the listing ends").unwrap();
    let ids: Vec<&str> = songs.iter().map(|s| s.id.as_str()).collect();
    let want: Vec<String> = (500..1100).map(|i| format!("s{i}")).collect();
    assert_eq!(ids, want, "each song once");
}

/// The relay with waveforms on; returns its base URL and the waveform folder.
async fn relay(name: &str, lib: Shared) -> (String, PathBuf) {
    let base = navidrome(lib).await;
    let dir = temp(name).join("waveforms");
    let waveforms = WaveformConfig { dir: dir.clone(), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    (serve(app(Config { navidrome: base, waveforms: Some(waveforms), status_socket: None })).await, dir)
}

/// A client's login: Subsonic token headers for user "alice" (the stub takes any user with the password).
async fn fetch(url: &str, login: bool, token_ok: bool) -> reqwest::Response {
    let mut r = reqwest::Client::new().get(url);
    if login {
        let s = "cafe";
        let pw = if token_ok { PASSWORD } else { "wrong" };
        let t: String = Md5::digest(format!("{pw}{s}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        r = r.header("X-Subsonic-User", "re-with").header("X-Subsonic-Token", t).header("X-Subsonic-Salt", s);
    }
    r.send().await.unwrap()
}

#[tokio::test]
async fn endpoint_serves_a_processed_song() {
    let src = temp("ep-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let (base, dir) = relay("ep", lib).await;
    until(&dir, &["a"]).await;
    let r = fetch(&format!("{base}/waveform/a"), true, true).await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["cache-control"], "private, max-age=86400");
    let b = r.bytes().await.unwrap();
    assert_eq!(b.len(), 2 + 2 * BINS);
    assert_eq!(u16::from_le_bytes([b[0], b[1]]) as usize, BINS);
}

#[tokio::test]
async fn endpoint_status_codes() {
    let src = temp("codes-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    lib.lock().unwrap().songs.push(("later".into(), 1, "flac".into())); // listed, no audio: never made
    let (base, dir) = relay("codes", lib.clone()).await;
    until(&dir, &["a"]).await;
    assert_eq!(fetch(&format!("{base}/waveform/a"), false, true).await.status(), 401);
    assert_eq!(fetch(&format!("{base}/waveform/a"), true, false).await.status(), 401);
    assert_eq!(fetch(&format!("{base}/waveform/later"), true, true).await.status(), 404);
    lib.lock().unwrap().hidden.push("a".into());
    assert_eq!(fetch(&format!("{base}/waveform/a"), true, true).await.status(), 404);
    assert_eq!(fetch(&format!("{base}/waveform/..%2Fa"), true, true).await.status(), 404);
}

#[tokio::test]
async fn endpoint_without_navidrome_is_503() {
    let dir = temp("down").join("waveforms");
    let waveforms = WaveformConfig { dir, account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_secs(60), workers: 1 };
    let base = serve(app(Config { navidrome: "http://127.0.0.1:1".into(), waveforms: Some(waveforms), status_socket: None })).await;
    assert_eq!(fetch(&format!("{base}/waveform/a"), true, true).await.status(), 503);
    assert_eq!(fetch(&format!("{base}/transcodings"), true, true).await.status(), 503);
}

#[tokio::test]
async fn endpoint_without_module_is_404() {
    let src = temp("off-ep-src");
    let base = serve(app(Config { navidrome: navidrome(new_lib(&src, &[])).await, waveforms: None, status_socket: None })).await;
    assert_eq!(fetch(&format!("{base}/waveform/a"), true, true).await.status(), 404);    assert_eq!(fetch(&format!("{base}/transcodings"), true, true).await.status(), 404);

}

#[tokio::test]
async fn navidrome_going_away_mid_pass_is_retried_without_a_new_scan() {
    let src = temp("away-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    lib.lock().unwrap().crash = Some("b".into());
    let (dir, _store) = run("away", lib.clone()).await;
    until(&dir, &["a"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    lib.lock().unwrap().crash = None; // back, same lastScan
    until(&dir, &["a", "b"]).await;
}

#[tokio::test]
async fn a_song_that_breaks_off_does_not_stop_the_pass() {
    let src = temp("cut-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    lib.lock().unwrap().cut = Some("a".into());
    let base = navidrome(lib).await;
    let dir = temp("cut").join("waveforms");
    let cfg = WaveformConfig { dir: dir.clone(), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    let progress: Arc<Mutex<re_with::status::Progress>> = Default::default();
    let _store = start(cfg, reqwest::Client::new(), base, progress.clone()).unwrap();
    until(&dir, &["b"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let v = progress.lock().unwrap().json(None, None);
    assert_eq!((v["phase"].as_str(), v["failed"].as_u64()), (Some("current"), Some(1)), "{v}");
}

#[tokio::test]
async fn a_scan_starting_during_the_listing_deletes_nothing() {
    let src = temp("mid-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    let (dir, _store) = run("mid", lib.clone()).await;
    until(&dir, &["a", "b"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.scan_on_list = true;
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    tokio::time::sleep(Duration::from_millis(600)).await;
    until(&dir, &["a", "b"]).await;
    {
        let mut l = lib.lock().unwrap();
        l.scan_on_list = false;
        l.scanning = false;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
    until(&dir, &["a", "b"]).await;
}

/// One snapshot from the status socket, or None while it is not there yet.
async fn snapshot(sock: &Path) -> Option<serde_json::Value> {
    use tokio::io::AsyncReadExt;
    let mut s = tokio::net::UnixStream::connect(sock).await.ok()?;
    let mut b = vec![];
    s.read_to_end(&mut b).await.ok()?;
    serde_json::from_slice(&b).ok()
}

#[tokio::test]
async fn status_socket_shows_the_pass() {
    let src = temp("status-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5), ("b", "flac", 0.25)]);
    let base = navidrome(lib).await;
    let root = temp("status");
    let (dir, sock) = (root.join("waveforms"), root.join("status.sock"));
    std::fs::write(&sock, b"stale").unwrap(); // left by a crash: must not stop the start
    let waveforms = WaveformConfig { dir, account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    serve(app(Config { navidrome: base, waveforms: Some(waveforms), status_socket: Some(sock.clone()) })).await;
    let mut last = None;
    for _ in 0..200 {
        last = snapshot(&sock).await;
        if last.as_ref().is_some_and(|v| v["waveforms"]["phase"] == "current") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let v = last.expect("no snapshot");
    let w = &v["waveforms"];
    assert_eq!(w["phase"], "current", "{v}");
    assert_eq!((w["total"].as_u64(), w["done"].as_u64(), w["failed"].as_u64()), (Some(2), Some(2), Some(0)));
    assert_eq!(w["stored"], 2);
    assert_eq!(w["scanning"], false);
    assert_eq!(v["sync"]["online"], 0);
    assert!(v["version"].is_string() && v["uptime_s"].is_u64());
}

#[tokio::test]
async fn status_says_the_library_is_empty() {
    let src = temp("status-empty-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let sock = temp("status-empty").join("status.sock");
    let dir = temp("status-empty-data").join("waveforms");
    let w = WaveformConfig { dir, account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    let _relay = serve(app(Config { navidrome: navidrome(lib.clone()).await, waveforms: Some(w), status_socket: Some(sock.clone()) })).await;
    until_phase(&sock, "current").await;
    {
        let mut l = lib.lock().unwrap();
        l.songs.clear();
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    until_phase(&sock, "empty").await;
}

#[tokio::test]
async fn status_without_waveforms_says_off() {
    let root = temp("status-off");
    let sock = root.join("status.sock");
    serve(app(Config { navidrome: "http://127.0.0.1:1".into(), waveforms: None, status_socket: Some(sock.clone()) })).await;
    let v = snapshot(&sock).await.expect("no snapshot");
    assert_eq!(v["waveforms"]["phase"], "off");
}

/// Polls the status socket until the waveform phase is `want`, or panics after 20 s.
async fn until_phase(sock: &Path, want: &str) -> serde_json::Value {
    let mut last = None;
    for _ in 0..200 {
        last = snapshot(sock).await;
        if last.as_ref().is_some_and(|v| v["waveforms"]["phase"] == want) {
            return last.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("phase: want {want}, got {last:?}");
}

#[tokio::test]
async fn a_pass_cut_by_navidrome_is_not_shown_as_up_to_date() {
    let src = temp("status-cut-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    let base = navidrome(lib.clone()).await;
    let root = temp("status-cut");
    let sock = root.join("status.sock");
    let waveforms = WaveformConfig { dir: root.join("waveforms"), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    serve(app(Config { navidrome: base, waveforms: Some(waveforms), status_socket: Some(sock.clone()) })).await;
    until_phase(&sock, "current").await;
    {
        let mut l = lib.lock().unwrap();
        song(&mut l, &src, "b", "flac", 0.25);
        l.crash = Some("b".into()); // Navidrome goes away in the middle of the next pass
        l.last_scan = "2026-11-22T11:00:00Z".into();
    }
    until_phase(&sock, "unreachable").await;
    {
        let mut l = lib.lock().unwrap();
        (l.crash, l.scanning) = (None, true); // back, and scanning: the pass waits for the scan
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let v = snapshot(&sock).await.unwrap();
    assert_eq!(v["waveforms"]["phase"], "waiting", "{v}");
}

#[tokio::test]
async fn a_new_pass_does_not_show_the_last_ones_numbers() {
    let src = temp("status-fresh-src");
    let lib = new_lib(&src, &[("a", "flac", 0.5)]);
    lib.lock().unwrap().songs.push(("broken".into(), 1, "flac".into())); // listed, no audio: fails
    let base = navidrome(lib.clone()).await;
    let root = temp("status-fresh");
    let sock = root.join("status.sock");
    let waveforms = WaveformConfig { dir: root.join("waveforms"), account: account(), ffmpeg: "ffmpeg".into(), poll: Duration::from_millis(100), workers: 1 };
    serve(app(Config { navidrome: base, waveforms: Some(waveforms), status_socket: Some(sock.clone()) })).await;
    let v = until_phase(&sock, "current").await;
    assert_eq!((v["waveforms"]["total"].as_u64(), v["waveforms"]["failed"].as_u64()), (Some(2), Some(1)));
    {
        let mut l = lib.lock().unwrap();
        l.last_scan = "2026-11-22T11:00:00Z".into();
        l.fail_search = true; // the next pass never gets past its listing
    }
    let v = until_phase(&sock, "unreachable").await;
    let w = &v["waveforms"];
    assert_eq!((w["total"].as_u64(), w["done"].as_u64(), w["failed"].as_u64()), (Some(0), Some(0), Some(0)), "{v}");
    assert!(w["last_error"].is_null(), "{v}");
}

#[tokio::test]
async fn transcodings_are_the_servers_profiles() {
    let lib = new_lib(&temp("tc-src"), &[]);
    let (base, _) = relay("tc", lib.clone()).await;
    let url = format!("{base}/transcodings");
    assert_eq!(fetch(&url, false, true).await.status(), 401);
    assert_eq!(fetch(&url, true, false).await.status(), 401);
    assert_eq!(lib.lock().unwrap().listings, 0, "nobody is told before the login is checked");
    for _ in 0..2 {
        let r = fetch(&url, true, true).await;
        assert_eq!(r.status(), 200);
        let list: serde_json::Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
        assert_eq!(list, json!([{"format": "opus", "kbps": 320}]));
    }
    assert_eq!(lib.lock().unwrap().listings, 1, "kept for a moment: Navidrome limits logins");
}

/// 12 s of 50 ms beeps twice a second (120 BPM) as FLAC: long enough for a sound.
fn beeps(dir: &Path) -> Vec<u8> {
    let out = dir.join("beeps.flac");
    let src = "aevalsrc=0.5*sin(440*2*PI*t)*lt(mod(t\\,0.5)\\,0.05):s=44100:d=12";
    let ok = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", src]).arg(&out).status().unwrap().success();
    assert!(ok);
    std::fs::read(out).unwrap()
}

/// A `/package` answer as {id: [waveform, sound, gain]}, after checking the SHA-256 at its end.
fn unpack(b: &[u8]) -> HashMap<String, [Vec<u8>; 3]> {
    use sha2::{Digest, Sha256};
    let (body, sum) = b.split_at(b.len() - 32);
    assert_eq!(Sha256::digest(body).as_slice(), sum, "sealed");
    fn take<'a>(rest: &mut &'a [u8], n: usize) -> &'a [u8] {
        let (head, tail) = rest.split_at(n);
        *rest = tail;
        head
    }
    let part = |rest: &mut &[u8]| {
        let n = u32::from_le_bytes(take(rest, 4).try_into().unwrap()) as usize;
        take(rest, n).to_vec()
    };
    let (mut out, mut rest) = (HashMap::new(), body);
    while !rest.is_empty() {
        let n = take(&mut rest, 1)[0] as usize;
        let id = String::from_utf8(take(&mut rest, n).to_vec()).unwrap();
        out.insert(id, [part(&mut rest), part(&mut rest), part(&mut rest)]);
    }
    out
}

async fn post_to(base: &str, path: &str, body: &str, login: bool) -> reqwest::Response {
    post_as(base, path, body, login.then_some("re-with")).await
}

async fn post_as(base: &str, path: &str, body: &str, user: Option<&str>) -> reqwest::Response {
    let mut r = reqwest::Client::new().post(format!("{base}/{path}")).body(body.to_string()).header("accept-encoding", "identity");
    if let Some(u) = user {
        let s = "cafe";
        let t: String = Md5::digest(format!("{PASSWORD}{s}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        r = r.header("X-Subsonic-User", u).header("X-Subsonic-Token", t).header("X-Subsonic-Salt", s);
    }
    r.send().await.unwrap()
}

// the sound is made in the same pass as the waveform; a 1 s song has none to give; only asked ids come back
#[tokio::test]
async fn package_and_manifest() {
    let src = temp("snd-src");
    let lib = new_lib(&src, &[("short", "flac", 0.5)]);
    {
        let b = beeps(&src);
        let mut l = lib.lock().unwrap();
        l.songs.push(("long".into(), b.len() as u64, "flac".into()));
        l.audio.insert("long".into(), b);
    }
    let (base, dir) = relay("snd", lib.clone()).await;
    until(&dir, &["long", "short"]).await;
    for _ in 0..100 {
        if ["long.snd", "short.snd", "long.lu", "short.lu"].iter().all(|f| dir.join(f).exists()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = post_to(&base, "package", r#"["long","short","nope"]"#, true).await;
    assert_eq!(r.status(), 200);
    let p = unpack(&r.bytes().await.unwrap());
    let mut ids: Vec<_> = p.keys().collect();
    ids.sort();
    assert_eq!(ids, ["long", "short"]);
    let sound: serde_json::Value = serde_json::from_slice(&p["long"][1]).unwrap();
    let bpm = sound[0].as_f64().unwrap();
    assert!([60.0, 120.0, 240.0].iter().any(|b| (bpm - b).abs() < 2.0), "{bpm}");
    assert!(p["short"][1].is_empty(), "nothing to hear in 1 s");
    assert!(!p["short"][0].is_empty() && !p["short"][2].is_empty(), "its waveform and gain still come");
    assert_eq!(post_to(&base, "package", r#"["long"]"#, false).await.status(), 401);
    assert_eq!(post_to(&base, "package", "not json", true).await.status(), 400);

    // loudness: both songs measured, one album: each its own gain, both the same album gain
    let r = post_to(&base, "gains", r#"["long","short","nope"]"#, true).await;
    assert_eq!(r.status(), 200);
    let v: serde_json::Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    let o = v.as_object().unwrap();
    let mut keys: Vec<_> = o.keys().collect();
    keys.sort();
    assert_eq!(keys, ["long", "short"], "{v}");
    assert!(o["long"][0].as_f64().unwrap().is_finite() && o["short"][0].as_f64().unwrap().is_finite(), "{v}");
    assert!(o["long"][1].as_f64().is_some() && o["long"][1] == o["short"][1], "{v}");
    assert_eq!(post_to(&base, "gains", r#"["long"]"#, false).await.status(), 401);

    // another user who sees only "long": nothing of "short" comes back to them, asked for or in the manifest
    lib.lock().unwrap().hidden.push("short".into());
    let r = post_as(&base, "gains", r#"["long","short"]"#, Some("ana")).await;
    let v: serde_json::Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["long"], "{v}");
    let r = post_as(&base, "package", r#"["long","short"]"#, Some("ana")).await;
    assert_eq!(unpack(&r.bytes().await.unwrap()).keys().collect::<Vec<_>>(), ["long"]);
    let r = post_as(&base, "manifest", r#"{"etag":""}"#, Some("ana")).await;
    assert_eq!(r.status(), 200);
    let v: serde_json::Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    assert_eq!(v["songs"].as_object().unwrap().keys().collect::<Vec<_>>(), ["long"], "{v}");
    let etag = v["etag"].as_str().unwrap().to_string();
    // nothing changed: the etag alone
    let r = post_as(&base, "manifest", &json!({"etag": etag}).to_string(), Some("ana")).await;
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&r.bytes().await.unwrap()).unwrap(), json!({"etag": etag}));
    // zstd when asked for. Plain HTTP: a reqwest built with zstd (the app's, in a workspace build) would unpack it
    let head = {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let s = "cafe";
        let t: String = Md5::digest(format!("{PASSWORD}{s}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let mut c = tokio::net::TcpStream::connect(base.trim_start_matches("http://")).await.unwrap();
        let req = format!("POST /manifest HTTP/1.1\r\nHost: x\r\nAccept-Encoding: zstd\r\nX-Subsonic-User: re-with\r\nX-Subsonic-Token: {t}\r\nX-Subsonic-Salt: {s}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
        c.write_all(req.as_bytes()).await.unwrap();
        let mut b = vec![];
        c.read_to_end(&mut b).await.unwrap();
        String::from_utf8_lossy(&b[..b.windows(4).position(|w| w == b"\r\n\r\n").unwrap()]).to_ascii_lowercase()
    };
    assert!(head.starts_with("http/1.1 200") && head.contains("content-encoding: zstd"), "{head}");
    assert_eq!(post_as(&base, "manifest", "{}", None).await.status(), 401);
    assert_eq!(post_as(&base, "manifest", "nope", Some("ana")).await.status(), 400);
}
