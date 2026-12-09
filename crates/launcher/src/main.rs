//! The portable re-la.exe: one file that carries the app's folder (re-la.exe, Qt, KDE's style, libmpv) as a zstd tar.
//! The first start of a build unpacks it once to %LOCALAPPDATA%\re-la\app\<id> (id: the payload's hash); every start
//! removes the other builds there that are not in use and runs the app from that folder, with the same arguments, and
//! returns its exit code. Settings and caches live elsewhere (%APPDATA%) and are not touched.
#![cfg_attr(windows, windows_subsystem = "windows")] // no console window

use std::path::{Path, PathBuf};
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

/// This build's folder under base, unpacked if it is not there yet. It appears whole or not at all: unpacked beside it
/// under a name of its own, then renamed. Two first starts at once both unpack; the second rename loses and is dropped.
fn unpack(base: &Path) -> io::Result<PathBuf> {
    let dir = base.join(ID);
    if dir.join(APP).is_file() {
        return Ok(dir);
    }
    fs::create_dir_all(base)?;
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

/// Removes the other builds under base, and what a start that crashed mid-unpack left. Each is first renamed aside and
/// only then deleted: Windows refuses to rename a folder while a file in it is open, so a build that is running (or
/// being unpacked) keeps every file and goes at a later start, instead of losing the ones that happen not to be open.
fn clean(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    let mine = format!(".{ID}-");
    for (n, e) in entries.flatten().enumerate() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ID || name.starts_with(&mine) {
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

/// This build's folder, then the app from it. Another build's start can set the folder aside between the two (it is
/// not in use yet); the caller then tries once more, and it is unpacked again.
fn start(base: &Path) -> io::Result<i32> {
    let dir = unpack(base)?;
    let status = process::Command::new(dir.join(APP))
        .args(std::env::args_os().skip(1))
        .status()?;
    Ok(status.code().unwrap_or(1))
}

fn run() -> io::Result<i32> {
    if PAYLOAD.is_empty() {
        return Err(io::Error::other(
            "this build carries no app (built without RELA_PAYLOAD)",
        ));
    }
    let base = base().ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
    clean(&base);
    start(&base).or_else(|_| start(&base))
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
