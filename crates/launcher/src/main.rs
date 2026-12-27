//! The portable re-la.exe: one file that carries the app's folder (re-la.exe, Qt, KDE's style, libmpv) as a zstd tar.
//! The first start of a build unpacks it once to %LOCALAPPDATA%\re-la\app\<id> (id: the payload's hash); every start
//! removes the other builds there that are not running and runs the app from that folder, with the same arguments, and
//! returns its exit code. Settings and caches live elsewhere (%APPDATA%) and are not touched.
#![cfg_attr(windows, windows_subsystem = "windows")] // no console window

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fs, io, process};

static PAYLOAD: &[u8] = include_bytes!(env!("RELA_PAYLOAD_FILE"));
const ID: &str = env!("RELA_PAYLOAD_ID");
const APP: &str = if cfg!(windows) { "re-la.exe" } else { "re-la" };

/// Where builds are unpacked: %LOCALAPPDATA%\re-la\app (elsewhere, for tests: $XDG_CACHE_HOME or ~/.cache).
fn base() -> Option<PathBuf> {
    let root = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    }?;
    Some(root.join("re-la").join("app"))
}

/// This build's folder under base, unpacked if it is not there yet (under lock()). It appears whole or not at all:
/// unpacked beside it under a name of its own, then renamed, so a start that dies midway leaves only that aside.
/// Removes this build's folder (renamed aside first: an error if it is in use).
fn set_aside(base: &Path) -> io::Result<()> {
    let aside = base.join(format!(".trash-{}-damaged", process::id()));
    fs::rename(base.join(ID), &aside)?;
    let _ = fs::remove_dir_all(aside);
    Ok(())
}

fn unpack(base: &Path) -> io::Result<PathBuf> {
    let dir = base.join(ID);
    if dir.join(APP).is_file() {
        return Ok(dir);
    }
    fs::create_dir_all(base)?;
    if dir.exists() {
        // damaged: it was unpacked whole, so something removed the app since; unpack it again
        set_aside(base)?;
    }
    let tmp = base.join(format!(".{ID}-{}", process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let done = tar::Archive::new(zstd::Decoder::new(PAYLOAD)?)
        .unpack(&tmp)
        .and_then(|()| fs::rename(&tmp, &dir));
    if done.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    if !dir.join(APP).is_file() {
        done?;
        return Err(io::Error::other(format!("{APP} is not in the payload")));
    }
    Ok(dir)
}

/// Holds base/.lock, which every start takes while it cleans and while it unpacks and starts the app: one start cannot
/// set aside another's folder between that one's unpack and its app's start. Once the app runs, its open files keep
/// its folder where it is (Windows will not rename a folder while a file in it is open). Released when dropped, or
/// by the system if the launcher dies.
fn lock(base: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(base)?;
    let f = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(base.join(".lock"))?;
    f.lock()?;
    Ok(f)
}

/// Removes the other builds under base, and what a start that crashed mid-unpack left. Each is first renamed aside and
/// only then deleted: a build that is running keeps every file and goes at a later start, instead of losing the ones
/// that happen not to be open. Under lock().
/// A build (its id), one being unpacked (".<id>-<pid>") or one set aside (".trash-..."): what clean() may remove. Anything
/// else under base is not the launcher's, and stays.
fn ours(name: &str) -> bool {
    let id = |s: &str| {
        s.len() == 16
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    id(name)
        || name.starts_with(".trash-")
        || name
            .strip_prefix('.')
            .and_then(|n| n.split_once('-'))
            .is_some_and(|(i, pid)| id(i) && pid.parse::<u32>().is_ok())
}

fn clean(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for (n, e) in entries.flatten().enumerate() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ID || !ours(&name) {
            continue;
        }
        let gone = if name.starts_with(".trash-") {
            e.path() // set aside by an earlier start, then not deleted
        } else {
            let aside = base.join(format!(".trash-{}-{n}", process::id()));
            if fs::rename(e.path(), &aside).is_err() {
                continue; // in use
            }
            aside
        };
        let _ = fs::remove_dir_all(gone);
    }
}

fn run() -> io::Result<i32> {
    if PAYLOAD.is_empty() {
        return Err(io::Error::other(
            "this build carries no app (built without RELA_PAYLOAD)",
        ));
    }
    let base = base().ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
    let (code, made) = launch(&base, None)?;
    if code == NO_LIBRARY && made.is_some() {
        return Ok(launch(&base, made)?.0); // a library of this build is gone: unpacked again, once
    }
    Ok(code)
}

/// How the app ends when a library it links is missing: Windows' STATUS_DLL_NOT_FOUND, or the Linux loader's 127.
const NO_LIBRARY: i32 = if cfg!(windows) {
    0xC000_0135_u32 as i32
} else {
    127
};

/// The app from this build's folder (unpacked first if it is not there), its exit code and when that folder was made.
/// `broken`: the folder made then lacks a library; set aside if it is still that one. Another start may have removed
/// it meanwhile (it was not in use) or put a new one there: then that is used, or it is unpacked anew.
fn launch(base: &Path, broken: Option<SystemTime>) -> io::Result<(i32, Option<SystemTime>)> {
    let held = lock(base)?;
    clean(base);
    let made = |dir: &Path| fs::metadata(dir).and_then(|m| m.created()).ok();
    if broken.is_some() && made(&base.join(ID)) == broken {
        set_aside(base)?;
    }
    let dir = unpack(base)?;
    let when = made(&dir); // the folder this start runs, before another start can replace it
    let exe = std::env::current_exe(); // asked before the app may rename it
    let mut app = process::Command::new(dir.join(APP))
        .args(std::env::args_os().skip(1))
        .envs(exe.as_ref().map(|exe| ("RELA_EXE", exe))) // what the app replaces when it updates itself
        .spawn()?;
    drop(held); // the app runs: its folder is safe now
    let code = app.wait()?.code().unwrap_or(1);
    if let Ok(exe) = exe {
        after_update(&exe, app.id(), code == 0);
    }
    Ok((code, when))
}

/// What an update (rela_core::update) of the app that just ended, process `pid`, left beside `exe`: a download cut short
/// goes, and if the app ended between the two renames the old exe gets its name back. Exes that earlier updates replaced
/// go once this one's app `ran` well; until then they are there to go back to.
fn after_update(exe: &Path, pid: u32, ran: bool) {
    let (Some(dir), Some(name)) = (exe.parent(), exe.file_name().and_then(std::ffi::OsStr::to_str)) else {
        return;
    };
    let _ = fs::remove_file(dir.join(format!("{name}.new-{pid}")));
    let mine = format!("{name}.old-{pid}");
    if !exe.exists() {
        let _ = fs::rename(dir.join(&mine), exe);
    }
    if !ran {
        return;
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let old = n.strip_prefix(name).and_then(|n| n.strip_prefix(".old-"));
        if n != mine && old.is_some_and(|pid| pid.parse::<u32>().is_ok()) {
            let _ = fs::remove_file(e.path()); // still running: a later start
        }
    }
}

fn main() {
    match run() {
        Ok(code) => process::exit(code),
        Err(e) => {
            let text = format!("re-la açılamadı / could not start:\n{e}");
            eprintln!("{text}");
            #[cfg(windows)]
            {
                use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
                use windows::core::HSTRING;
                // SAFETY: no owner window; both strings live until it returns
                unsafe {
                    MessageBoxW(
                        None,
                        &HSTRING::from(text),
                        &HSTRING::from("re-la"),
                        MB_OK | MB_ICONERROR,
                    )
                };
            }
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn looks_after_an_update() {
        use std::fs;
        let d = std::env::temp_dir().join(format!("re-la-launcher-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let exe = d.join("re-la.exe");
        let put = |names: &[&str]| names.iter().for_each(|n| fs::write(d.join(n), n).unwrap());
        let left = || {
            let mut l: Vec<_> = fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            l.sort();
            l
        };
        // the user's own files, another process' download and this run's old exe stay
        put(&["re-la.exe", "re-la.exe.old", "re-la.exe.old-x", "re-la.exe.new-8", "re-la.exe.new-7", "re-la.exe.old-7", "re-la.exe.old-5"]);
        super::after_update(&exe, 7, false);
        assert_eq!(left(), ["re-la.exe", "re-la.exe.new-8", "re-la.exe.old", "re-la.exe.old-5", "re-la.exe.old-7", "re-la.exe.old-x"]);
        super::after_update(&exe, 7, true);
        assert_eq!(left(), ["re-la.exe", "re-la.exe.new-8", "re-la.exe.old", "re-la.exe.old-7", "re-la.exe.old-x"]);

        fs::remove_file(&exe).unwrap(); // the app ended between the renames
        super::after_update(&exe, 7, true);
        assert_eq!(fs::read(&exe).unwrap(), b"re-la.exe.old-7");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn cleans_only_its_own() {
        for name in [
            "0123456789abcdef",
            ".0123456789abcdef-4242",
            ".trash-4242-3",
        ] {
            assert!(super::ours(name), "{name}");
        }
        for name in [
            ".lock",
            "themes",
            "notes.txt",
            "0123456789ABCDEF",
            "0123456789abcde",
            ".0123456789abcdef-x",
        ] {
            assert!(!super::ours(name), "{name}");
        }
    }
}
