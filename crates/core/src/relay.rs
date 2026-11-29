//! What the relay (re-with) serves over HTTP besides the WebSocket.
use crate::subsonic::Login;
use crate::sync::relay_url;
use serde_json::Value;

/// `<relay>/<path…>` over HTTP(S): the relay's WebSocket address (own or the user's override) with its scheme swapped.
/// None for plain http under an https server: the login goes along and must not travel weaker than to the server.
pub fn url(server: &str, override_url: &str, path: &[&str]) -> Option<url::Url> {
    let mut u = url::Url::parse(&relay_url(server, override_url)).ok()?;
    let scheme = if u.scheme() == "ws" { "http" } else { "https" };
    if scheme == "http" && server.trim_start().to_ascii_lowercase().starts_with("https:") {
        return None;
    }
    u.set_scheme(scheme).ok()?;
    u.path_segments_mut().ok()?.pop_if_empty().extend(path);
    Some(u)
}

/// The body of a 2xx answer. The login goes in headers, so it is in no URL (nor in a proxy's access log).
pub async fn get(http: &reqwest::Client, url: url::Url, login: &Login) -> Option<Vec<u8>> {
    let r = http
        .get(url)
        .header("X-Subsonic-User", &login.user)
        .header("X-Subsonic-Token", &login.token)
        .header("X-Subsonic-Salt", &login.salt)
        .send()
        .await
        .ok()?;
    r.status().is_success().then_some(())?;
    Some(r.bytes().await.ok()?.into())
}

/// The body of a 2xx answer to a POST of `body` (JSON), the login in headers.
pub async fn post(http: &reqwest::Client, url: url::Url, login: &Login, body: Vec<u8>) -> Option<Vec<u8>> {
    let r = http
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Subsonic-User", &login.user)
        .header("X-Subsonic-Token", &login.token)
        .header("X-Subsonic-Salt", &login.salt)
        .body(body)
        .send()
        .await
        .ok()?;
    r.status().is_success().then_some(())?;
    Some(r.bytes().await.ok()?.into())
}

/// re-with's sounds (`POST /sounds`): {id: [bpm, camelot, energy, intro, outro, steady, [print…]]} (an older re-with:
/// the first five); entries that do not read so are left out.
pub fn sounds(body: &[u8]) -> Vec<(String, crate::dj::index::Sound)> {
    let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(body) else { return vec![] };
    sounds_in(m)
}

fn sounds_in(m: serde_json::Map<String, Value>) -> Vec<(String, crate::dj::index::Sound)> {
    let one = |v: &Value| {
        let n = |i: usize| v.get(i)?.as_f64().filter(|x| (*x as f32).is_finite());
        Some(crate::dj::index::Sound {
            bpm: n(0)? as f32,
            key: n(1)?.clamp(0.0, 24.0) as u8,
            energy: n(2)?.clamp(0.0, 1.0) as f32,
            intro: n(3)?.clamp(0.0, 1.0) as f32,
            outro: n(4)?.clamp(0.0, 1.0) as f32,
            steady: n(5).map_or(1.0, |x| x.clamp(0.0, 1.0) as f32),
            print: v.get(6).and_then(|p| {
                let p = p.as_array().filter(|p| p.len() == crate::dj::index::PRINT)?;
                let mut out = [0f32; crate::dj::index::PRINT];
                for (o, x) in out.iter_mut().zip(p) {
                    *o = x.as_f64().map(|x| x as f32).filter(|x| x.is_finite())?;
                }
                Some(out)
            }),
        })
    };
    m.into_iter().filter_map(|(id, v)| Some((id, one(&v)?))).collect()
}

/// re-with's loudness gains (`POST /gains`): {id: [own dB, album dB or null]}; entries that do not read so are left
/// out. A gain is kept within ±60 dB: re-with's reach +52 (a song at its -70 LUFS gate), less its peak headroom.
pub fn gains(body: &[u8]) -> Vec<(String, (f32, Option<f32>))> {
    let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(body) else { return vec![] };
    gains_in(m)
}

fn gains_in(m: serde_json::Map<String, Value>) -> Vec<(String, (f32, Option<f32>))> {
    let db = |v: Option<&Value>| v?.as_f64().filter(|x| x.is_finite()).map(|x| x.clamp(-60.0, 60.0) as f32);
    m.into_iter().filter_map(|(id, v)| Some((id, (db(v.get(0))?, db(v.get(1)))))).collect()
}

/// re-with's whole library for this login (`POST /library`): its etag, and the sounds and gains unless they are the
/// same as at the etag that was sent. None: not such an answer (an older re-with has no /library).
pub type Sounds = Vec<(String, crate::dj::index::Sound)>;
pub type Gains = Vec<(String, (f32, Option<f32>))>;

pub struct Library {
    pub etag: String,
    pub data: Option<(Sounds, Gains)>,
}

pub fn library(body: &[u8]) -> Option<Library> {
    let Ok(Value::Object(mut m)) = serde_json::from_slice::<Value>(body) else { return None };
    let etag = m.get("etag")?.as_str()?.to_string();
    let data = match (m.remove("sounds"), m.remove("gains")) {
        (Some(Value::Object(s)), Some(Value::Object(g))) => Some((sounds_in(s), gains_in(g))),
        (None, None) => None,
        _ => return None, // half of it, or not objects: not an answer to keep the etag of
    };
    Some(Library { etag, data })
}

/// The relay's list of Navidrome's transcoding profiles as ["opus-320"], of those a phone plays and a bitrate makes
/// smaller; None when that is no such list (an older relay, or none: Navidrome's web page).
pub fn transcodings(body: &[u8]) -> Option<Vec<String>> {
    let list: Vec<Value> = serde_json::from_slice(body).ok()?;
    let one = |t: &Value| {
        let (f, k) = (t["format"].as_str()?, t["kbps"].as_i64().filter(|k| *k > 0)?);
        crate::subsonic::TRANSCODES.contains(&f).then(|| format!("{f}-{k}"))
    };
    Some(list.iter().filter_map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_cases() {
        let u = |s: &str, o: &str| url(s, o, &["waveform", "abc"]).map(|u| u.to_string());
        assert_eq!(u("https://m.example.com", "").as_deref(), Some("https://m.example.com/re-with/waveform/abc"));
        assert_eq!(u("http://10.0.0.2:4533/", "").as_deref(), Some("http://10.0.0.2:4533/re-with/waveform/abc"));
        assert_eq!(u("https://x", "wss://relay.example/").as_deref(), Some("https://relay.example/waveform/abc"));
        assert_eq!(u("https://x/music", "").as_deref(), Some("https://x/music/re-with/waveform/abc"));
        assert_eq!(url("https://x", "", &["waveform", "a/b"]).map(|u| u.path().to_string()).as_deref(), Some("/re-with/waveform/a%2Fb"));
        assert_eq!(u("not a url", ""), None);
        assert_eq!(u("https://m.example.com", "ws://10.0.0.2:4534"), None, "never weaker than the server");
        assert_eq!(u("http://10.0.0.2:4533", "ws://10.0.0.2:4534").as_deref(), Some("http://10.0.0.2:4534/waveform/abc"));
    }

    #[test]
    fn sounds_cases() {
        let s = sounds(br#"{"a":[120.5,20,0.6,0.3,0.7],"b":[1,2],"c":"x","d":[90,99,2,0,0]}"#);
        assert_eq!(s.len(), 2);
        let a = s.iter().find(|(id, _)| id == "a").unwrap().1;
        assert_eq!((a.bpm, a.key, a.energy, a.intro, a.outro), (120.5, 20, 0.6, 0.3, 0.7));
        let d = s.iter().find(|(id, _)| id == "d").unwrap().1;
        assert_eq!((d.key, d.energy), (24, 1.0), "out of range: clamped");
        assert_eq!((a.steady, a.print), (1.0, None), "an older re-with");
        let print: Vec<f32> = (0..crate::dj::index::PRINT).map(|i| i as f32 / 4.0).collect();
        let body = serde_json::json!({"n": [100, 8, 0.5, 0.5, 0.5, 0.25, print], "short": [100, 8, 0.5, 0.5, 0.5, 0.25, [1, 2]]});
        let s = sounds(body.to_string().as_bytes());
        let n = s.iter().find(|(id, _)| id == "n").unwrap().1;
        assert_eq!((n.steady, n.print.map(|p| p[3])), (0.25, Some(0.75)));
        assert_eq!(s.iter().find(|(id, _)| id == "short").unwrap().1.print, None, "a print of another length: none");
        assert!(sounds(b"<html>").is_empty());
    }

    #[test]
    fn gains_cases() {
        let mut g = gains(br#"{"a":[-6.5,-4.25],"b":[3,null],"c":["x"],"d":[99,-99],"f":[32,null],"e":5}"#);
        g.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(g, [("a".into(), (-6.5, Some(-4.25))), ("b".into(), (3.0, None)), ("d".into(), (60.0, Some(-60.0))), ("f".into(), (32.0, None))]);
        assert!(gains(b"<html>").is_empty());
    }

    #[test]
    fn library_cases() {
        let l = library(br#"{"etag":"ab","gains":{"a":[-1,null]},"sounds":{"a":[120,8,0.5,0.1,0.9]}}"#).unwrap();
        let (s, g) = l.data.unwrap();
        assert_eq!((l.etag.as_str(), s.len(), g), ("ab", 1, vec![("a".into(), (-1.0, None))]));
        let same = library(br#"{"etag":"ab"}"#).unwrap();
        assert!(same.etag == "ab" && same.data.is_none());
        assert!(library(b"{}").is_none() && library(b"<html>").is_none());
        assert!(library(br#"{"etag":"ab","sounds":{},"gains":[]}"#).is_none() && library(br#"{"etag":"ab","sounds":{}}"#).is_none());
    }

    #[test]
    fn transcodings_cases() {
        let t = |s: &str| transcodings(s.as_bytes());
        assert_eq!(t(r#"[{"format":"opus","kbps":320}]"#), Some(vec!["opus-320".into()]));
        // flac has no bitrate; wma is not for a phone; a bad entry is skipped
        assert_eq!(t(r#"[{"format":"flac","kbps":0},{"format":"wma","kbps":128},{"format":"mp3"},7,{"format":"mp3","kbps":192}]"#), Some(vec!["mp3-192".into()]));
        assert_eq!(t("[]"), Some(vec![]), "the server has none");
        assert_eq!(t("<!doctype html>"), None);
        assert_eq!(t("{}"), None);
    }
}
