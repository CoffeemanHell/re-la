//! `re-with update`: installs the newest re-with the CI published on GitHub (a release tagged `re-with-v<version>`
//! with the binary and its sha256), restarts the service and checks that it came back; if not, the old binary goes
//! back. Run as root by the `re-with-update` timer. A listen-together session in progress waits for the next run
//! (`--force` does not wait).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))] // the Windows build (tests only) has no update
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::{Command, ExitCode};
use std::time::Duration;

/// Where the releases are; `RE_WITH_REPO` (owner/name) for a fork.
const REPO: &str = "CoffeemanHell/re-la";
const TAG: &str = "re-with-v";

/// The newest re-with release for this machine: (version, binary url, sha256 url).
pub fn newest(releases: &Value, arch: &str) -> Option<(String, String, String)> {
    let asset = format!("re-with-{arch}");
    let url = |r: &Value, name: &str| {
        let a = r["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
        Some(a["browser_download_url"].as_str()?.to_string())
    };
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != true)
        .filter_map(|r| {
            let v = r["tag_name"].as_str()?.strip_prefix(TAG)?;
            Some((v.to_string(), url(r, &asset)?, url(r, &format!("{asset}.sha256"))?))
        })
        .max_by_key(|(v, ..)| numbers(v))
}

/// "0.2.57" as [0, 2, 57]; anything after a dash ("-dev") does not count.
fn numbers(v: &str) -> Vec<u64> {
    v.split('-').next().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// `candidate` is newer than `running`. A local "-dev" build is never replaced by the same number.
pub fn newer(candidate: &str, running: &str) -> bool {
    numbers(candidate) > numbers(running)
}

/// Where the version that did not come back up is written, next to the binary.
fn failed_file(exe: &Path) -> std::path::PathBuf {
    exe.with_file_name(".re-with.failed")
}

/// `version` was tried here and rolled back: the timer must not take the service down for it every hour.
fn failed_before(exe: &Path, version: &str) -> bool {
    std::fs::read_to_string(failed_file(exe)).is_ok_and(|v| v.trim() == version)
}

/// The first word of a `sha256sum` line, lowercase.
fn sum_of(line: &str) -> Option<String> {
    let h = line.split_whitespace().next()?.to_ascii_lowercase();
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then_some(h)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Nobody listening together would be cut off: re-with says it has no groups, or the service is not running at all.
/// A socket that does not answer while the service runs counts as busy.
fn idle(status: &Path) -> bool {
    match crate::status::read(status).ok().and_then(|v| v["sync"]["groups"].as_u64()) {
        Some(g) => g == 0,
        // only systemd's own word that it is down; systemctl failing to answer is no such word
        None => Command::new("systemctl")
            .args(["is-active", "re-with"])
            .output()
            .is_ok_and(|o| matches!(String::from_utf8_lossy(&o.stdout).trim(), "inactive" | "failed")),
    }
}

fn restart() -> bool {
    Command::new("systemctl").args(["restart", "re-with"]).status().is_ok_and(|s| s.success())
}

/// The restarted service answers on its status socket with `version` within 30 s (a read takes 2 s at most).
fn came_back(status: &Path, version: &str) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    while std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_secs(1));
        if crate::status::read(status).is_ok_and(|v| v["version"] == version) {
            return true;
        }
    }
    false
}

/// What `exe --version` prints, given 10 s; None if it fails or hangs (then it is killed).
fn version_of(exe: &Path) -> Option<String> {
    let mut child = Command::new(exe).arg("--version").stdout(std::process::Stdio::piped()).spawn().ok()?;
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while child.try_wait().ok()?.is_none() {
        if std::time::Instant::now() > end {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[tokio::main(flavor = "current_thread")]
async fn fetch(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let r = http.get(url).send().await.map_err(|e| format!("{url}: {e}"))?;
    let r = r.error_for_status().map_err(|e| format!("{url}: {e}"))?;
    Ok(r.bytes().await.map_err(|e| format!("{url}: {e}"))?.to_vec())
}

pub fn run(status: &Path, force: bool) -> ExitCode {
    match update(status, force) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("re-with update: {e}");
            ExitCode::FAILURE
        }
    }
}

/// re-with runs on Linux; Windows only builds it for re-la's tests.
#[cfg(not(unix))]
fn update(_: &Path, _: bool) -> Result<String, String> {
    Err("only on Linux".into())
}

#[cfg(unix)]
fn update(status: &Path, force: bool) -> Result<String, String> {
    let repo = std::env::var("RE_WITH_REPO").unwrap_or_else(|_| REPO.into());
    let http = reqwest::Client::builder()
        .user_agent(concat!("re-with/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let list = fetch(&http, &format!("https://api.github.com/repos/{repo}/releases?per_page=50"))?;
    let list: Value = serde_json::from_slice(&list).map_err(|e| format!("releases: {e}"))?;
    let Some((version, bin_url, sum_url)) = newest(&list, std::env::consts::ARCH) else {
        return Ok(format!("no re-with release for {} yet; running {}", std::env::consts::ARCH, crate::VERSION));
    };
    if !newer(&version, crate::VERSION) {
        return Ok(format!("up to date ({})", crate::VERSION));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // replaced while this one runs: Linux names the old file "<path> (deleted)"; the path is still where re-with lives
    let exe = exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")).map_or(exe.clone(), std::path::PathBuf::from);
    let given_up = || {
        let why = format!("{version} did not come back up last time: waiting for a newer one (--force tries it again); running {}", crate::VERSION);
        (!force && failed_before(&exe, &version)).then_some(why)
    };
    if let Some(why) = given_up() {
        return Ok(why);
    }
    if !force && !idle(status) {
        return Ok(format!("{version} is out, but a listen-together session is on (or re-with does not answer): next time"));
    }

    let want = sum_of(&String::from_utf8_lossy(&fetch(&http, &sum_url)?)).ok_or("the sha256 file reads wrong")?;
    let bin = fetch(&http, &bin_url)?;
    let got = hex(&Sha256::digest(&bin));
    if got != want {
        return Err(format!("{bin_url}: sha256 {got}, the release says {want}"));
    }
    // one update at a time (the timer and one run by hand): they share the two files below
    let lock = std::fs::File::create(exe.with_file_name(".re-with.update.lock")).map_err(|e| format!("lock: {e}"))?;
    if lock.try_lock().is_err() {
        return Ok("another update is running".into());
    }
    // another run may have tried this version, or installed something newer, since this one started
    if let Some(why) = given_up() {
        return Ok(why);
    }
    if let Some(installed) = version_of(&exe).filter(|v| !newer(&version, v)) {
        return Ok(format!("up to date ({installed} installed)"));
    }
    let (new, prev) = (exe.with_file_name(".re-with.new"), exe.with_file_name("re-with.prev"));
    std::fs::write(&new, &bin).map_err(|e| format!("{}: {e}", new.display()))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    // it runs here and is what it says
    let says = version_of(&new);
    if says.as_deref() != Some(version.as_str()) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("the new binary says {says:?}, not {version}"));
    }
    // a session may have started during the downloads
    if !force && !idle(status) {
        let _ = std::fs::remove_file(&new);
        return Ok(format!("{version} is out, but a listen-together session started meanwhile: next time"));
    }
    std::fs::copy(&exe, &prev).map_err(|e| format!("{}: {e}", prev.display()))?;
    std::fs::rename(&new, &exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    if restart() && came_back(status, &version) {
        return Ok(format!("{} -> {version} (old one kept as {})", crate::VERSION, prev.display()));
    }
    if let Err(e) = std::fs::write(failed_file(&exe), &version) {
        eprintln!("re-with update: {}: {e}; the next run tries {version} again", failed_file(&exe).display());
    }
    std::fs::rename(&prev, &exe).map_err(|e| format!("rollback: {e}"))?;
    if !restart() {
        return Err(format!("{version} did not come back up; {} is back in place but did not restart either", crate::VERSION));
    }
    Err(format!("{version} did not come back up; {} is running again", crate::VERSION))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rel(tag: &str, arch: &str) -> Value {
        let a = |n: String| json!({"name": n, "browser_download_url": format!("https://x/{tag}/{n}")});
        json!({"tag_name": tag, "draft": false, "assets": [a(format!("re-with-{arch}")), a(format!("re-with-{arch}.sha256"))]})
    }

    #[test]
    fn newest_release_for_this_arch() {
        let list = json!([rel("v0.0.9-alpha", "aarch64"), rel("re-with-v0.2.9", "aarch64"), rel("re-with-v0.2.10", "aarch64"),
            rel("re-with-v0.2.11", "x86_64")]);
        let (v, bin, sum) = newest(&list, "aarch64").unwrap();
        assert_eq!(v, "0.2.10", "numbers, not text: 10 > 9; app releases and other machines left out");
        assert!(bin.ends_with("/re-with-aarch64") && sum.ends_with(".sha256"));
        assert!(newest(&json!([]), "aarch64").is_none());
    }

    #[test]
    fn versions() {
        assert!(newer("0.2.10", "0.2.9"));
        assert!(newer("0.2.1", "0.2.0-dev"));
        assert!(!newer("0.2.0", "0.2.0-dev") && !newer("0.2.9", "0.2.9") && !newer("0.1.99", "0.2.0"));
    }

    #[test]
    fn a_version_that_failed_is_known() {
        let dir = std::env::temp_dir().join(format!("re-with-failed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("re-with");
        let _ = std::fs::remove_file(failed_file(&exe));
        assert!(!failed_before(&exe, "0.2.60"));
        std::fs::write(failed_file(&exe), "0.2.60\n").unwrap();
        assert!(failed_before(&exe, "0.2.60"));
        assert!(!failed_before(&exe, "0.2.61"), "a newer one is tried");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sha256_line() {
        let h = "D77D4EA4C4477B09C68032C80D5E1BC5F8A2079424DD580A27F8BA4FD24B9711";
        assert_eq!(sum_of(&format!("{h}  re-with-aarch64\n")).as_deref(), Some(h.to_ascii_lowercase().as_str()));
        assert_eq!(sum_of("abc  file"), None);
        assert_eq!(hex(&Sha256::digest(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }
}
