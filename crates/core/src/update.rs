//! The portable Windows exe replaces itself with the newest release on GitHub. On Linux dnf updates re-la, on Android
//! the user does. The new exe is checked against the SHA-256 GitHub gives for it, and is what the next start runs.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const RELEASES: &str = "https://api.github.com/repos/CoffeemanHell/re-la/releases?per_page=100"; // re-with's are among them
const ASSET: &str = "-windows-x64.exe"; // as build.yml names it

#[derive(Debug, PartialEq)]
struct Release {
    version: String,
    url: String,
    sha256: String,
}

/// "0.0.70-rc2" as ([0, 0, 70], not final, "rc", 2), so that alpha, rc1, rc2, rc10 and the final 0.0.70 come in that
/// order. None: no version.
fn key(v: &str) -> Option<(Vec<u64>, bool, String, u64)> {
    let (n, stage) = v.split_once('-').unwrap_or((v, ""));
    let word = stage.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = stage[word.len()..].parse().unwrap_or(0);
    Some((n.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?, stage.is_empty(), word.into(), number))
}

/// The newest release after `running` that has the exe and its hash. A final version is not offered a pre-release.
fn newest(releases: &Value, running: &str) -> Option<Release> {
    let now = key(running)?;
    let one = |r: &Value| {
        let version = r["tag_name"].as_str()?.strip_prefix('v')?;
        let k = key(version).filter(|k| *k > now && (k.1 || !now.1) && r["draft"] != true)?;
        let a = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(ASSET)))?;
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
        Some((k, Release { version: version.into(), url: a["browser_download_url"].as_str()?.into(), sha256 }))
    };
    releases.as_array()?.iter().filter_map(one).max_by(|a, b| a.0.cmp(&b.0)).map(|(_, r)| r)
}

/// `<exe>.new-<pid>` and `<exe>.old-<pid>`: this process' own, whoever else updates the same exe. The launcher
/// (crates/launcher), which outlives the app, looks after both by these names.
fn beside(exe: &Path, what: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{what}-{}", std::process::id()));
    exe.with_file_name(name)
}

async fn download(http: &reqwest::Client, r: &Release, mut file: tokio::fs::File) -> Result<(), String> {
    let mut answer = http.get(&r.url).send().await.and_then(|a| a.error_for_status()).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    while let Some(part) = answer.chunk().await.map_err(|e| e.to_string())? {
        hash.update(&part);
        file.write_all(&part).await.map_err(|e| e.to_string())?;
    }
    file.flush().await.map_err(|e| e.to_string())?; // the last write's error: sync_all does not give it
    file.sync_all().await.map_err(|e| e.to_string())?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != r.sha256 {
        return Err(format!("{}: sha256 {got}, the release says {}", r.url, r.sha256));
    }
    Ok(())
}

/// `new` takes `exe`'s name. Windows neither overwrites nor deletes an exe that runs, but renames it: it stays beside as
/// `<exe>.old-<pid>` until the new one has run. The app may end between the two renames: the launcher then puts it back.
fn swap(exe: &Path, new: &Path) -> std::io::Result<()> {
    let old = beside(exe, "old");
    std::fs::rename(exe, &old)?;
    std::fs::rename(new, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
    })
}

async fn update_from(http: &reqwest::Client, api: &str, exe: &Path, running: &str, wanted: impl Fn() -> bool) -> Result<Option<String>, String> {
    let list = http.get(api).send().await.and_then(|a| a.error_for_status()).map_err(|e| e.to_string())?;
    let list: Value = list.json().await.map_err(|e| e.to_string())?;
    let Some(r) = newest(&list, running) else { return Ok(None) };
    let new = beside(exe, "new");
    let file = tokio::fs::File::create_new(&new).await.map_err(|e| format!("{}: {e}", new.display()))?;
    let done = match download(http, &r, file).await {
        Ok(()) if !wanted() => Ok(None), // turned off meanwhile
        Ok(()) => swap(exe, &new).map(|()| Some(r.version)).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    if !matches!(done, Ok(Some(_))) {
        let _ = tokio::fs::remove_file(&new).await;
    }
    done.map_err(|e| format!("{}: {e}", exe.display()))
}

/// Puts the newest release in `exe`'s place if it is newer than `running`; its version, or None when there is none.
/// `wanted` is asked once more before the exe is replaced. Not again in the same run: `<exe>.old-<pid>` is taken.
pub async fn update(exe: &Path, running: &str, wanted: impl Fn() -> bool) -> Result<Option<String>, String> {
    // not http_client(): GitHub hands the file over from another host, and no login travels here
    let http = reqwest::Client::builder()
        .user_agent("re-la") // GitHub's API wants one
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    update_from(&http, RELEASES, exe, running, wanted).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, url: &str, digest: Value) -> Value {
        json!({"tag_name": tag, "draft": false, "assets": [
            {"name": format!("re-la-{tag}-fedora45-x86_64.rpm"), "browser_download_url": "rpm", "digest": "sha256:00"},
            {"name": format!("re-la-{tag}-windows-x64.exe"), "browser_download_url": url, "digest": digest}]})
    }

    #[test]
    fn newest_cases() {
        let r = |tag: &str| release(tag, tag, json!("sha256:AB"));
        let mut draft = r("v9.0.0");
        draft["draft"] = json!(true);
        let list = json!([r("v0.0.9-alpha"), r("v0.0.70-alpha"), r("re-with-v5.0.0"), draft, release("v8.0.0", "x", Value::Null),
            {"tag_name": "v7.0.0", "assets": []}, {"tag_name": "vnext"}]);
        let v = |running: &str| newest(&list, running).map(|r| (r.version, r.url, r.sha256));
        assert_eq!(v("0.0.69-alpha"), Some(("0.0.70-alpha".into(), "v0.0.70-alpha".into(), "ab".into())));
        assert_eq!(v("0.0.70-alpha"), None);
        assert_eq!(v("0.0.71-alpha"), None, "never back");
        assert_eq!(v("0.0.69"), None, "a final version gets no pre-release");
        assert_eq!(v(""), None, "a local build");
        assert_eq!(newest(&json!([r("v0.0.70-alpha"), r("v0.0.70")]), "0.0.70-alpha").unwrap().version, "0.0.70");
        for (older, newer) in [("0.1.0-alpha", "0.1.0-rc1"), ("0.1.0-rc2", "0.1.0-rc10"), ("0.1.0-rc10", "0.1.0"), ("0.1.0", "0.1.1-alpha")] {
            assert!(key(older) < key(newer), "{older}, {newer}");
        }
        assert_eq!(newest(&json!({"message": "rate limit"}), "0.0.1"), None);
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("re-la-update-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// GitHub with one release, v0.0.2, whose exe is "new exe" and whose digest is `digest`.
    async fn github(digest: &str) -> String {
        use axum::{Json, Router, routing::get};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let list = json!([release("v0.0.2", &format!("{at}/exe"), json!(format!("sha256:{digest}")))]);
        let app = Router::new().route("/releases", get(move || async move { Json(list) })).route("/exe", get(|| async { "new exe" }));
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        format!("{at}/releases")
    }

    #[tokio::test]
    async fn takes_the_place_only_when_the_hash_is_right() {
        let d = dir("hash");
        let exe = d.join("re-la.exe");
        std::fs::write(&exe, "old exe").unwrap();
        let http = reqwest::Client::new();
        let bad = github(&"0".repeat(64)).await;
        assert!(update_from(&http, &bad, &exe, "0.0.1", || true).await.unwrap_err().contains("sha256"));
        assert_eq!(std::fs::read(&exe).unwrap(), b"old exe");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing left beside it");

        let sum: String = Sha256::digest(b"new exe").iter().map(|b| format!("{b:02x}")).collect();
        let good = github(&sum).await;
        assert_eq!(update_from(&http, &good, &exe, "0.0.2", || true).await, Ok(None));
        assert_eq!(update_from(&http, &good, &exe, "0.0.1", || false).await, Ok(None), "turned off during the download");
        assert_eq!(std::fs::read(&exe).unwrap(), b"old exe");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing left beside it");

        let new = beside(&exe, "new");
        std::fs::write(&new, "someone's").unwrap();
        assert!(update_from(&http, &good, &exe, "0.0.1", || true).await.is_err());
        assert_eq!(std::fs::read(&new).unwrap(), b"someone's", "a file that was there stays");
        std::fs::remove_file(new).unwrap();

        assert_eq!(update_from(&http, &good, &exe, "0.0.1", || true).await, Ok(Some("0.0.2".into())));
        assert_eq!(std::fs::read(&exe).unwrap(), b"new exe");
        assert_eq!(std::fs::read(beside(&exe, "old")).unwrap(), b"old exe");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    #[ignore = "run by swaps_an_exe_that_runs, as the exe"]
    fn stays_up() {
        std::io::stdin().read_line(&mut String::new()).unwrap();
    }

    /// The point of the renames, on Windows above all: this test binary's copy is replaced while it runs.
    #[test]
    fn swaps_an_exe_that_runs() {
        use std::process::{Command, Stdio};
        let d = dir("running");
        let (exe, new) = (d.join("re-la.exe"), d.join("re-la.exe.new"));
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        std::fs::write(&new, "new exe").unwrap();
        let mut app = Command::new(&exe).args(["--ignored", "--exact", "update::tests::stays_up"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let swapped = swap(&exe, &new);
        let up = app.try_wait().unwrap().is_none();
        drop(app.stdin.take()); // its read ends
        assert!(app.wait().unwrap().success());
        swapped.unwrap();
        assert!(up);
        assert_eq!(std::fs::read(&exe).unwrap(), b"new exe");
        std::fs::remove_dir_all(d).unwrap();
    }
}
