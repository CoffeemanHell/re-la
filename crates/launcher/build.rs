//! The payload (RELA_PAYLOAD: the app's folder as a zstd tar, from package.sh) goes into the binary with an id from its
//! hash, so a new build unpacks to a new folder. Without RELA_PAYLOAD (a plain workspace build) it carries nothing.
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};

/// Windows (MinGW): the app's icon into the exe's resources, for Explorer (as in crates/rela_desktop/build.rs).
fn windows_icon(rc: &Path) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed={}", rc.display());
    println!(
        "cargo:rerun-if-changed={}",
        rc.with_extension("ico").display()
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("re-la-icon.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let ok = std::process::Command::new(&windres)
        .arg(rc)
        .args(["-O", "coff", "-o"])
        .arg(&out)
        .status()
        .is_ok_and(|s| s.success());
    assert!(
        ok,
        "{windres} could not compile {} (MSYS2: the mingw-w64 toolchain has it)",
        rc.display()
    );
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    windows_icon(&root.join("../rela_desktop/extras/windows/re-la.rc"));
    println!("cargo:rerun-if-env-changed=RELA_PAYLOAD");
    let payload = match std::env::var_os("RELA_PAYLOAD") {
        Some(p) => PathBuf::from(p),
        None => {
            let empty = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("no-payload");
            std::fs::write(&empty, b"").unwrap();
            empty
        }
    };
    println!("cargo:rerun-if-changed={}", payload.display());
    let bytes = std::fs::read(&payload)
        .unwrap_or_else(|e| panic!("RELA_PAYLOAD {}: {e}", payload.display()));
    let mut h = DefaultHasher::new();
    h.write(&bytes);
    println!("cargo:rustc-env=RELA_PAYLOAD_FILE={}", payload.display());
    println!("cargo:rustc-env=RELA_PAYLOAD_ID={:016x}", h.finish());
}
