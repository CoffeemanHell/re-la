//! re-la's core, shared by the desktop app (cxx-qt) and Android (UniFFI): no Qt, no Android in here.
#![forbid(unsafe_code)]
pub mod covers;
pub mod dj;
mod disk;
pub mod i18n;
pub mod ini;
pub mod lyrics;
pub mod player;
pub mod queue;
pub mod relay;
pub mod settings;
pub mod songs;
pub mod subsonic;
pub mod subwave;
pub mod sync;
pub mod update;
pub mod waveform;

/// What every HTTP client here starts from. With HTTP/2 all calls to a server share one connection: one that went
/// silent (another network, a proxy that forgot it) would fail them all, again and again. While calls wait, it is asked
/// for a sign of life, and after 15 s of silence replaced (the patience the downloads have too).
/// The login rides in every call (query or headers), so a redirect is followed only on the same host (http may become
/// https), and no Referer carries a previous URL along.
fn http_client() -> reqwest::ClientBuilder {
    let s = std::time::Duration::from_secs;
    let same_host = reqwest::redirect::Policy::custom(|a| {
        let first = &a.previous()[0];
        let ok = a.previous().len() < 10
            && a.url().host_str() == first.host_str()
            && (a.url().scheme() == first.scheme() || a.url().scheme() == "https");
        if ok { a.follow() } else { a.stop() }
    });
    reqwest::Client::builder()
        .http2_keep_alive_interval(s(5))
        .http2_keep_alive_timeout(s(10))
        .redirect(same_host)
        .referer(false)
}
