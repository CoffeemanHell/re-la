//! The Subsonic client against a fake server (axum): token auth, failures, the QML guards.
use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use rela_core::queue::{NO_SERVER, NOT_SUBSONIC};
use rela_core::subsonic::{Login, Subsonic};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<(String, String)>>>; // (method, raw query)

async fn handle(State(log): State<Log>, Path(method): Path<String>, RawQuery(q): RawQuery, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let kind = headers.get("content-type").map(|v| v.to_str().unwrap().to_string());
    if method == "savePlayQueue" {
        // as behind nginx: a request line over 8 KB is refused; Navidrome reads a form body like the query (formPost)
        let q = q.unwrap_or_default();
        if q.len() > 8000 {
            return (StatusCode::URI_TOO_LONG, "414").into_response();
        }
        let all = [q, String::from_utf8(body.to_vec()).unwrap()].concat();
        if !all.contains("u=") {
            return no_login();
        }
        log.lock().unwrap().push((method, format!("{} {all}", kind.unwrap_or_default())));
        return axum::Json(json!({"subsonic-response": {"status": "ok"}})).into_response();
    }
    log.lock().unwrap().push((method.clone(), q.unwrap_or_default()));
    let ok = |extra: Value| {
        let mut r = json!({"status": "ok", "version": "1.16.1"});
        r.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        axum::Json(json!({"subsonic-response": r})).into_response()
    };
    match method.as_str() {
        "getRandomSongs" => ok(json!({"randomSongs": {"song": [{"id": "r1"}]}})),
        "getTranscodeDecision" => {
            let wanted: Value = serde_json::from_slice(&body).unwrap();
            let format = wanted["transcodingProfiles"][0]["audioCodec"].as_str().unwrap().to_string();
            ok(json!({"transcodeDecision": {"canDirectPlay": false, "canTranscode": format == "opus" || format == "mp3"}}))
        }
        "ping" | "updatePlaylist" => ok(json!({})),
        "getAlbum" => ok(json!({"album": {"id": "1", "name": "A"}})),
        "getInternetRadioStations" => ok(json!({"internetRadioStations": {"internetRadioStation": [
            {"id": "1", "name": "W", "streamUrl": "https://r.example.com/s?auth=pw"}]}})),
        "wrong" => axum::Json(json!({"subsonic-response": {"status": "failed", "error": {"code": 40, "message": "Wrong username or password"}}})).into_response(),
        "html" => (StatusCode::OK, "<html>not subsonic</html>").into_response(),
        "gateway" => (StatusCode::BAD_GATEWAY, "bad gateway").into_response(),
        _ => (StatusCode::NOT_FOUND, "<html>404</html>").into_response(),
    }
}

fn no_login() -> Response {
    axum::Json(json!({"subsonic-response": {"status": "failed", "error": {"code": 10, "message": "missing parameter: 'u'"}}})).into_response()
}

/// Servers and proxies a form does not get through: `noform` reads only the query, `nopost` refuses a POST, `moved` sends
/// every call on with a 302, which makes a POST a GET without its body (http to https, as a proxy does it).
async fn formless(State(log): State<Log>, Path((how, method)): Path<(String, String)>, m: Method, RawQuery(q): RawQuery) -> Response {
    let q = q.unwrap_or_default();
    match how.as_str() {
        "moved" => (StatusCode::FOUND, [("location", format!("/rest/{method}?{q}"))]).into_response(),
        "nopost" if m == Method::POST => StatusCode::METHOD_NOT_ALLOWED.into_response(),
        _ if !q.contains("u=") => no_login(),
        _ => {
            log.lock().unwrap().push((method, q));
            axum::Json(json!({"subsonic-response": {"status": "ok"}})).into_response()
        }
    }
}

async fn server() -> (String, Log) {
    let log: Log = Default::default();
    let app = Router::new()
        .route("/rest/{method}", axum::routing::any(handle))
        .route("/{how}/rest/{method}", axum::routing::any(formless))
        .with_state(log.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (format!("http://{addr}"), log)
}

fn params(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn md5_hex(s: &str) -> String {
    use md5::{Digest, Md5};
    Md5::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[tokio::test]
async fn url_has_token_auth() {
    let login = Login::from_password(" music.example.com/ ", " ali ", "secret").unwrap();
    assert_eq!(login.server, "https://music.example.com");
    assert_eq!(login.user, "ali");
    assert_eq!(login.token, md5_hex(&format!("secret{}", login.salt)));
    assert!(!login.salt.is_empty());
    let s = Subsonic::new(login.clone());
    let u = s.url("getAlbum", &[("id".into(), "1".into())]);
    assert!(u.as_str().starts_with("https://music.example.com/rest/getAlbum?id=1&"));
    let q: Vec<(String, String)> = u.query_pairs().map(|(k, v)| (k.into(), v.into())).collect();
    for (k, v) in [("u", "ali"), ("t", login.token.as_str()), ("s", login.salt.as_str()), ("v", "1.16.1"), ("c", "re-la"), ("f", "json")] {
        assert!(q.contains(&(k.into(), v.into())), "{k}");
    }
    assert!(!u.as_str().contains("secret") && !q.iter().any(|(k, _)| k == "p"));
    assert!(Login::from_password("ftp://x", "a", "b").is_err());
}

#[tokio::test]
async fn ok_reply_is_the_response_object() {
    let (url, _) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    let r = s.call("ping", &[]).await.unwrap();
    assert_eq!(r["version"], "1.16.1");
}

#[tokio::test]
async fn subsonic_error_code_and_message() {
    let (url, _) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    let f = s.call("wrong", &[]).await.unwrap_err();
    assert_eq!((f.code, f.message.as_str()), (40, "Wrong username or password"));
    assert_eq!(f.login_text(), "Kullanıcı adı ya da şifre yanlış.");
    assert_eq!(f.status_text("wrong", &[]), "wrong: Wrong username or password");
}

#[tokio::test]
async fn no_server_and_not_subsonic() {
    let (url, _) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    assert_eq!(s.call("html", &[]).await.unwrap_err().code, NOT_SUBSONIC);
    assert_eq!(s.call("nothing", &[]).await.unwrap_err().code, NOT_SUBSONIC); // 404 page
    let g = s.call("gateway", &[]).await.unwrap_err();
    assert_eq!((g.code, g.http), (NO_SERVER, 502));
    assert_eq!(g.status_text("gateway", &[]), "gateway: HTTP 502");
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let s = Subsonic::new(Login::from_password(&format!("http://{dead}"), "a", "b").unwrap());
    let d = s.call("ping", &[]).await.unwrap_err();
    assert_eq!((d.code, d.http), (NO_SERVER, 0));
    assert_eq!(d.login_text(), "Sunucuya ulaşılamıyor.");
}

#[tokio::test]
async fn errors_never_carry_secrets() {
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let login = Login::from_password(&format!("http://{dead}"), "a", "b").unwrap();
    let s = Subsonic::new(login.clone());
    let f = s.call("ping", &[]).await.unwrap_err();
    let text = f.status_text("ping", &[&login.token, &login.salt]);
    assert!(!text.contains(&login.token) && !text.contains(&login.salt), "{text}");
    assert!(text.starts_with("ping: "), "{text}");
    // the control: the raw error does quote the request URL, token and all; only the cleaned text may be shown
    assert!(f.net_error.contains(&login.token), "{}", f.net_error);
}

#[tokio::test]
async fn get_only_reads_set_only_writes() {
    let (url, log) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    assert!(s.get("savePlayQueue", &params(json!({}))).await.is_none());
    assert!(s.set("getAlbum", &params(json!({"id": "1"}))).await.is_none());
    assert!(log.lock().unwrap().is_empty(), "nothing guarded reaches the server");
    let a = s.get("getAlbum", &params(json!({"id": "1"}))).await.unwrap();
    assert_eq!(a["album"]["name"], "A");
    assert!(s.get("wrong", &params(json!({}))).await.is_none()); // a failure is None, as done(null) was
}

#[tokio::test]
async fn get_strips_station_stream_urls() {
    let (url, _) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    let r = s.get("getInternetRadioStations", &params(json!({}))).await.unwrap();
    let st = &r["internetRadioStations"]["internetRadioStation"][0];
    assert!(st.get("streamUrl").is_none() && st["originUrl"] == "https://r.example.com");
}

#[tokio::test]
async fn list_params_repeat() {
    let (url, log) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "a", "b").unwrap());
    s.set("updatePlaylist", &params(json!({"playlistId": "7", "songIdToAdd": ["a", "b"], "name": "R&B + Şarkı"}))).await.unwrap();
    let (_, q) = log.lock().unwrap().last().unwrap().clone();
    assert_eq!(q.matches("songIdToAdd=").count(), 2);
    assert!(q.contains("name=R%26B%20%2B%20%C5%9Eark%C4%B1"), "{q}");
}

#[tokio::test]
async fn a_long_call_goes_in_the_body() {
    let (url, log) = server().await;
    let s = Subsonic::new(Login::from_password(&url, "ana", &fastrand::u64(..).to_string()).unwrap()); // the fake server takes any
    let ids = |n: usize| (0..n).map(|i| ("id".to_string(), format!("{i:022}"))).collect::<Vec<_>>();
    s.call("savePlayQueue", &ids(3)).await.unwrap();
    s.call("savePlayQueue", &ids(1000)).await.unwrap();
    let log = log.lock().unwrap();
    assert!(log[0].1.starts_with(" id="), "a short one stays a GET: {}", log[0].1);
    let long = &log[1].1;
    assert!(long.starts_with("application/x-www-form-urlencoded id="), "{}", &long[..80]);
    assert_eq!(long.matches("id=").count(), 1000);
    assert!(long.contains("&u=ana&") && long.contains(&format!("&t={}&", s.login().token)) && long.ends_with("&f=json"));
}

#[tokio::test]
async fn a_long_call_goes_as_before_where_a_form_does_not_get_through() {
    let (url, log) = server().await;
    let ids: Vec<_> = (0..200).map(|i| ("id".to_string(), format!("{i:022}"))).collect();
    let login = |base: String| Subsonic::new(Login::from_password(&base, "ana", &fastrand::u64(..).to_string()).unwrap());
    for how in ["noform", "nopost", "moved"] {
        login(format!("{url}/{how}")).call("savePlayQueue", &ids).await.unwrap_or_else(|f| panic!("{how}: {f:?}"));
        assert_eq!(log.lock().unwrap().pop().unwrap().1.matches("id=").count(), 200, "{how}");
    }
    // any other answer stands: a write must not go twice
    assert_eq!(login(url).call("wrong", &ids).await.unwrap_err().code, 40);
    assert_eq!(log.lock().unwrap().iter().filter(|c| c.0 == "wrong").count(), 1);
}

#[tokio::test]
async fn only_the_formats_the_server_transcodes_to() {
    let (url, log) = server().await;
    let c = Subsonic::new(Login::from_password(&url, "ana", "pw").unwrap());
    assert_eq!(c.transcode_formats().await, ["opus", "mp3"]);
    let asked = log.lock().unwrap().iter().find(|(m, _)| m == "getTranscodeDecision").unwrap().1.clone();
    assert!(asked.starts_with("mediaId=r1&mediaType=song&"), "{asked}");
}
