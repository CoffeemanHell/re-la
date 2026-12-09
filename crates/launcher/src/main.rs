//! The portable re-la.exe: one file that carries the app's folder (re-la.exe, Qt, KDE's style, libmpv) as a zstd tar.
//! The first start of a build unpacks it once to %LOCALAPPDATA%\re-la\app\<id> (id: the payload's hash) and removes
//! older builds there; every start then runs the app from that folder, with the same arguments, and returns its exit
//! code. Settings and caches live elsewhere (%APPDATA%) and are not touched.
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
    let mine = format!(".{ID}-");
    let tmp = base.join(format!("{mine}{}", process::id()));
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
    // older builds, and what a start that crashed mid-unpack left; a build still running keeps its files (Windows
    // will not delete them) and goes at a later start
    for e in fs::read_dir(base)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name != ID && !name.starts_with(&mine) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
    Ok(dir)
}

fn run() -> io::Result<i32> {
    if PAYLOAD.is_empty() {
        return Err(io::Error::other(
            "this build carries no app (built without RELA_PAYLOAD)",
        ));
    }
    let base = base().ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
    let dir = unpack(&base)?;
    let status = process::Command::new(dir.join(APP))
        .args(std::env::args_os().skip(1))
        .status()?;
    Ok(status.code().unwrap_or(1))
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
