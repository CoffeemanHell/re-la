//! What the disk caches share: a file appears whole or not at all, its name is a hash, the least recently used goes first.
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

pub(crate) fn hashed(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(path, bytes, false)
}

/// As write_atomic, readable by the owner alone (a token, the DJ's index).
pub(crate) fn write_atomic_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(path, bytes, true)
}

/// Through a temp file of this write alone and a rename: two writes of one file at once (a cover asked for twice, a
/// waveform from the package and from its own request) each rename a whole file, never a mix of both.
fn write_whole(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!("{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_file(&tmp); // left by a crashed run with this pid: it would keep its old mode
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let written = open.open(&tmp).and_then(|mut f| std::io::Write::write_all(&mut f, bytes));
    let done = written.and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

pub(crate) fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// Deletes the files used longest ago until `dir` holds at most `cap` bytes; `keep` and unfinished ones stay. The bytes
/// left.
pub(crate) fn trim(dir: &Path, cap: u64, keep: &HashSet<PathBuf>) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let p = e.path();
            let busy = p.extension().is_some_and(|x| x == "part" || x == "tmp");
            (m.is_file() && !busy).then(|| m.modified().ok().map(|t| (t, m.len(), p)))?
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= cap {
            break;
        }
        if !keep.contains(&p) && std::fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two threads writing one file over and over: it always holds one of them whole.
    #[test]
    fn writes_at_once_never_mix() {
        let d = std::env::temp_dir().join(format!("re-la-disk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (f, m) = (d.join("x.img"), d.join("x.meta"));
        let (a, b) = (vec![b'a'; 64 * 1024], vec![b'b'; 32 * 1024]);
        std::thread::scope(|s| {
            s.spawn(|| (0..300).for_each(|_| write_atomic(&f, &a).unwrap()));
            s.spawn(|| (0..300).for_each(|_| write_atomic_private(&f, &b).unwrap()));
            s.spawn(|| (0..300).for_each(|_| write_atomic(&m, b"{}").unwrap()));
            s.spawn(|| {
                for _ in 0..300 {
                    let got = std::fs::read(&f).unwrap_or_default();
                    assert!(got.is_empty() || got == a || got == b, "a mixed file of {} bytes", got.len());
                }
            });
        });
        assert_eq!(std::fs::read(&m).unwrap(), b"{}");
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2, "no temp file left: {left:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
