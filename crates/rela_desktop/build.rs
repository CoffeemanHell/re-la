use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use std::path::Path;

/// The built-in themes (`:/themes/<folder>`): each folder's theme.json, for App to read without Qt's resource system.
fn builtin_themes(themes: &Path) {
    let mut out = String::from("pub const BUILTIN: &[Builtin] = &[\n");
    let mut dirs: Vec<_> = std::fs::read_dir(themes).unwrap().flatten().map(|e| e.path()).collect();
    dirs.sort();
    // default first: it is the fallback and the source of missing tokens
    dirs.sort_by_key(|d| d.file_name().is_none_or(|n| n != "default"));
    for d in dirs.iter().filter(|d| d.join("theme.json").is_file()) {
        let name = d.file_name().unwrap().to_string_lossy();
        let json = d.join("theme.json");
        out += &format!("    Builtin {{ name: {name:?}, json: include_str!({json:?}), main: {} }},\n", d.join("Main.qml").is_file());
    }
    out += "];\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("builtin_themes.rs"), out).unwrap();
    println!("cargo::rerun-if-changed={}", themes.display());
}

/// The Basic theme's files that are Default's with Basic's own controls and icons: those its .gitignore lists, written
/// next to the rest of the theme, so the tests, lupdate and a copied folder find it whole.
fn basic_from_default(themes: &Path) {
    let basic = themes.join("basic");
    for name in std::fs::read_to_string(basic.join(".gitignore")).unwrap().lines().filter_map(|l| l.trim().strip_prefix('/')) {
        let from = themes.join("default").join(name);
        let text = std::fs::read_to_string(&from).unwrap_or_else(|e| panic!("{}: {e}", from.display()));
        let mut out = format!("// Made from ../default/{name} by build.rs: edit that one.\n");
        for line in text.lines() {
            if line == "import QtQuick.Controls" {
                out += "import QtQuick.Controls.Basic\nimport \"controls\"\n";
                continue;
            }
            // icon.name: "x" or Util.icon("x") -> icon.source: "icons/x.svg"; Util.icon(a.b), a name from a shared table:
            // the same from its value
            let mut parts = line.split("icon.name: ");
            out += parts.next().unwrap();
            for p in parts {
                if let Some((name, rest)) = p.strip_prefix("Util.icon(").and_then(|p| p.split_once(')')).filter(|(n, _)| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')) {
                    out += &format!("icon.source: {name} && \"icons/\" + {name} + \".svg\"{rest}");
                    continue;
                }
                let (icon, rest) = match p.strip_prefix("Util.icon(\"") {
                    Some(p) => p.split_once("\")"),
                    None => p.strip_prefix('"').and_then(|p| p.split_once('"')),
                }
                .unwrap_or_else(|| panic!("{}: not a plain icon name, so Basic needs its own file: {line}", from.display()));
                assert!(basic.join(format!("icons/{icon}.svg")).is_file(), "{}: Basic has no icons/{icon}.svg", from.display());
                out += &format!("icon.source: \"icons/{icon}.svg\"{rest}");
            }
            out.push('\n');
        }
        let to = basic.join(name);
        if std::fs::read_to_string(&to).ok().as_ref() != Some(&out) {
            std::fs::write(&to, out).unwrap();
        }
    }
}

/// Qt's lrelease: next to the qmake cxx-qt builds with (QMAKE, else qmake6 / qmake on PATH), else on PATH.
fn lrelease() -> Option<std::path::PathBuf> {
    use std::process::Command;
    let qmakes = std::env::var("QMAKE").ok().into_iter().chain(["qmake6".to_string(), "qmake".to_string()]);
    for q in qmakes {
        for var in ["QT_HOST_BINS", "QT_HOST_LIBEXECS", "QT_INSTALL_BINS"] {
            let Ok(o) = Command::new(&q).args(["-query", var]).output() else { continue };
            let exe = Path::new(String::from_utf8_lossy(&o.stdout).trim()).join("lrelease").with_extension(std::env::consts::EXE_EXTENSION);
            // a qtchooser wrapper with no Qt behind it exists but fails: probe it as the PATH ones are
            if o.status.success() && exe.is_file() && Command::new(&exe).arg("-version").output().is_ok_and(|o| o.status.success()) {
                return Some(exe);
            }
        }
    }
    ["lrelease-qt6", "lrelease"].into_iter().map(Into::into).find(|p: &std::path::PathBuf| Command::new(p).arg("-version").output().is_ok_and(|o| o.status.success()))
}

/// i18n/qml_<lang>.ts -> OUT_DIR/qml_<lang>.qm. QQmlApplicationEngine loads them from i18n/ next to Shell.qml for
/// Qt.uiLanguage (main.rs sets it). Without lrelease the app builds, in Turkish only.
fn translations(src: &Path) -> Vec<(String, std::path::PathBuf)> {
    println!("cargo::rerun-if-env-changed=QMAKE");
    let dir = src.join("i18n");
    println!("cargo::rerun-if-changed={}", dir.display());
    let mut ts: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ts")).collect();
    ts.sort();
    let Some(tool) = lrelease() else {
        println!("cargo::warning=lrelease (Qt Linguist tools) not found: re-la is built without translations, in Turkish only (after installing it: touch crates/rela_desktop/build.rs)");
        println!("cargo::rerun-if-env-changed=PATH");
        println!("cargo::rustc-env=RELA_TURKISH_ONLY=1"); // main.rs: the core then stays Turkish too
        return vec![];
    };
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).to_path_buf();
    ts.iter()
        .map(|t| {
            let name = t.with_extension("qm").file_name().unwrap().to_string_lossy().into_owned();
            let qm = out.join(&name);
            let ok = std::process::Command::new(&tool).arg("-silent").arg(t).arg("-qm").arg(&qm).status().is_ok_and(|s| s.success());
            assert!(ok, "{} failed on {}", tool.display(), t.display());
            (name, qm)
        })
        .collect()
}

/// The built-in themes at :/themes/<folder>/ (loaded by path, as user themes are), the tray icon at :/re-la.svg, the app's own
/// windows at :/gate/Gate.qml (outside the Rela module: no theme gets them as a type) and the translations at :/qt/qml/Rela/qml/i18n/.
fn resources(src: &Path) -> std::path::PathBuf {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, out) } else if p.file_name().is_some_and(|n| n != ".gitignore") { out.push(p) }
        }
    }
    let themes = src.join("themes");
    let mut files = vec![];
    walk(&themes, &mut files);
    files.sort();
    let esc = |p: &Path| p.to_string_lossy().replace('\\', "/").replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let mut qrc = String::from("<RCC>\n<qresource prefix=\"/themes\">\n");
    for f in &files {
        qrc += &format!("<file alias=\"{}\">{}</file>\n", esc(f.strip_prefix(&themes).unwrap()), esc(f));
        println!("cargo::rerun-if-changed={}", f.display());
    }
    let icon = src.join("extras/linux/re-la.svg");
    qrc += &format!("</qresource>\n<qresource prefix=\"/\">\n<file alias=\"re-la.svg\">{}</file>\n", esc(&icon));
    qrc += &format!("<file alias=\"gate/Gate.qml\">{}</file>\n", esc(&src.join("qml/Gate.qml")));
    println!("cargo::rerun-if-changed={}", src.join("qml/Gate.qml").display());
    for (name, qm) in translations(src) {
        qrc += &format!("<file alias=\"qt/qml/Rela/qml/i18n/{name}\">{}</file>\n", esc(&qm));
    }
    qrc += "</qresource>\n";
    qrc += "</RCC>\n";
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("rela.qrc"); // a C++ name: Q_INIT_RESOURCE(rela_qrc)
    std::fs::write(&out, qrc).unwrap();
    out
}

/// "12.11.2026 14:05" (UTC): SOURCE_DATE_EPOCH when set, so the same source builds byte for byte the same.
/// The release's version from CI (RELA_VERSION: the tag, "v0.0.17-alpha" -> "0.0.17-alpha"); empty for a local build.
fn version() {
    println!("cargo::rerun-if-env-changed=RELA_VERSION");
    let v = std::env::var("RELA_VERSION").unwrap_or_default();
    println!("cargo::rustc-env=RELA_VERSION={}", v.trim().trim_start_matches('v'));
}

fn build_date() {
    println!("cargo::rerun-if-env-changed=SOURCE_DATE_EPOCH");
    let secs = std::env::var("SOURCE_DATE_EPOCH").ok().and_then(|s| s.parse::<i64>().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    });
    let t = time::OffsetDateTime::from_unix_timestamp(secs).unwrap();
    println!("cargo::rustc-env=RELA_BUILD_DATE={:02}.{:02}.{} {:02}:{:02}", t.day(), u8::from(t.month()), t.year(), t.hour(), t.minute());
}

/// Windows (MinGW): the icon in extras/windows/re-la.rc into the exe's resources, where Explorer reads it and Qt takes
/// it (IDI_ICON1) for its windows and the taskbar. windres makes an object the linker takes with the binary.
fn windows_icon(rc: &Path) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed={}", rc.display());
    println!("cargo:rerun-if-changed={}", rc.with_extension("ico").display());
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("re-la-icon.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let ok = std::process::Command::new(&windres).arg(rc).args(["-O", "coff", "-o"]).arg(&out).status().is_ok_and(|s| s.success());
    assert!(ok, "{windres} could not compile {} (MSYS2: the mingw-w64 toolchain has it)", rc.display());
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    windows_icon(&root.join("extras/windows/re-la.rc"));
    basic_from_default(&root.join("themes"));
    builtin_themes(&root.join("themes"));
    build_date();
    version();
    let qrc = resources(root);
    // re-la: Player (qml/Player.qml over the Rust PlayerCore), Sync, Subwave and App as singletons; Shell.qml is what
    // main loads first
    CxxQtBuilder::new_qml_module(
        QmlModule::new("Rela").qml_file(QmlFile::from("qml/Player.qml").singleton(true)).qml_file("qml/Shell.qml"),
    )
        .qt_module("Qml")
        .qt_module("Quick")
        .file("src/sync.rs")
        .file("src/subwave.rs")
        .file("src/player.rs")
        .file("src/covers.rs")
        .file("src/qtgui.rs")
        .file("src/settings.rs")
        .file("src/wheel.rs")
        .file("src/app.rs")
        .file("src/gate.rs")
        .qrc(qrc)
        .build();
}
