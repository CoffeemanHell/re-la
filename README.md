# re-la

A small native music player for [Navidrome](https://www.navidrome.org/) that lets people listen to the same song at the same time. Built with Qt 6 (QML) and libmpv. Runs on Windows, Linux and Android.

## Download

Get the latest build from [Releases](../../releases). re-la was called Nsync: on the first start it takes over Nsync's login, settings and queue.

- **Windows:** `re-la-*-windows-x64.exe`. Put it anywhere and run it; nothing to install. The first start of each version unpacks the app once to `%LOCALAPPDATA%\re-la\app` (a few seconds); each start removes the older versions there that are not running. Your login and settings from the older single-exe versions come over on the first start. It keeps itself up to date: a new release downloads from GitHub in the background, takes the exe's place (under the same file name) and runs from the next start; Settings → About turns that off.
- **Linux (Fedora):** `sudo dnf copr enable coffeeicus/re-la && sudo dnf install re-la`; new versions then come with the system's updates. Or `re-la-*-fedoraNN-x86_64.rpm`, built for that Fedora release: `sudo dnf install ./re-la-*.rpm`. It uses the system Qt and libmpv, so it follows your desktop theme. Other distros: build from source (below).
- **Android:** `re-la-*-android-arm64.apk`, for Android 15 or newer on 64-bit ARM.

## Build on Linux

Requires Qt 6.11.2+ (with Qt Widgets and the Qt.labs.platform QML module), libmpv from mpv 0.41 or newer, and Rust (cargo, rustc 1.89+). Qt Linguist tools (`lrelease`, Fedora `qt6-linguist`) add the English translation; without them the build is Turkish only. The first build needs the network (it fetches the Rust crates).

```bash
cargo build --release --locked -p rela_desktop
./target/release/re-la
```

## Build on Windows

In the MSYS2 UCRT64 shell, with the packages and libmpv listed at the top of
[`package.sh`](crates/rela_desktop/extras/windows/package.sh):

```bash
LIBMPV=/c/libmpv bash crates/rela_desktop/extras/windows/package.sh
```

The portable exe is `dist/re-la.exe`; the folder it carries is `dist/re-la/`.

## Android

The Android app shares the player and listening together with the desktop (the Rust core) and has its own Material 3
screens. To build it yourself, see [Development](docs/development.md#android).

## Listening together

Listening together needs the relay running next to Navidrome. See [relay/README.md](relay/README.md). Without the relay, re-la works as a normal player.

## More

- [Using re-la](docs/usage.md)
- [Themes](docs/themes.md)
- [Development](docs/development.md)
- [Roadmap](docs/roadmap.md)

## Thanks

re-la is inspired by [Navic](https://codeberg.org/paige/Navic) and [Supersonic](https://github.com/supersonic-app/supersonic).

## License

re-la and re-with are free software under the [GNU AGPL 3.0](LICENSE) (`AGPL-3.0-only`). Parts by others keep their own license:

- The Android icons (`android/app/src/main/res/drawable/`, all but `ic_launcher_*`) are Google's [Material Symbols](https://github.com/google/material-design-icons), without their tint; `pause_to_play.xml` animates two of them: [Apache-2.0](LICENSES/Apache-2.0.txt).
- The fonts Doto and Space Mono (`crates/rela_desktop/themes/nothing/fonts/`): SIL Open Font License, its text next to them.

libmpv and FFmpeg are [GPL](LICENSES/GPL-3.0.txt)/LGPL, and Qt is [LGPL-3.0](LICENSES/LGPL-3.0.txt); the Windows exe includes them (they are in the folder it unpacks). Their sources: [mpv](https://github.com/mpv-player/mpv), [FFmpeg](https://ffmpeg.org/), [the libmpv build](https://github.com/shinchiro/mpv-winbuild-cmake), [Qt and the other DLLs, as MSYS2 builds them](https://github.com/msys2/MINGW-packages).
