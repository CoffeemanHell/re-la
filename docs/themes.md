# Themes

Three themes are built in: **Default** (the system's Qt Quick Controls look with the pages in a top bar), **Nothing** (black and white, dot-matrix font, red accent) and **Basic** (the one a new install starts with, the same on every platform: Qt's Basic style, its own font and icons, the background and accent picked in the settings or taken from the system's colors, the queue at the window's right edge and the playing song on the left while browsing). Basic rounds Qt's Basic controls with its own copies in `basic/controls/`: each Basic file imports that folder after `QtQuick.Controls.Basic`, so its `Button`, `Slider` and the rest win.

On Windows every theme draws with KDE's Breeze: the app sets the `org.kde.desktop` style, the Breeze widget style and the Breeze icon theme, all shipped in the exe. On Linux the system's style and icons are used, as before. If a theme cannot load, re-la opens Default instead and says why at the bottom.

## Your own theme

Create a folder:

- Windows: `%APPDATA%\re-la\re-la\themes\<name>\`
- Linux: `~/.local/share/re-la/re-la/themes/<name>/`

For new colors and fonts, a `theme.json` is enough. Default takes its colors from the system, so base a colored theme on Nothing:

```json
{
  "name": "Purple",
  "base": "nothing",
  "bg": "#120d1a", "surface": "#1b1426", "surface2": "#261c36",
  "fg": "#f3eefc", "muted": "#9a8fb0", "line": "#2e2440",
  "accent": "#b388ff", "accentFg": "#120d1a",
  "radius": 14,
  "font": "Inter", "fontSize": 13,
  "fonts": ["fonts/Inter.ttf"]
}
```

`fonts` paths are relative to the theme folder.

To change the layout, copy a built-in theme folder (`crates/rela_desktop/themes/default/`, `nothing/` or `basic/`; `basic/` is whole only after a build, which makes the files listed in its `.gitignore` from `default/`). A theme may `import org.kde.kirigami` when KDE's Kirigami is installed. `Main.qml` draws the window and each page is its own file (`HomePage.qml`, `AlbumPage.qml`, `NowPlayingPage.qml`, ...).

A theme only draws. What a page loads and does lives once, in `crates/rela_desktop/themes/shared/`, and is built into the app, so a copied theme finds it from any folder with `import shared`:

```qml
import shared

ArtistData {          // artist, topSongs, similar, load(), radio() ... come from shared/ArtistData.qml
    id: root
    scroller: flick   // the page's list or Flickable: its place is kept for back / forward
    Flickable { id: flick; /* the drawing */ }
}
```

- `…Data` (`AlbumData`, `PlaylistData`, `SearchData`, ...): one per page. `LyricsData` is the same for the lyrics of Now Playing.
- `Navigation`: the page history behind the window's `go`, `back`, `forward`.
- `SongItem`: what a song's row does (select, play, keys, menu, dragging in the queue). A theme's row is a `SongItem` with its drawing in it; it reads `current`, `sounding`, `selected`, `hovered` and `lifted`. `SongList` is a `ListView` for such rows that keeps its place when its songs change: set `songs`, not `model`. `QueueList` is the queue: it follows the playing song and lets rows be dragged.
- `ItemActions`, `Favorite`, `Rating`: what a menu, a heart and the stars do.
- `ThemeColors`: two colors (background, accent) into a readable set (text, muted, surfaces, lines, the accent in use and the text on it); Basic fills its window palette from it.
- `SettingsTable`: the settings window's pages and rows, with their texts, limits and what they set. A theme draws one component per `kind` of row (the kinds are listed at the top of the file), so a new setting shows up in every theme by itself. A theme may leave a row out by its `key` and add pages of its own, as Basic does with `LookPage.qml`.
- `Shortcuts` (the keyboard shortcuts, the user's or the standard ones: `Shortcut { sequences: Shortcuts.sequences("keyNext") }`) and `KeyCapture` (takes new keys for one).
- `Columns` (the track table's columns) and `Util` (`shuffled`, `fileName`, `icon`, `length`; `queue(songs, window)` and `clearUpcoming(window)`, which say what they did; `seekBy`, `volumeBy`, `mute`).
- Write icons as `icon.name: Util.icon("radio")` (it gives the name back as it is). On Linux the name comes from the system's icon theme, on Windows from the Breeze icons in the exe.

A new feature goes into `shared/` first; each theme then adds only how it looks.

## What QML can use

The app is the `Rela` module: `import Rela` gives the singletons `Player`, `Sync`, `Subwave` and `App` (see `crates/rela_desktop/`), typed, so `qmllint` checks a theme against them.

- `Player`: queue, current song, settings and commands. The full list is the `qproperty` and `qinvokable` lines in `crates/rela_desktop/src/player.rs`, plus the functions in `crates/rela_desktop/qml/Player.qml` (`ask`, `play`, `add`, `setOption`, `download`). The most used:
  - `Player.ask(page, name, args, r => ...)`: what a page shows or does, by name; the names are [below](#what-a-page-asks-for). `r` is the answer, or `null` when it failed. It is dropped when `page` is gone by then.
  - `Player.queueLength`: the number of songs in the queue. Use it instead of `Player.queue.length`: each read of `Player.queue` copies every song.
  - `Player.play(songs, i)`, `Player.add(songs, where)` (`0` now, `1` next, `2` last).
  - `Player.shuffle`, `Player.repeat` (`0` off, `1` all, `2` one), `Player.dj`, `Player.bitrate`. `Player.waveform` and `Player.waveformRms` (0..1) are the current song's levels from the relay, empty until they come or when the relay has none.
  - `Player.options` and `Player.setOption(name, value)`: the names `Player.options` has, except `relayUrl` (the login goes to that address: it is set in the settings file) and `autoUpdate` (see below).
  - `Player.onRefused`: the last command was not carried out, or not in full: a full queue takes the songs that still fit (`Player.status` says why).
  - `Player.online`; `Player.offline`: no server, but songs of the queue are on disk: show the player, not the login page.
  - `Player.audioDevices` (`[{name, description}]`, after `Player.refreshAudioDevices()`), `Player.cacheBytes`, `Player.clearSongCache()`.
- `Sync`: the relay connection (online users, following, listeners).
- `Subwave`: the SUB/WAVE station that is playing (`active`, `now`, `coverUrl`, `elapsedMs`, `lyrics`, `request`, `like()`, `sendRequest(text, name)`). The full list is in `crates/rela_desktop/src/subwave.rs`.
- `App` (`crates/rela_desktop/src/app.rs`):
  - `App.theme`: the `theme.json` contents, plus `App.theme.dir` for the folder's address.
  - `App.themeNames`: the theme folders. `App.themeTitles[folder]` is the `name` from that theme's `theme.json`, shown in the settings.
  - `App.openLogin()`, `App.openUpdates()`: ask for the app's own login window and its window for the permission to update.
  - `App.buildDate`: when the app was built, as text (`12.11.2026 14:05`, UTC). `App.trayAvailable`: the desktop has a tray.
- The window (`ApplicationWindow.window`): `go`, `back`, `notify(text, action, run)` (a short message; `action` is the text of a button on it that calls `run`, as **Geri al** does), `confirm`, `menu(type, item, options)` (`options.at`: the item to open the menu under when it was not asked for with the mouse, `options.queueIndex`: the song's place in the queue), `info(songId)`, `download(item, type)`, `openSettings(category)`.
- Text from outside (song, artist and user names, ...): set `textFormat: Text.PlainText`, as `Plain.qml` (Default) and `Mono.qml` (Nothing) do. A bare `Text` or `Label` reads a tag in a name as HTML, and an `<img>` there fetches from anywhere.
- Cover art: `Image { sourceSize: Qt.size(256, 256); source: "image://cover/" + song.coverArt }`. The app downloads it, so no address with the Navidrome token in it is needed. Always give `sourceSize`, and have it set before `source` (the built-in `Cover.qml` does): without it the server's full-size original is downloaded and decoded, tens of MB per cover.

**The login and the permission to update are not a theme's.** Their windows are the app's own (`qml/Gate.qml`) and run in a second QML engine, so a password never passes through a theme's code and no theme switches updates on or off. They keep the system's look with every theme. The login window opens by itself when no one is logged in; a theme shows `Player.status` and a button for `App.openLogin()`. `Player.login` no longer exists: an older theme's own form does nothing, take it out. This does not make every theme safe. A theme is code that runs as you: it can read and write your files, the settings file with your Navidrome token included, and it can draw a form of its own and send what is typed there. So install only themes you trust and type your password only in the window titled "re-la: login".

`Player.get` and `Player.set` (a Subsonic call by its method) no longer exist: an older theme that uses them opens, but those pages stay empty. Take the page's data from its `…Data` type in `shared/`, or ask for it by name.

**A theme written for an older re-la** (with `player.`, `theme.`, ... and no `import Rela`) no longer loads: those lowercase names were removed. To update it, add `import Rela` to each file and write `Player.` for `player.`, `Sync.` for `sync.`, `Subwave.` for `subwave.`, and `App.theme.` for `theme.` (likewise `App.themeNames`, `App.themeTitles`, `App.trayAvailable`, `App.buildDate`). Until then re-la opens the default theme instead and says why at the bottom.

### What a page asks for

The Rust core knows the server; themes and the Android app ask it by name (`crates/core/src/player/library.rs`). Songs, albums, artists and playlists come with the server's own keys (OpenSubsonic). The `…Data` types ask for all of this already.

| Name | Arguments | Answer |
|---|---|---|
| `albums` | `order` (`newest`, `recent`, `frequent`, `random`, `highest`, `alphabeticalByName`, `alphabeticalByArtist`, `byYear` with `descending`), or `starred: true`, or `genre`; `offset`, `size` (60) | `{items, more}` |
| `tracks` | `offset` | `{items, more}`: every song, 100 at a time |
| `album` | `id` | `{album, songs, genres, multiDisc}` (`genres`: names) |
| `artist` | `id` | `{artist, albums}` |
| `topSongs` | `artist` (the name) | songs |
| `artistInfo` | `id` | `{bio, similar}` |
| `artists` | | artists, each with its `letter` |
| `genres` | | `{value, albumCount, songCount}` each, sorted |
| `favorites` | | `{songs, albums, artists}` |
| `search` | `text` | `{songs, albums, artists}` |
| `playlists` | | playlists, each with `mine` |
| `playlist` | `id` | `{playlist, songs, mine}` |
| `stations` | | stations, with `originUrl` in place of the stream's address (it can hold a password) |
| `lyrics` | `id` | `{synced, offset, lines}` (see `crates/core/src/lyrics.rs`) |
| `songInfo` | `id` | `{key, value}` rows, those the song has |
| `play` | `kind`, `item`, `how` | `true` |
| `clearUpcoming` | | the songs that went: all after the playing one. While following someone it comes once their queue has changed |
| `star` | `kind` (`song`, `album`, `artist`), `id`, `on` | `true` |
| `rate` | `id`, `rating` (0 to 5) | `true` |
| `share` | `id` | `{url}` |
| `playlistNew` | `name`, and `kind`, `item` for the songs in it | `true` |
| `playlistAdd` | `id`, `kind`, `item` | `true` |
| `playlistRemove` | `id`, `index` | `true` |
| `playlistRename` | `id`, `name` | `true` |
| `playlistDelete` | `id` | `true` |

`kind` and `item` name songs: `song` (`item` is the whole song), `album`, `playlist`, `artist` (all albums by year), `artistTop`, `genre` (random songs, `item: {name}`), `songRadio`, `artistRadio`, `queue` (no `item`). `how`: `""` in place of the queue, `"shuffle"` the same in random order, `"now"`, `"next"`, `"end"` into the queue.

`WindowSize { id: geo; window: win }` keeps the window's size between runs: bind `width`, `height` and `visibility` to its `w`, `h` and `max`, and set `geo.ready = true` when the window is complete (see `themes/default/Main.qml`).

Available modules: `QtQml.Models`, `QtQuick`, `QtQuick.Controls`, `QtQuick.Controls.Basic`, `QtQuick.Layouts`, `QtQuick.Effects`, `QtQuick.Dialogs`, `QtCore`.

To work on a theme without a server, run it with sample songs:

```bash
re-la --demo --theme=<name>
re-la --demo --settings --theme=<name>   # opens with the settings window
```

If a theme fails to load, the previous one stays and the error is shown at the bottom.
