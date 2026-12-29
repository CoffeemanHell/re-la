//! Discord Rich Presence (option "discord", off by default): what plays, shown by the Discord app on this computer. It
//! goes over that app's local socket, so no Discord login is needed. The connection is the presence: closing it (switched
//! off, the queue's end, quit) takes it away.
use crate::hub::player as core;
use crate::mpris;
use rela_core::i18n::tr;
use rela_core::player::PlayerSnapshot;
use rela_core::queue::public_url;
use rela_core::subwave::{SubwaveSnapshot, local_now};
use rela_core::sync::SyncSnapshot;
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::io;
use std::pin::{Pin, pin};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, sleep_until, timeout};

/// re-la's application in Discord's developer portal (public, not a secret). Its name is what one "listens to"; its art
/// assets are "logo" and "pause" (extras/discord). Empty: Discord is never looked for.
const APP_ID: &str = "1587523114609410211";

const SETTLE: Duration = Duration::from_millis(300); // a song change comes in several steps
const COVER_WAIT: Duration = Duration::from_secs(3); // then the song shows with the logo until its cover is known
const GAP: Duration = Duration::from_secs(4); // Discord takes 5 updates in 20 s
const RETRY: Duration = Duration::from_secs(15); // no Discord running
const COVER_AGAIN: Duration = Duration::from_secs(60); // no cover came: asked again with the next change after this
const ANSWER: Duration = Duration::from_secs(5);

/// What plays, as Discord is told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Now {
    title: String,
    artist: String,
    album: String,
    cover: Cover,
    playing: bool,
    position: i64, // ms, at wall clock `at`
    at: i64,
    duration: i64, // ms; 0: not known (a plain station)
    party: usize,  // people listening together, us too; 0: alone
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Cover {
    #[default]
    None,
    Song { id: String, art: String, album: String }, // its id, its coverArt and its album's id
    Link(String),
}

impl Now {
    /// The same picture on Discord: time runs there by itself, so only a jump counts.
    fn same(&self, o: &Now) -> bool {
        let at = |n: &Now| if n.playing { n.at - n.position } else { n.position };
        (at(self) - at(o)).abs() < 1500 && *self == Now { position: self.position, at: self.at, ..o.clone() }
    }
}

fn now(p: &PlayerSnapshot, sw: &SubwaveSnapshot, party: usize, at: i64) -> Option<Now> {
    let s = mpris::status(p, true, sw, "");
    let station = !p.station.is_empty();
    if s.playback == "Stopped" || (p.over && !station) {
        return None;
    }
    let live = station && sw.active;
    let (position, duration) = if live {
        (sw.elapsed_ms(at), sw.now["duration"].as_i64().unwrap_or(0) * 1000)
    } else {
        ((p.position * 1000.0) as i64, s.meta.length_us.unwrap_or(0) / 1000)
    };
    let of = |k: &str| p.current[k].as_str().unwrap_or_default().to_string();
    let cover = if live && public_url(&sw.cover_url) {
        Cover::Link(sw.cover_url.clone())
    } else if !station && !(of("coverArt") + &of("albumId")).is_empty() {
        Cover::Song { id: of("id"), art: of("coverArt"), album: of("albumId") }
    } else {
        Cover::None
    };
    Some(Now {
        title: s.meta.title,
        artist: s.meta.artist.unwrap_or_default(),
        album: s.meta.album.unwrap_or_default(),
        cover,
        playing: p.playing,
        position: position.max(0),
        at,
        duration,
        party,
    })
}

/// How many listen together, whether we lead or follow; 0 when alone. Only the number leaves this computer.
fn party(s: &SyncSnapshot) -> usize {
    if s.following.is_empty() {
        return if s.listeners.is_empty() { 0 } else { s.listeners.len() + 1 };
    }
    let root = s.following.to_lowercase();
    let followers = s.users.iter().filter(|u| u["following"].as_str().is_some_and(|f| f.to_lowercase() == root)).count();
    1 + (followers + usize::from(s.hidden)).max(1) // hidden: we are not on the list
}

/// Discord refuses the whole update over one text shorter than 2 or longer than 128 (UTF-16 units).
fn fit(s: &str) -> Option<String> {
    let s = s.trim();
    let units = s.encode_utf16().count();
    match units {
        0 => None,
        1 => Some(format!("{s}\u{200b}")),
        2..=128 => Some(s.into()),
        _ => {
            let mut left = 127;
            let cut: String = s.chars().take_while(|c| { let fits = c.len_utf16() <= left; left = left.saturating_sub(c.len_utf16()); fits }).collect();
            Some(format!("{}…", cut.trim_end()))
        }
    }
}

fn clock(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn activity(n: &Now, cover: Option<&str>) -> Value {
    let mut a = json!({"type": 2, "status_display_type": 2}).as_object().cloned().unwrap_or_default(); // "Listening to <song>"
    let put = |m: &mut Map<String, Value>, key: &str, v: Option<String>| {
        if let Some(v) = v {
            m.insert(key.into(), v.into());
        }
    };
    let paused = tr("Duraklatıldı", "Paused");
    // the third line: Discord has no time bar that stands still
    let mut line = vec![];
    if !n.playing {
        line.push(if n.duration > 0 { format!("{paused} · {} / {}", clock(n.position), clock(n.duration)) } else { paused.into() });
    }
    if n.party > 1 {
        line.push(tr("{n} kişi birlikte dinliyor", "{n} listening together").replace("{n}", &n.party.to_string()));
    }
    if !n.album.is_empty() {
        line.push(n.album.clone());
    }
    let mut assets = Map::new();
    put(&mut assets, "large_image", Some(cover.unwrap_or("logo").into()));
    put(&mut assets, "large_text", fit(&line.join(" · ")));
    if !n.playing {
        put(&mut assets, "small_image", Some("pause".into()));
        put(&mut assets, "small_text", Some(paused.into()));
    }
    put(&mut a, "details", fit(&n.title));
    put(&mut a, "state", fit(&n.artist));
    a.insert("assets".into(), assets.into());
    if n.playing && n.duration > n.position {
        let start = n.at - n.position;
        a.insert("timestamps".into(), json!({"start": start, "end": start + n.duration}));
    }
    a.into()
}

// ------------------------------------------------------------------ Discord's socket

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

struct Conn<P> {
    pipe: P,
    got: VecDeque<u8>,
}

impl<P: AsyncRead + AsyncWrite + Unpin> Conn<P> {
    /// Says who we are and waits until Discord is ready.
    async fn open(pipe: P) -> io::Result<Conn<P>> {
        let mut c = Conn { pipe, got: VecDeque::new() };
        c.send(HANDSHAKE, json!({"v": 1, "client_id": APP_ID}).to_string().as_bytes()).await?;
        let ready = async { while c.frame().await?["evt"] != "READY" {} Ok(()) };
        timeout(ANSWER, ready).await.map_err(|_| io::ErrorKind::TimedOut)?.map(|()| c)
    }

    async fn send(&mut self, op: u32, body: &[u8]) -> io::Result<()> {
        let mut b = [op.to_le_bytes(), (body.len() as u32).to_le_bytes()].concat();
        b.extend(body);
        timeout(ANSWER, self.pipe.write_all(&b)).await.map_err(|_| io::ErrorKind::TimedOut)?
    }

    /// Discord's next message, pings answered. What came of one so far is kept when this is dropped.
    async fn frame(&mut self) -> io::Result<Value> {
        loop {
            while self.got.len() >= 8 {
                let head: Vec<u8> = self.got.iter().take(8).copied().collect();
                let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
                let (op, len) = (word(0), word(4) as usize);
                if len > 64 * 1024 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if self.got.len() < 8 + len {
                    break;
                }
                let body: Vec<u8> = self.got.drain(..8 + len).skip(8).collect();
                match op {
                    PING => self.send(PONG, &body).await?,
                    CLOSE => return Err(io::Error::other(format!("Discord: {}", String::from_utf8_lossy(&body)))),
                    _ => return Ok(serde_json::from_slice(&body).unwrap_or_default()),
                }
            }
            let mut b = [0; 4096];
            let n = self.pipe.read(&mut b).await?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.got.extend(&b[..n]);
        }
    }

    /// Reads what Discord says until it is gone.
    async fn serve(&mut self) {
        while let Ok(m) = self.frame().await {
            if m["evt"] == "ERROR" {
                eprintln!("discord: {}", m["data"]["message"]);
            }
        }
    }
}

/// f, with Discord answered meanwhile; `conn` is None once Discord is gone.
async fn beside<P: AsyncRead + AsyncWrite + Unpin, T>(conn: &mut Option<Conn<P>>, f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    if let Some(c) = conn {
        tokio::select! {
            biased;
            v = &mut f => return v,
            _ = c.serve() => {}
        }
        *conn = None;
    }
    f.await
}

/// Shows what `rx` holds, the newest only, until its sender is gone.
async fn run<P: AsyncRead + AsyncWrite + Unpin>(
    rx: watch::Receiver<Option<Now>>,
    connect: impl AsyncFn() -> Option<P>,
    image: impl AsyncFn(Cover) -> Option<String>,
) {
    let mut last = Instant::now().checked_sub(GAP).unwrap_or_else(Instant::now);
    let mut wait = rx.clone();
    while wait.wait_for(Option::is_some).await.is_ok() {
        // nothing to show: `show` is dropped wherever it waits, and the connection with it
        tokio::select! {
            r = wait.wait_for(Option::is_none) => if r.is_err() { return },
            () = show(rx.clone(), &connect, &image, &mut last) => {}
        }
    }
}

async fn show<P: AsyncRead + AsyncWrite + Unpin>(
    mut rx: watch::Receiver<Option<Now>>,
    connect: &impl AsyncFn() -> Option<P>,
    image: &impl AsyncFn(Cover) -> Option<String>,
    last: &mut Instant,
) {
    let mut conn: Option<Conn<P>> = None;
    let mut cover = (Cover::None, None::<String>);
    let mut asked: Option<Pin<Box<dyn Future<Output = Option<String>> + '_>>> = None;
    let mut asked_at = Instant::now();
    let mut n = 0u64;
    loop {
        beside(&mut conn, sleep(SETTLE)).await;
        let Some(want) = rx.borrow().as_ref().map(|n| n.cover.clone()) else { return };
        let again = cover.1.is_none() && asked.is_none() && asked_at.elapsed() >= COVER_AGAIN;
        if want != cover.0 || again {
            asked_at = Instant::now();
            asked = (want != Cover::None).then(|| Box::pin(image(want.clone())) as _);
            cover = (want, None);
            if let Some(a) = &mut asked
                && let Ok(link) = beside(&mut conn, timeout(COVER_WAIT, a)).await
            {
                cover.1 = link;
                asked = None;
            }
        }
        beside(&mut conn, sleep_until(*last + GAP)).await;
        let Some(now) = rx.borrow_and_update().clone() else { return };
        if now.cover != cover.0 {
            continue; // another song by now
        }
        if conn.is_none() {
            if let Some(pipe) = connect().await {
                conn = Conn::open(pipe).await.inspect_err(|e| eprintln!("discord: {e}")).ok();
            }
            if conn.is_none() {
                sleep(RETRY).await;
                continue;
            }
        }
        if let Some(c) = &mut conn {
            n += 1;
            let args = json!({"pid": std::process::id(), "activity": activity(&now, cover.1.as_deref())});
            let sent = c.send(FRAME, json!({"cmd": "SET_ACTIVITY", "args": args, "nonce": n.to_string()}).to_string().as_bytes()).await;
            *last = Instant::now();
            if sent.is_err() {
                conn = None;
                continue;
            }
            // until there is something new to show, or Discord is gone and has to be found again
            tokio::select! {
                _ = rx.changed() => {}
                link = async { match &mut asked { Some(a) => a.await, None => std::future::pending().await } } => {
                    cover.1 = link;
                    asked = None;
                }
                () = c.serve() => conn = None,
            }
        }
    }
}

/// Discord's socket: in the first of these folders that is set, as Discord picks it; a Flatpak or Snap one in its own.
#[cfg(unix)]
async fn connect() -> Option<tokio::net::UnixStream> {
    let dir = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(|v| std::env::var_os(v).filter(|d| !d.is_empty()));
    let dir = std::path::PathBuf::from(dir.unwrap_or_else(|| "/tmp".into()));
    for app in ["", "app/com.discordapp.Discord", ".flatpak/com.discordapp.Discord/xdg-run", "app/dev.vencord.Vesktop", ".flatpak/dev.vencord.Vesktop/xdg-run", "snap.discord"] {
        for i in 0..10 {
            if let Ok(s) = tokio::net::UnixStream::connect(dir.join(app).join(format!("discord-ipc-{i}"))).await {
                return Some(s);
            }
        }
    }
    None
}

#[cfg(windows)]
async fn connect() -> Option<tokio::net::windows::named_pipe::NamedPipeClient> {
    (0..10).find_map(|i| tokio::net::windows::named_pipe::ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
}

/// A link Discord can load, at most 256 characters: it takes no longer one.
async fn image(cover: Cover) -> Option<String> {
    let link = match cover {
        Cover::None => None,
        Cover::Link(l) => Some(l),
        Cover::Song { id, art, album } => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            core().call(move |c| {
                c.public_cover(id, &art, album, move |l| {
                    let _ = tx.send(l);
                })
            });
            rx.await.ok().flatten()
        }
    };
    link.filter(|l| l.len() <= 256)
}

// ------------------------------------------------------------------ what the front end's listener hands over

#[derive(Default)]
struct Feed {
    player: Option<PlayerSnapshot>, // None: switched off
    subwave: SubwaveSnapshot,
    party: usize,
    played: bool, // since re-la started: the queue it opens with is not shown before it plays
}

impl Feed {
    fn player(&mut self, p: &PlayerSnapshot) {
        self.played |= p.playing;
        let on = p.options.get("discord").and_then(Value::as_bool).unwrap_or(false);
        self.player = on.then(|| p.clone());
    }
    fn now(&self, at: i64) -> Option<Now> {
        let p = self.player.as_ref().filter(|_| self.played)?;
        now(p, &self.subwave, self.party, at)
    }
}

static FEED: Mutex<Option<Feed>> = Mutex::new(None);
static TX: OnceLock<watch::Sender<Option<Now>>> = OnceLock::new();

fn feed(f: impl FnOnce(&mut Feed)) {
    let Some(tx) = TX.get() else { return };
    let mut feed = FEED.lock().unwrap();
    let feed = feed.get_or_insert_default();
    f(feed);
    let new = feed.now(local_now());
    tx.send_if_modified(|old| {
        let same = match (&*old, &new) {
            (Some(a), Some(b)) => a.same(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            *old = new;
        }
        !same
    });
}

pub fn player(p: &PlayerSnapshot) {
    feed(|f| f.player(p));
}

pub fn subwave(s: &SubwaveSnapshot) {
    feed(|f| f.subwave = s.clone());
}

pub fn sync(s: &SyncSnapshot) {
    feed(|f| f.party = party(s));
}

/// Starts the thread that talks to Discord; it sleeps while the option is off.
pub fn start() {
    let (tx, rx) = watch::channel(None);
    if APP_ID.is_empty() || TX.set(tx).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("re-la-discord".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("discord runtime");
        rt.block_on(run(rx, connect, image));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use tokio::io::DuplexStream;

    fn snapshot(playing: bool) -> PlayerSnapshot {
        PlayerSnapshot {
            current: json!({"id": "s1", "title": "Song", "artist": "Artist", "album": "Album", "albumId": "al1", "coverArt": "mf-s1_1f", "duration": 245}),
            playing,
            position: 83.0,
            options: json!({"discord": true}).as_object().unwrap().clone(),
            ..Default::default()
        }
    }

    fn song(playing: bool) -> Now {
        now(&snapshot(playing), &SubwaveSnapshot::default(), 0, 1_000_000).unwrap()
    }

    #[test]
    fn a_playing_song_has_a_time_bar() {
        assert_eq!(
            activity(&song(true), Some("https://m.example.com/c")),
            json!({"type": 2, "status_display_type": 2, "details": "Song", "state": "Artist",
                "timestamps": {"start": 917_000, "end": 1_162_000},
                "assets": {"large_image": "https://m.example.com/c", "large_text": "Album"}})
        );
    }

    #[test]
    fn a_paused_song_says_where() {
        assert_eq!(
            activity(&song(false), None),
            json!({"type": 2, "status_display_type": 2, "details": "Song", "state": "Artist",
                "assets": {"large_image": "logo", "large_text": "Duraklatıldı · 1:23 / 4:05 · Album", "small_image": "pause", "small_text": "Duraklatıldı"}})
        );
        assert_eq!((clock(3_725_000), clock(9_000)), ("1:02:05".into(), "0:09".into()));
    }

    #[test]
    fn stations() {
        let mut p = snapshot(true);
        p.station = json!({"id": "r1", "name": "Radio One"}).as_object().unwrap().clone();
        let a = activity(&now(&p, &SubwaveSnapshot::default(), 0, 0).unwrap(), None);
        assert_eq!(a, json!({"type": 2, "status_display_type": 2, "details": "Radio One", "assets": {"large_image": "logo"}}));
        let mut sw = SubwaveSnapshot {
            active: true,
            now: json!({"id": "s9", "title": "Live", "artist": "L", "album": "M", "duration": 200}),
            cover_url: "https://radio.example.com/api/cover/s9".into(),
            started_at: 1000,
            server_at: 5000,
            local_at: 5000,
            ..Default::default()
        };
        let n = now(&p, &sw, 0, 11_000).unwrap();
        assert_eq!((n.title.as_str(), n.position, n.duration), ("Live", 10_000, 200_000));
        assert_eq!(n.cover, Cover::Link("https://radio.example.com/api/cover/s9".into()));
        sw.cover_url = "http://192.168.1.4/api/cover/s9".into();
        assert_eq!(now(&p, &sw, 0, 11_000).unwrap().cover, Cover::None, "Discord can't open it");
    }

    #[test]
    fn listening_together_is_a_number() {
        let mut s = SyncSnapshot {
            available: true,
            users: vec![json!({"user": "a", "following": null}), json!({"user": "b", "following": "A"}), json!({"user": "me", "following": "A"}), json!({"user": "x", "following": "y"})],
            listeners: vec![],
            following: String::new(),
            can_control: true,
            allow_control: false,
            hidden: false,
        };
        assert_eq!(party(&s), 0);
        s.listeners = vec!["b".into(), "c".into()];
        assert_eq!(party(&s), 3, "we lead");
        s.listeners.clear();
        s.following = "A".into();
        assert_eq!(party(&s), 3, "we follow");
        s.users.clear();
        assert_eq!(party(&s), 2, "the list is not here yet");
        s.hidden = true;
        assert_eq!(party(&s), 2);
        let a = activity(&Now { party: 3, ..song(true) }, None);
        assert_eq!(a["assets"]["large_text"], "3 kişi birlikte dinliyor · Album");
    }

    #[test]
    fn texts_discord_takes() {
        assert_eq!(fit("  "), None);
        assert_eq!(fit("X").unwrap().encode_utf16().count(), 2);
        assert_eq!(fit("ab").unwrap(), "ab");
        for long in ["a".repeat(200), "🎵".repeat(100), format!("a{}", "🎵".repeat(100))] {
            let t = fit(&long).unwrap();
            assert!((126..=128).contains(&t.encode_utf16().count()) && t.ends_with('…'), "{t}");
        }
        let a = activity(&Now { title: "X".into(), artist: String::new(), album: String::new(), ..song(true) }, None);
        assert!(a.get("state").is_none() && a["assets"].get("large_text").is_none(), "{a}");
    }

    #[test]
    fn shown_once_played_until_the_queue_ends_or_off() {
        let mut f = Feed::default();
        f.player(&snapshot(false));
        assert_eq!(f.now(0), None, "the queue re-la opened with");
        f.player(&snapshot(true));
        f.player(&snapshot(false));
        assert!(f.now(0).is_some());
        f.player(&PlayerSnapshot { over: true, ..snapshot(false) });
        assert_eq!(f.now(0), None);
        f.player(&PlayerSnapshot { options: Map::new(), ..snapshot(true) });
        assert_eq!(f.now(0), None, "off is the default");
    }

    #[test]
    fn time_running_on_is_nothing_new() {
        let a = song(true);
        assert!(a.same(&Now { position: a.position + 60_000, at: a.at + 60_400, ..a.clone() }));
        assert!(!a.same(&Now { position: a.position + 60_000, at: a.at + 1_000, ..a.clone() }), "a seek");
        assert!(!a.same(&Now { playing: false, ..a.clone() }));
        let p = song(false);
        assert!(p.same(&Now { at: p.at + 60_000, ..p.clone() }));
        assert!(!p.same(&Now { position: 0, ..p.clone() }));
    }

    // ---------------------------------------------------------------- against a fake Discord

    struct Discord {
        c: Conn<DuplexStream>,
    }

    impl Discord {
        async fn raw(&mut self) -> (u32, Value) {
            let mut head = [0; 8];
            self.c.pipe.read_exact(&mut head).await.unwrap();
            let len = u32::from_le_bytes(head[4..].try_into().unwrap());
            let mut body = vec![0; len as usize];
            self.c.pipe.read_exact(&mut body).await.unwrap();
            (u32::from_le_bytes(head[..4].try_into().unwrap()), serde_json::from_slice(&body).unwrap())
        }
        async fn greet(&mut self) {
            let (op, m) = self.raw().await;
            assert_eq!((op, &m["v"]), (HANDSHAKE, &json!(1)));
            self.c.send(FRAME, br#"{"cmd":"DISPATCH","evt":"READY"}"#).await.unwrap();
        }
        async fn activity(&mut self) -> Value {
            let (op, m) = self.raw().await;
            assert_eq!((op, &m["cmd"], &m["args"]["pid"]), (FRAME, &json!("SET_ACTIVITY"), &json!(std::process::id())));
            m["args"]["activity"].clone()
        }
        async fn closed(&mut self) -> bool {
            self.c.pipe.read(&mut [0]).await.unwrap() == 0
        }
        async fn quiet(&mut self, s: u64) -> bool {
            timeout(Duration::from_secs(s), self.c.pipe.read(&mut [0])).await.is_err()
        }
    }

    type Pipes = RefCell<VecDeque<DuplexStream>>;

    fn discord(pipes: &Pipes) -> Discord {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        pipes.borrow_mut().push_back(theirs);
        Discord { c: Conn { pipe: ours, got: VecDeque::new() } }
    }

    fn cover(id: &str) -> Cover {
        Cover::Song { id: id.into(), art: format!("mf-{id}_1f"), album: "al1".into() }
    }

    #[test]
    fn the_cover_is_the_songs() {
        assert_eq!(song(true).cover, cover("s1"));
        let mut p = snapshot(true);
        p.current = json!({"id": "s1", "title": "Song"});
        assert_eq!(now(&p, &SubwaveSnapshot::default(), 0, 0).unwrap().cover, Cover::None);
    }

    /// Runs `test` beside the presence, whose covers take `cover_s` seconds. The clock jumps over every wait.
    fn beside_run(cover_s: u64, test: impl AsyncFnOnce(watch::Sender<Option<Now>>, &Pipes)) {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
        rt.block_on(async {
            let pipes = Pipes::default();
            let (tx, rx) = watch::channel(None);
            let failed = std::cell::Cell::new(false);
            let image = async |c: Cover| {
                sleep(Duration::from_secs(cover_s)).await;
                match c {
                    Cover::Song { id, .. } if id == "flaky" && !failed.replace(true) => None,
                    Cover::Song { id, .. } => Some(format!("https://m/{id}")),
                    _ => None,
                }
            };
            let connect = async || pipes.borrow_mut().pop_front();
            tokio::join!(run(rx, connect, image), test(tx, &pipes)); // test drops tx: run ends too
        });
    }

    #[test]
    fn shows_the_newest_with_a_gap_and_goes_at_once() {
        beside_run(0, async |tx, pipes| {
            let mut d = discord(pipes);
            tx.send(Some(song(true))).unwrap();
            d.greet().await;
            assert_eq!(d.activity().await["assets"]["large_image"], "https://m/s1");
            let sent = Instant::now();
            for title in ["two", "three", "four"] {
                tx.send(Some(Now { title: title.into(), cover: cover(title), ..song(true) })).unwrap();
                sleep(Duration::from_millis(400)).await;
            }
            let a = d.activity().await;
            assert_eq!((&a["details"], &a["assets"]["large_image"]), (&json!("four"), &json!("https://m/four")));
            assert!(sent.elapsed() >= GAP, "{:?}", sent.elapsed());
            assert!(d.quiet(60).await, "nothing changed");
            tx.send(Some(song(false))).unwrap();
            assert_eq!(d.activity().await["assets"]["small_image"], "pause");
            let off = Instant::now();
            tx.send(None).unwrap();
            assert!(d.closed().await && off.elapsed() < Duration::from_millis(50), "{:?}", off.elapsed());
        });
    }

    #[test]
    fn a_slow_cover_comes_later() {
        beside_run(10, async |tx, pipes| {
            let mut d = discord(pipes);
            tx.send(Some(song(true))).unwrap();
            d.greet().await;
            assert_eq!(d.activity().await["assets"]["large_image"], "logo");
            assert_eq!(d.activity().await["assets"]["large_image"], "https://m/s1");
            assert!(d.quiet(60).await);
        });
    }

    #[test]
    fn a_failed_cover_is_asked_for_again_but_not_at_once() {
        beside_run(0, async |tx, pipes| {
            let mut d = discord(pipes);
            let song = |title: &str| Some(Now { title: title.into(), cover: cover("flaky"), ..song(true) });
            tx.send(song("one")).unwrap();
            d.greet().await;
            assert_eq!(d.activity().await["assets"]["large_image"], "logo");
            tx.send(song("two")).unwrap();
            assert_eq!(d.activity().await["assets"]["large_image"], "logo", "too soon");
            sleep(COVER_AGAIN).await;
            tx.send(song("three")).unwrap();
            assert_eq!(d.activity().await["assets"]["large_image"], "https://m/flaky");
        });
    }

    #[test]
    fn discord_may_come_late_quit_and_come_back() {
        beside_run(0, async |tx, pipes| {
            tx.send(Some(song(true))).unwrap();
            sleep(Duration::from_secs(40)).await; // not running yet
            let mut d = discord(pipes);
            d.greet().await;
            d.activity().await;
            d.c.send(PING, br#"{"x":1}"#).await.unwrap();
            assert_eq!(d.raw().await, (PONG, json!({"x": 1})));
            drop(d);
            sleep(Duration::from_secs(40)).await;
            let mut d = discord(pipes);
            d.greet().await;
            assert_eq!(d.activity().await["details"], "Song");
            // refuses us (a wrong application): tried again later
            d.c.send(CLOSE, br#"{"code":4000,"message":"Invalid Client ID"}"#).await.unwrap();
            assert!(d.closed().await);
        });
    }
}
