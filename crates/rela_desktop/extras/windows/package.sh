#!/bin/bash
# The portable Windows build: dist/re-la.exe, one file that carries the app's folder (dist/re-la: re-la.exe, the Qt and
# MinGW DLLs it loads, KDE's style and libmpv-2.dll) and unpacks it on the first start (crates/launcher).
# Run from the MSYS2 UCRT64 shell at the repo root. Needs:
#   pacman -S zstd mingw-w64-ucrt-x86_64-{toolchain,lld,rust,cmake,nasm,qt6-base,qt6-declarative,qt6-svg,qt6-imageformats,qt6-tools,kirigami,qqc2-desktop-style,breeze,breeze-icons}
#   libmpv (https://github.com/shinchiro/mpv-winbuild-cmake/releases, mpv-dev-x86_64-*.7z) unpacked to $LIBMPV
set -euo pipefail
LIBMPV=${LIBMPV:-/c/libmpv}
QTBIN=$(qmake6 -query QT_INSTALL_BINS)
export QMAKE="$(cygpath -w /ucrt64/bin/qmake6.exe)"
# libmpv2-sys links "mpv" (libmpv.dll.a); lld because GNU ld reads archives once and cxx-qt's initializers come late
export RUSTFLAGS="-L native=$(cygpath -w "$LIBMPV") -C link-arg=-fuse-ld=lld"

# qt-build-utils runs Qt's build tools (moc, rcc, qmltyperegistrar...) with an empty environment, so Windows finds their
# DLLs only next to them; MSYS2 keeps the tools in share/qt6/ and the DLLs in /ucrt64/bin. Copy what they load there.
for dir in "$QTBIN" "$(qmake6 -query QT_HOST_LIBEXECS)"; do
    find "$dir" -maxdepth 1 -name '*.exe' | while read -r t; do ldd "$t"; done \
        | awk '$3 ~ /^\/ucrt64\// {print $3}' | sort -u | while read -r d; do cp -n "$d" "$dir/"; done
done

cargo build --release --locked -p rela_desktop

out=dist/re-la
rm -rf dist/re-la dist/re-la.tar.zst dist/re-la.exe
mkdir -p "$out"
cp target/release/re-la.exe "$LIBMPV/libmpv-2.dll" "$out/"
cp -r LICENSE LICENSES README.md crates/rela_desktop/themes/nothing/fonts/OFL-*.txt "$out/"
# the QML the themes import, and the style main.rs picks at run time (no QML file imports it); the SVG tray icon and WebP/JPEG covers are plugins
# nothing links
style=$(mktemp -d)
printf 'import org.kde.desktop\nimport org.kde.kirigami\n' > "$style/style.qml"
"$QTBIN/windeployqt" --release --no-translations --no-system-d3d-compiler --no-opengl-sw \
    --qmldir crates/rela_desktop/themes --qmldir crates/rela_desktop/qml --qmldir "$style" \
    --include-plugins qsvgicon,qsvg,qjpeg,qwebp "$out/re-la.exe"
# KDE's Breeze, which main.rs sets on Windows: the widget style plugin (org.kde.desktop draws with it), Kirigami's
# platform plugins (its colors and units follow the style through them), the icon theme (one .rcc that main.rs mounts)
# and the color schemes. MSYS2's KDE packages keep their data in bin/data/, which KDE finds as data/ next to the exe. None is a Qt module, so windeployqt skips them. Before the ldd step below:
# the style plugin loads several KF6 libraries that nothing else pulls in.
plugins=$(qmake6 -query QT_INSTALL_PLUGINS)
mkdir -p "$out/styles" "$out/kf6/kirigami/platform" "$out/data/icons/breeze"
cp "$plugins"/kf6/kirigami/platform/*.dll "$out/kf6/kirigami/platform/"
cp "$plugins"/styles/*breeze*.dll "$out/styles/" # breeze6.dll (the name is not checked here)
cp /ucrt64/bin/data/icons/breeze/breeze-icons.rcc "$out/data/icons/breeze/"
cp -r /ucrt64/bin/data/color-schemes "$out/data/"
# KDE's Qt Quick style and what it imports, Kirigami among them (its Dialog needs org.kde.kirigami.dialogs):
# windeployqt's scanner skips a style module, and no theme imports Kirigami
qml=$(qmake6 -query QT_INSTALL_QML)
mkdir -p "$out/qml/org/kde"
cp -r "$qml"/org/kde/desktop "$qml"/org/kde/qqc2desktopstyle "$qml"/org/kde/sonnet "$qml"/org/kde/kirigami "$out/qml/org/kde/"
# windeployqt copies Qt's own DLLs; the MinGW runtime and the other MSYS2 libraries they load come from ldd
find "$out" -name '*.dll' -o -name '*.exe' | while read -r f; do ldd "$f"; done \
    | awk '$3 ~ /^\/ucrt64\// {print $3}' | sort -u | while read -r d; do cp -n "$d" "$out/"; done
# MSYS2's Qt looks for its plugins and QML under its own prefix (share/qt6/...): here they sit next to the exe
printf '[Paths]\nPrefix = .\nPlugins = .\nQmlImports = qml\n' > "$out/qt.conf"

# the folder into one exe: the launcher carries it as a zstd tar (its build.rs reads RELA_PAYLOAD, as an absolute path:
# build.rs runs in crates/launcher)
tar -C "$out" -cf - . | zstd -q -19 -T0 -o dist/re-la.tar.zst
RELA_PAYLOAD="$(cygpath -aw dist/re-la.tar.zst)" cargo build --release --locked -p rela-launcher
cp target/release/re-la-launcher.exe dist/re-la.exe
# it runs before anything is unpacked: nothing but Windows' own DLLs
if ldd dist/re-la.exe | grep -i ucrt64; then echo "dist/re-la.exe loads MSYS2 DLLs (above)"; exit 1; fi
ls -l dist/re-la.exe
