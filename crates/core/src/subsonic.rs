//! The Navidrome (Subsonic API) client: token login and calls.
use crate::queue::{NO_SERVER, NOT_SUBSONIC, encode_query, failure_text, login_error, normalize_server};
use md5::{Digest, Md5};
use serde_json::{Map, Value, json};
use std::time::Duration;

/// A login: the password itself is never kept, only md5(password + salt) with a fresh random salt (token auth).
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    pub server: String,
    pub user: String,
    pub salt: String,
    pub token: String,
}

impl Login {
    /// Err: the status text for an unusable address.
    pub fn from_password(server: &str, user: &str, password: &str) -> Result<Login, String> {
        let server = normalize_server(server);
        if server.is_empty() {
            return Err(crate::i18n::tr("Sunucu adresi geçersiz.", "Invalid server address.").into());
        }
        let salt = format!("{:x}", fastrand::u64(..));
        let token = Md5::digest(format!("{password}{salt}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        Ok(Login { server, user: user.trim().into(), salt, token })
    }
}

/// Why a call failed. `code`: the Subsonic error code, else NO_SERVER (no answer, HTTP 5xx) or NOT_SUBSONIC.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub code: i64,
    pub message: String,
    pub http: u16,
    pub net_error: String,
}

impl Failure {
    /// "<method>: <why>" for the status line; never the token or salt (pass them in `secrets`).
    pub fn status_text(&self, method: &str, secrets: &[&str]) -> String {
        format!("{method}: {}", failure_text(&self.message, self.http, &self.net_error, secrets))
    }
    /// What the login form says.
    pub fn login_text(&self) -> String {
        login_error(self.code, &self.message)
    }
}

/// A call's URL for this login (also without a token: the cover cache keys on the URL without the login); None when
/// the server address is unusable.
pub fn subsonic_url(l: &Login, method: &str, params: &[(String, String)]) -> Option<url::Url> {
    let mut q = params.to_vec();
    for (k, v) in [("u", &l.user), ("t", &l.token), ("s", &l.salt)] {
        q.push((k.into(), v.clone()));
    }
    for (k, v) in [("v", "1.16.1"), ("c", "re-la"), ("f", "json")] {
        q.push((k.into(), v.into()));
    }
    url::Url::parse(&format!("{}/rest/{method}?{}", l.server, encode_query(&q))).ok()
}

/// Bytes of query a call may have and still be a GET.
const LONG_QUERY: usize = 4000;

/// The transcodes a phone plays and a bitrate makes smaller.
pub const TRANSCODES: [&str; 4] = ["opus", "mp3", "aac", "ogg"];

pub struct Subsonic {
    login: Login,
    http: reqwest::Client,
}

impl Subsonic {
    pub fn new(login: Login) -> Subsonic {
        let http = crate::http_client().timeout(Duration::from_secs(30)).build().expect("http client");
        Subsonic { login, http }
    }

    pub fn login(&self) -> &Login {
        &self.login
    }

    /// <server>/rest/<method>?<params>&u=&t=&s=&v=1.16.1&c=re-la&f=json
    pub fn url(&self, method: &str, params: &[(String, String)]) -> url::Url {
        subsonic_url(&self.login, method, params).expect("server checked at login")
    }

    /// The HTTP client the calls go through (30 s per call).
    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// The `subsonic-response` object when its status is "ok". A long call (a queue's ids) goes as a form body
    /// (OpenSubsonic formPost): a proxy may refuse a request line over 8 KB. Where a form does not get through (a server
    /// that reads only the query, a proxy that refuses a POST or whose redirect drops its body) it goes as a short one.
    pub async fn call(&self, method: &str, params: &[(String, String)]) -> Result<Value, Failure> {
        let url = self.url(method, params);
        let query = url.query().unwrap_or("").to_string();
        if query.len() > LONG_QUERY {
            let mut bare = url.clone();
            bare.set_query(None);
            let form = self.http.post(bare).header("Content-Type", "application/x-www-form-urlencoded").body(query);
            match self.answer(form).await {
                // 10: a parameter is missing. The login did not arrive, so nothing was done and a write is not done twice
                Err(f) if f.code == 10 || (f.code == NOT_SUBSONIC && (400..500).contains(&f.http)) => {}
                r => return r,
            }
        }
        self.answer(self.http.get(url)).await
    }

    /// The formats this server transcodes to. The Subsonic API has no list, so each is asked for (OpenSubsonic
    /// getTranscodeDecision, for any one song); none on a server without it. Navidrome also says yes to its built-in
    /// formats that have no profile: the relay knows better (relay::transcodings).
    pub async fn transcode_formats(&self) -> Vec<String> {
        let one = self.call("getRandomSongs", &[("size".into(), "1".into())]).await.unwrap_or_default();
        let Some(id) = one["randomSongs"]["song"][0]["id"].as_str() else { return vec![] };
        let url = self.url("getTranscodeDecision", &[("mediaId".into(), id.into()), ("mediaType".into(), "song".into())]);
        let mut out = vec![];
        for f in TRANSCODES {
            let body = json!({"name": "re-la", "transcodingProfiles": [{"container": f, "audioCodec": f, "protocol": "http"}]});
            match self.answer(self.http.post(url.clone()).json(&body)).await {
                Ok(r) if r["transcodeDecision"]["canTranscode"] == true => out.push(f.into()),
                Ok(_) => {}
                Err(_) => break, // no such call here
            }
        }
        out
    }

    /// A song's own cover as Navidrome's signed link for that picture alone, 1200 px. Navidrome gives one only on the page
    /// of a share, so the song is shared for that moment (`until`, ms: Navidrome ends the share itself if the delete does
    /// not get through); the link does not need the share. None on a server without shares.
    pub async fn song_cover(&self, id: &str, until: i64) -> Option<String> {
        let r = self.call("createShare", &[("id".into(), id.into()), ("expires".into(), until.to_string())]).await.ok()?;
        let share = match &r["shares"]["share"] {
            Value::Array(a) => a.first()?["id"].as_str()?,
            one => one["id"].as_str()?,
        };
        let page = async {
            let mut u = url::Url::parse(&self.login.server).ok()?;
            u.path_segments_mut().ok()?.pop_if_empty().extend(["share", share]);
            self.http.get(u).send().await.ok()?.error_for_status().ok()?.text().await.ok()
        }
        .await;
        let _ = self.call("deleteShare", &[("id".into(), share.into())]).await;
        let page = page?;
        let (_, link) = page.split_once("property=\"og:image\" content=\"")?;
        let mut link = url::Url::parse(link.split_once('"')?.0).ok()?;
        link.path().contains("/share/img/").then(|| link.set_query(Some("size=1200")))?;
        Some(link.into())
    }

    async fn answer(&self, req: reqwest::RequestBuilder) -> Result<Value, Failure> {
        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => return Err(Failure { code: NO_SERVER, message: String::new(), http: 0, net_error: e.to_string() }),
        };
        let http = resp.status().as_u16();
        let reason = resp.status().canonical_reason().unwrap_or("").to_string();
        let body = resp.bytes().await.unwrap_or_default();
        let r = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| v.get("subsonic-response").cloned())
            .filter(Value::is_object)
            .unwrap_or_else(|| Value::Object(Map::new()));
        if r["status"] == "ok" {
            return Ok(r);
        }
        let empty = r.as_object().is_none_or(Map::is_empty);
        let code = if !empty {
            r["error"]["code"].as_i64().unwrap_or(0)
        } else if http == 0 || http >= 500 {
            NO_SERVER
        } else {
            NOT_SUBSONIC
        };
        let message = r["error"]["message"].as_str().unwrap_or("").to_string();
        Err(Failure { code, message, http, net_error: if http >= 400 { reason } else { String::new() } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// song_cover against a server whose share page is `page` (None: 404), and the paths it was asked for.
    async fn song_cover(page: Option<&'static str>) -> (Option<String>, Vec<String>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}/music", l.local_addr().unwrap());
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let log = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let (mut req, mut b) = (vec![], [0; 2048]);
                while !req.ends_with(b"\r\n\r\n") {
                    let n = s.read(&mut b).await.unwrap();
                    req.extend_from_slice(&b[..n]);
                }
                let path = String::from_utf8_lossy(&req).split(' ').nth(1).unwrap().split("&u=").next().unwrap().to_string();
                let body = match path.split('?').next().unwrap() {
                    "/music/rest/createShare" => Some(r#"{"subsonic-response":{"status":"ok","shares":{"share":[{"id":"sh1"}]}}}"#),
                    "/music/rest/deleteShare" => Some(r#"{"subsonic-response":{"status":"ok"}}"#),
                    _ => page,
                };
                log.lock().unwrap().push(path);
                let (code, body) = body.map_or(("404 Not Found", ""), |b| ("200 OK", b));
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        let c = Subsonic::new(Login { server, user: "ana".into(), salt: "s4lt".into(), token: "t0ken".into() });
        let link = c.song_cover("s1", 5000).await;
        let asked = asked.lock().unwrap().clone();
        (link, asked)
    }

    #[tokio::test]
    async fn a_songs_cover_comes_from_a_share_that_is_gone_after() {
        let calls = ["/music/rest/createShare?id=s1&expires=5000", "/music/share/sh1", "/music/rest/deleteShare?id=sh1"];
        let page = r#"<meta property="og:url" content="x"><meta property="og:image" content="https://m.example.com/share/img/eyJ.a-b_c?size=300&amp;square=true">"#;
        let (link, asked) = song_cover(Some(page)).await;
        assert_eq!(link.as_deref(), Some("https://m.example.com/share/img/eyJ.a-b_c?size=1200"));
        assert_eq!(asked, calls);
        for none in [Some(r#"<meta property="og:image" content="">"#), Some("<html>"), None] {
            assert_eq!(song_cover(none).await, (None, calls.map(String::from).to_vec()), "{none:?}: the share goes too");
        }
    }
}
