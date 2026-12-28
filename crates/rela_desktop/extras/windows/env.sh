# What a cargo build of the app needs in MSYS2 UCRT64; sourced by package.sh and by CI's Windows tests, so both build alike.
# libmpv unpacked to $LIBMPV (see package.sh).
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
