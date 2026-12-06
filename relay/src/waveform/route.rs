//! `GET /waveform/{id}`: a made song's levels for a logged-in client that can see the song.
//! `POST /manifest` ({"etag": the last answer's or ""}): {"etag", "songs": {id: hash}} of every song the client sees that has a
//! waveform, a sound or a gain (the hash is `entry_hash` of what `/package` gives for it); only {"etag"} when nothing
//! changed since that answer.
//! `POST /package` (a JSON array of song ids, at most 1000): what those songs have, whole, in one answer, zstd when asked
//! for: per song `id length` u8, the id, then its waveform body (as `/waveform/{id}` gives it), its sound's and its gain's
//! JSON text, each with a u32 LE length (0: none); the answer ends with the SHA-256 of all before it.
//! `POST /sounds` (a JSON array of song ids): the sounds of those songs, for a logged-in client.
//! `POST /gains` (a JSON array of song ids, the same way): {id: [own gain, album gain or null]} in dB, for loudness
//! normalization.
//! `POST /library` ({"etag": the last answer's or ""}): every sound and gain of the songs the client sees, zstd when
//! asked for; only {"etag"} when nothing changed since that answer.
//! The bulk answers hold only songs the caller's own login lists in Navidrome (a user may see only some libraries).
use super::sound::Sound;
use super::store::levels_body;
use super::{Store, body as body_of, safe_id};
use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
struct Ctx {
    store: Option<Arc<Mutex<Store>>>,
    http: reqwest::Client,
    navidrome: String,
    seen: Arc<Mutex<HashMap<String, (Instant, Seen)>>>, // user: the song ids their login lists
}

type Seen = Arc<HashSet<String>>;

/// How long a user's list of songs is used before Navidrome is walked again.
/// shortcut: a song added to or taken from a user's libraries counts only after this; Navidrome's last scan as a stamp
/// would be exact.
const SEEN_FOR: Duration = Duration::from_secs(5 * 60);

/// `store` None: waveforms are off and every request is a 404.
pub fn router(store: Option<Arc<Mutex<Store>>>, http: reqwest::Client, navidrome: String) -> Router {
    Router::new()
        .route("/waveform/{id}", get(waveform))
        .route("/manifest", post(manifest).layer(tower_http::compression::CompressionLayer::new()))
        .route("/package", post(package).layer(tower_http::compression::CompressionLayer::new()))
        .route("/sounds", post(sounds).layer(axum::extract::DefaultBodyLimit::max(8 << 20))) // MAX_IDS ids
        .route("/gains", post(gains).layer(axum::extract::DefaultBodyLimit::max(8 << 20)))
        .route("/library", post(library).layer(tower_http::compression::CompressionLayer::new()))
        .with_state(Ctx { store, http, navidrome, seen: Arc::default() })
}

enum Can {
    See,
    NotFound,
    Denied,
    Unavailable,
}

/// The caller's own login asks Navidrome for the song: one call checks both the login and that this user's
/// libraries hold it. The token goes to 127.0.0.1 only and is never kept or logged.
async fn can_see(c: &Ctx, id: &str, h: &HeaderMap) -> Can {
    ask(c, "getSong", Some(id), h).await
}

/// Navidrome's answer to `method` (with `id`) under the caller's login.
async fn ask(c: &Ctx, method: &str, id: Option<&str>, h: &HeaderMap) -> Can {
    match call(c, method, id.map(|id| ("id", id)).as_slice(), h).await {
        Ok(_) => Can::See,
        Err(e) => e,
    }
}

fn user(h: &HeaderMap) -> &str {
    h.get("x-subsonic-user").and_then(|v| v.to_str().ok()).unwrap_or_default()
}

/// Navidrome's "subsonic-response" to `method` with `params` under the caller's login.
async fn call(c: &Ctx, method: &str, params: &[(&str, &str)], h: &HeaderMap) -> Result<Value, Can> {
    let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let (u, t, s) = (user(h), get("x-subsonic-token"), get("x-subsonic-salt"));
    if u.is_empty() || t.is_empty() || s.is_empty() {
        return Err(Can::Denied);
    }
    let mut q = vec![("u", u), ("t", t), ("s", s), ("v", "1.16.1"), ("c", "re-with"), ("f", "json")];
    q.extend_from_slice(params);
    let url = reqwest::Url::parse_with_params(&format!("{}/rest/{method}", c.navidrome.trim_end_matches('/')), &q).map_err(|_| Can::Unavailable)?;
    let resp = c.http.get(url).send().await.map_err(|_| Can::Unavailable)?;
    let b = resp.bytes().await.map_err(|_| Can::Unavailable)?;
    let mut v = serde_json::from_slice::<Value>(&b).map_err(|_| Can::Unavailable)?;
    let r = v["subsonic-response"].take();
    match (r["status"].as_str(), r["error"]["code"].as_u64()) {
        (Some("ok"), _) => Ok(r),
        (Some("failed"), Some(70)) => Err(Can::NotFound),
        (Some("failed"), _) => Err(Can::Denied),
        _ => Err(Can::Unavailable),
    }
}

/// The song ids the caller's login lists (search3 walked page by page), kept for `SEEN_FOR`. Call after the login was
/// checked: the kept list is found by the user name alone.
async fn visible(c: &Ctx, h: &HeaderMap) -> Result<Seen, Can> {
    const PAGE: usize = 500;
    const MAX_SONGS: usize = 1_000_000;
    if let Some((at, ids)) = c.seen.lock().unwrap().get(user(h))
        && at.elapsed() < SEEN_FOR
    {
        return Ok(ids.clone());
    }
    let mut ids = HashSet::new();
    let page = PAGE.to_string();
    for off in (0..MAX_SONGS).step_by(PAGE) {
        let off = off.to_string();
        let params = [("query", ""), ("songCount", page.as_str()), ("songOffset", off.as_str()), ("artistCount", "0"), ("albumCount", "0")];
        let r = call(c, "search3", &params, h).await?;
        let songs = r["searchResult3"]["song"].as_array().map(Vec::as_slice).unwrap_or_default();
        ids.extend(songs.iter().filter_map(|s| s["id"].as_str().map(String::from)));
        if songs.len() < PAGE {
            break;
        }
    }
    let ids = Arc::new(ids);
    c.seen.lock().unwrap().insert(user(h).to_string(), (Instant::now(), ids.clone()));
    Ok(ids)
}

/// The login checked, then the songs it lists; else the answer to give.
async fn seen_by(c: &Ctx, h: &HeaderMap) -> Result<Seen, StatusCode> {
    let refuse = |e: Can| match e {
        Can::See => StatusCode::INTERNAL_SERVER_ERROR,
        Can::NotFound | Can::Denied => StatusCode::UNAUTHORIZED,
        Can::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    match ask(c, "ping", None, h).await {
        Can::See => visible(c, h).await.map_err(refuse),
        e => Err(refuse(e)),
    }
}

async fn waveform(State(c): State<Ctx>, Path(id): Path<String>, RawQuery(q): RawQuery, h: HeaderMap) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    if !safe_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match can_see(&c, &id, &h).await {
        Can::See => {}
        Can::NotFound => return StatusCode::NOT_FOUND.into_response(),
        Can::Denied => return StatusCode::UNAUTHORIZED.into_response(),
        Can::Unavailable => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
    let file = store.lock().unwrap().read(&id);
    // `?v=2`: with the colours and cutoff; else the levels only, as the clients from before them read it
    let colours = q.as_deref() == Some("v=2");
    match file.as_deref().and_then(body_of).map(|b| if colours { b } else { levels_body(b) }) {
        Some(b) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "private, max-age=86400")],
            b.to_vec(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// What a song has to give, as the texts the answers carry: its sound's and its gain's JSON ("": none), and the hash of
/// its waveform body (None: no waveform).
fn texts(st: &mut Store, id: &str, colours: bool) -> (Option<String>, String, String) {
    let sound = heard(st, id).map(|s| sound_json(&s).to_string()).unwrap_or_default();
    let gain = st.gains(id).map(|g| gain_json(g).to_string()).unwrap_or_default();
    (st.wave_hash(id, colours), sound, gain)
}

async fn manifest(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ask) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    let seen = match seen_by(&c, &h).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };
    let mut ids: Vec<&String> = seen.iter().collect();
    ids.sort(); // the same songs, the same answer, the same etag
    let colours = ask["v"].as_u64() == Some(2); // the waveforms with their colours, as `/waveform/{id}?v=2`
    let mut songs = serde_json::Map::new();
    for id in ids {
        let (wave, sound, gain) = texts(&mut store.lock().unwrap(), id, colours); // one song at a time, as /library does
        if wave.is_some() || !sound.is_empty() || !gain.is_empty() {
            songs.insert(id.clone(), Value::String(entry_hash(wave.as_deref().unwrap_or_default(), &sound, &gain)));
        }
    }
    let data = Value::Object(songs).to_string();
    let etag = super::store::hash(data.as_bytes());
    // `v` says the colours were taken: the package may then be asked for with them (an older relay says nothing)
    let v = if colours { ",\"v\":2" } else { "" };
    if ask["etag"].as_str() == Some(etag.as_str()) {
        return json_answer(format!("{{\"etag\":\"{etag}\"{v}}}"));
    }
    json_answer(format!("{{\"etag\":\"{etag}\"{v},\"songs\":{data}}}"))
}

/// A song's name in the manifest: the hash of its waveform's hash ("" without one), its sound's and its gain's text.
/// The apps work it out from what they got, so it says everything came whole.
pub fn entry_hash(wave_hash: &str, sound: &str, gain: &str) -> String {
    super::store::hash(format!("{wave_hash}\n{sound}\n{gain}").as_bytes())
}

/// The most songs one `/package` answer holds (about 8 MB before compression).
const MAX_PACKAGE: usize = 1000;

async fn package(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    // the ids, or `{"v":2,"ids":[…]}` for the waveforms with their colours (as the manifest's `v`)
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Ask {
        Ids(Vec<String>),
        V { v: u8, ids: Vec<String> },
    }
    let (ids, colours) = match serde_json::from_slice::<Ask>(&body) {
        Ok(Ask::Ids(ids)) => (ids, false),
        Ok(Ask::V { v, ids }) => (ids, v == 2),
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    if ids.len() > MAX_PACKAGE {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let seen = match seen_by(&c, &h).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };
    let mut out = Vec::new();
    for id in ids.iter().filter(|id| safe_id(id) && id.len() <= 255 && seen.contains(*id)) {
        // one at a time: the scanner and other users get in between
        let (wave, sound, gain) = {
            let mut st = store.lock().unwrap();
            let (_, sound, gain) = texts(&mut st, id, colours);
            (st.read(id), sound, gain)
        };
        let wave = wave.as_deref().and_then(body_of).map(|b| if colours { b } else { levels_body(b) }).unwrap_or_default();
        if !wave.is_empty() || !sound.is_empty() || !gain.is_empty() {
            pack(&mut out, id, wave, &sound, &gain);
        }
    }
    seal(&mut out);
    ([(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "private, no-store")], out).into_response()
}

/// One song of a `/package` answer: `id length` u8, the id, then the waveform body, the sound's text and the gain's text,
/// each with its length as u32 LE (empty: the song has none).
fn pack(out: &mut Vec<u8>, id: &str, wave: &[u8], sound: &str, gain: &str) {
    out.push(id.len() as u8);
    out.extend_from_slice(id.as_bytes());
    for part in [wave, sound.as_bytes(), gain.as_bytes()] {
        out.extend_from_slice(&(part.len() as u32).to_le_bytes());
        out.extend_from_slice(part);
    }
}

/// The package's end: the SHA-256 of all of it, so a cut or damaged answer is told from a whole one.
fn seal(out: &mut Vec<u8>) {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(&*out);
    out.extend_from_slice(&digest);
}

/// The most ids one request may ask for; with ids up to ~160 characters they fit the 8 MiB body cap.
const MAX_IDS: usize = 50_000;

async fn sounds(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ids) = serde_json::from_slice::<Vec<String>>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    if ids.len() > MAX_IDS {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let seen = match seen_by(&c, &h).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };
    // Copied out so the store is not held while the answer is built.
    let found: Vec<(String, Sound)> = {
        let st = store.lock().unwrap();
        ids.into_iter().filter(|id| seen.contains(id)).filter_map(|id| heard(&st, &id).map(|s| (id, s))).collect()
    };
    let out: serde_json::Map<String, Value> = found.into_iter().map(|(id, s)| (id, sound_json(&s))).collect();
    json_answer(Value::Object(out).to_string())
}

/// A song's sound if there is something to hear in it (energy < 0: none).
fn heard(st: &Store, id: &str) -> Option<Sound> {
    st.sound(id).filter(|s| s.energy >= 0.0)
}

fn sound_json(s: &Sound) -> Value {
    let r = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    serde_json::json!([r(s.bpm), s.key, r(s.energy), r(s.intro), r(s.outro), r(s.steady), s.print.map(r)])
}

fn gain_json((own, album): (f32, Option<f32>)) -> Value {
    let r = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    serde_json::json!([r(own), album.map(r)])
}

fn json_answer(body: String) -> Response {
    ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "private, no-store")], body).into_response()
}

async fn gains(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ids) = serde_json::from_slice::<Vec<String>>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    if ids.len() > MAX_IDS {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let seen = match seen_by(&c, &h).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };
    let found: Vec<(String, (f32, Option<f32>))> = {
        let mut st = store.lock().unwrap();
        ids.into_iter().filter(|id| seen.contains(id)).filter_map(|id| st.gains(&id).map(|g| (id, g))).collect()
    };
    let out: serde_json::Map<String, Value> = found.into_iter().map(|(id, g)| (id, gain_json(g))).collect();
    json_answer(Value::Object(out).to_string())
}

async fn library(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ask) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    let seen = match seen_by(&c, &h).await {
        Ok(s) => s,
        Err(code) => return code.into_response(),
    };
    let mut ids: Vec<&String> = seen.iter().collect();
    ids.sort(); // the same songs, the same answer, the same etag
    let (mut sounds, mut gains) = (serde_json::Map::new(), serde_json::Map::new());
    for id in ids {
        // the store taken one song at a time (at most one album's gain read from disk): waveforms, other users and the
        // scanner get in between
        let (s, g) = {
            let mut st = store.lock().unwrap();
            (heard(&st, id), st.gains(id))
        };
        if let Some(s) = s {
            sounds.insert(id.clone(), sound_json(&s));
        }
        if let Some(g) = g {
            gains.insert(id.clone(), gain_json(g));
        }
    }
    let data = serde_json::json!({"sounds": sounds, "gains": gains}).to_string();
    let etag = {
        use std::hash::{Hash, Hasher};
        let mut hs = std::hash::DefaultHasher::new(); // fixed keys: the same in every run of this build
        data.hash(&mut hs);
        format!("{:016x}", hs.finish())
    };
    if ask["etag"].as_str() == Some(etag.as_str()) {
        return json_answer(serde_json::json!({"etag": etag}).to_string());
    }
    // the data's text as it is, the etag before it: no second pass over a megabyte
    json_answer(format!("{{\"etag\":\"{etag}\",{}", &data[1..]))
}

#[cfg(test)]
mod tests {
    use super::{entry_hash, pack, seal};

    #[test]
    fn pack_is_id_then_three_parts_with_their_lengths() {
        let mut out = vec![];
        pack(&mut out, "ab", &[7, 8, 9], "[1]", "");
        assert_eq!(out, [2, b'a', b'b', 3, 0, 0, 0, 7, 8, 9, 3, 0, 0, 0, b'[', b'1', b']', 0, 0, 0, 0]);
    }

    #[test]
    fn seal_ends_with_the_sha256_of_all_before() {
        use sha2::{Digest, Sha256};
        let mut out = vec![1, 2, 3];
        seal(&mut out);
        assert_eq!((&out[..3], &out[3..]), (&[1u8, 2, 3][..], Sha256::digest([1, 2, 3]).as_slice()));
    }

    /// The apps work this out again from what they got: the same value is in their tests.
    #[test]
    fn entry_hash_is_fixed() {
        assert_eq!(entry_hash("0011223344556677", "[120.5,8]", "[-6.5,null]"), "65d63329a1868120");
    }
}
