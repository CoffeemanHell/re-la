//! `GET /waveform/{id}`: a made song's levels for a logged-in client that can see the song.
//! `POST /sounds` (a JSON array of song ids): the sounds of those songs, for a logged-in client. Only ids the client
//! sends: it knows them from its own library walk, so nobody learns of songs they could not list.
//! `POST /gains` (a JSON array of song ids, the same way): {id: [own gain, album gain or null]} in dB, for loudness
//! normalization.
use super::sound::Sound;
use super::{Store, body, safe_id};
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::Value;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Ctx {
    store: Option<Arc<Mutex<Store>>>,
    http: reqwest::Client,
    navidrome: String,
}

/// `store` None: waveforms are off and every request is a 404.
pub fn router(store: Option<Arc<Mutex<Store>>>, http: reqwest::Client, navidrome: String) -> Router {
    Router::new()
        .route("/waveform/{id}", get(waveform))
        .route("/sounds", post(sounds).layer(axum::extract::DefaultBodyLimit::max(8 << 20))) // MAX_IDS ids
        .route("/gains", post(gains).layer(axum::extract::DefaultBodyLimit::max(8 << 20)))
        .with_state(Ctx { store, http, navidrome })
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
    let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let (u, t, s) = (get("x-subsonic-user"), get("x-subsonic-token"), get("x-subsonic-salt"));
    if u.is_empty() || t.is_empty() || s.is_empty() {
        return Can::Denied;
    }
    let mut q = vec![("u", u), ("t", t), ("s", s), ("v", "1.16.1"), ("c", "re-with"), ("f", "json")];
    q.extend(id.map(|id| ("id", id)));
    let Ok(url) = reqwest::Url::parse_with_params(&format!("{}/rest/{method}", c.navidrome.trim_end_matches('/')), &q) else {
        return Can::Unavailable;
    };
    let Ok(resp) = c.http.get(url).send().await else { return Can::Unavailable };
    let Ok(b) = resp.bytes().await else { return Can::Unavailable };
    let Ok(v) = serde_json::from_slice::<Value>(&b) else { return Can::Unavailable };
    let r = &v["subsonic-response"];
    match (r["status"].as_str(), r["error"]["code"].as_u64()) {
        (Some("ok"), _) => Can::See,
        (Some("failed"), Some(70)) => Can::NotFound,
        (Some("failed"), _) => Can::Denied,
        _ => Can::Unavailable,
    }
}

async fn waveform(State(c): State<Ctx>, Path(id): Path<String>, h: HeaderMap) -> Response {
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
    match file.as_deref().and_then(body) {
        Some(b) => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CACHE_CONTROL, "private, max-age=86400")],
            b.to_vec(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The most ids one request may ask for; with ids up to ~160 characters they fit the 8 MiB body cap.
const MAX_IDS: usize = 50_000;

async fn sounds(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ids) = serde_json::from_slice::<Vec<String>>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    if ids.len() > MAX_IDS {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    match ask(&c, "ping", None, &h).await {
        Can::See => {}
        Can::NotFound | Can::Denied => return StatusCode::UNAUTHORIZED.into_response(),
        Can::Unavailable => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
    // energy < 0: nothing to hear in it. Copied out so the store is not held while the answer is built.
    let found: Vec<(String, Sound)> = {
        let st = store.lock().unwrap();
        ids.into_iter().filter_map(|id| st.sound(&id).filter(|s| s.energy >= 0.0).map(|s| (id, s))).collect()
    };
    let r = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    let out: serde_json::Map<String, Value> =
        found.into_iter().map(|(id, s)| (id, serde_json::json!([r(s.bpm), s.key, r(s.energy), r(s.intro), r(s.outro), r(s.steady), s.print.map(r)]))).collect();
    ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "private, no-store")], Value::Object(out).to_string()).into_response()
}

async fn gains(State(c): State<Ctx>, h: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(store) = &c.store else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(ids) = serde_json::from_slice::<Vec<String>>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    if ids.len() > MAX_IDS {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    match ask(&c, "ping", None, &h).await {
        Can::See => {}
        Can::NotFound | Can::Denied => return StatusCode::UNAUTHORIZED.into_response(),
        Can::Unavailable => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
    let found: Vec<(String, (f32, Option<f32>))> = {
        let mut st = store.lock().unwrap();
        ids.into_iter().filter_map(|id| st.gains(&id).map(|g| (id, g))).collect()
    };
    let r = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
    let out: serde_json::Map<String, Value> = found.into_iter().map(|(id, (own, album))| (id, serde_json::json!([r(own), album.map(r)]))).collect();
    ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "private, no-store")], Value::Object(out).to_string()).into_response()
}
