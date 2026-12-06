# re-with

A small server next to Navidrome. It lets re-la users listen together (WebSocket), and it works out every song's
waveform and sound (tempo, key, energy) once, so the apps draw the seek bar's waveform without decoding anything
and the DJ can keep the flow from one song to the next.

- It does not change Navidrome.
- Listening together has no accounts of its own: it checks each user with a Navidrome `ping`. Tokens stay in memory
  only for that check and are never stored or logged. Its state is RAM only.
- Waveforms and sounds (optional, below) are files on disk, one each per song.

## Waveforms

re-with follows Navidrome's library scans: after each scan (and at start) it downloads every song without a current
waveform from Navidrome, decodes it with ffmpeg at its own sample rate (as many songs at once as there are cores, `nice 19`) and keeps 4096
peaks and RMS values (about 8 KB per song: 50,000 songs take about 400 MB). Songs gone from the library lose theirs.
Apps fetch them from `<navidrome-url>/re-with/waveform/<song id>` with their Subsonic login in headers; each request
asks Navidrome whether that user can see the song.
`<navidrome-url>/re-with/manifest` (a POST of `{"etag": ""}`) lists every song the caller sees that has a waveform, a sound or a gain,
as `{id: hash}` (the first 8 bytes of a SHA-256, 16 hex digits, of the waveform's hash, the sound's text and the gain's text);
posting the answer's etag back gives only the etag while nothing changed. `<navidrome-url>/re-with/package` (a POST of up to 1,000
song ids) gives those songs whole in one answer, zstd-compressed when asked for: per song the id, the waveform body, the sound's and the
gain's JSON text, and at the end the SHA-256 of all of it. Apps keep a copy against the manifest: they ask only for the songs whose hash
differs or that they lack, check the answer and each song against its hash, and drop what the manifest no longer lists.

In the same pass (the song is downloaded once) a second decode, stereo at 22,050 Hz, gives the song's sound: tempo
(onset autocorrelation with a harmonic comb, refined to 0.1 BPM), key (chroma against Temperley's profiles, as a
Camelot number), EBU R128 loudness, and an energy figure for the whole song and its first and last 30 s. It is one
line of text per song (`<id>.snd`, a few dozen bytes); a new version of the analysis makes them again. Apps post the
song ids they know to `<navidrome-url>/re-with/sounds` with their login in headers and get those songs' sounds back
as JSON (`{"id": [bpm, camelot, energy, intro, outro]}`; up to 50,000 ids and 8 MiB a request). A song not yet
analysed, or with nothing to hear in it, is left out of the answer: ask again later. Checked against the BPM tags of 307 real songs: 77 % within
4 %, 87 % counting half and double time (the tags come from another analyzer and are not always right either).

Each song's loudness (BS.1770 / EBU R128, true peak) is kept too (`<id>.lu`); `<navidrome-url>/re-with/gains` gives
each posted song's own gain and its album's to -18 LUFS, held under -1 dBTP. `<navidrome-url>/re-with/library`
(a POST of `{"etag": ""}`) gives every sound and gain of the songs the caller sees in one answer, zstd-compressed when
the app asks for it (about 1 MB for 7,500 songs); posting that answer's etag back gives only the etag while nothing
changed. `/sounds`, `/gains` and `/library` answer only for songs the caller's own login lists in Navidrome (walked
with search3 and kept for 5 minutes), so a user who sees some libraries learns nothing of the others.

To turn it on:

1. Install ffmpeg (`apt install ffmpeg`; Navidrome usually has it already).
2. In Navidrome, make a user for re-with (not an admin) that can see every library. Downloads must be allowed
   (`EnableDownloads`, on by default).
3. Put its password in a file only root can read:
   ```bash
   sudo install -d -m 700 /etc/re-with
   sudo install -m 600 /dev/stdin /etc/re-with/navidrome-password   # type the password, then Ctrl-D
   ```
4. The unit in `deploy/` reads it as a systemd credential and keeps the waveforms in `/var/lib/re-with/waveforms`.
   Without the folder, user or password re-with runs without waveforms and logs `waveforms off: <what is missing>`.

The first pass over a big library takes hours; listening together works meanwhile.

## Transcoding profiles

With the same account, re-with also tells the apps which transcoding profiles Navidrome has
(`<navidrome-url>/re-with/transcodings`, format and bitrate only, for logged-in users). Only Navidrome's web API lists
them, so re-with signs in there with its own user and password, at `NAVIDROME_URL`.

## Build

Requires Rust 1.89+ and a C compiler; the tests need ffmpeg. The relay is part of the Cargo workspace at the repo root, so build it from
there (it shares its message types with the app through `crates/proto`):

```bash
cargo build -p re-with --release
sudo install -m 755 target/release/re-with /usr/local/bin/
```

For an ARM64 server (Debian 13 or any glibc 2.39+), CI builds it: every `relay` run on `main` publishes a GitHub
release `re-with-v<version>` with `re-with-aarch64` and its `.sha256` (not marked latest: that is the app's).

## Versions and updates

`re-with --version` prints the version: `0.2.57` is `relay/Cargo.toml`'s major.minor and the CI run that built it, so
newer builds always count up (a local build says `0.2.0-dev`). `re-with status` shows it in its first line.

`re-with update` (as root) installs the newest release if it is newer than the running one: it checks the sha256,
that the new binary runs and names the expected version, keeps the old one as `/usr/local/bin/re-with.prev`, restarts
`re-with` and waits for it to answer with the new version; otherwise it puts the old one back and restarts again.
While a listen-together session is on, or re-with runs but does not answer, it waits for the next run (`--force` does not; a restart drops every session,
apps reconnect in seconds). The timer runs it every hour:

```bash
sudo cp deploy/re-with-update.service deploy/re-with-update.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now re-with-update.timer
journalctl -u re-with-update   # what each run did
```

It trusts GitHub over HTTPS and the release's own sha256 (which catches a broken download, not a forged release).

## Install (systemd + Caddy)

```bash
sudo cp deploy/re-with.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now re-with
```

Add `deploy/Caddyfile.snippet` to your Navidrome site block in the Caddyfile, then restart Caddy. re-la connects to `<navidrome-url>/re-with` by default.

## Status

On the server, `sudo re-with status` shows what re-with is doing on a full-screen terminal view (ratatui), redrawn
every second (q, Esc or Ctrl-C quits): the analysis pass (done / total, how many songs need a waveform, a sound and a
loudness measurement, the songs being worked on and their step: download, sound, waveform or loudness; rate and time
left, errors, what is on disk), Navidrome's scan, and how many people are listening together (counts only). It reads
the unix socket `/run/re-with/status.sock` (the unit's `RuntimeDirectory`), never a TCP port, so nothing of it reaches
the internet. Piped or with `--once`, it prints plain text once. `STATUS_SOCKET` points it elsewhere.

`re-with --help` lists the commands, their options and the settings below.

## Settings

| Variable | Default | Meaning |
|---|---|---|
| `NAVIDROME_URL` | `http://127.0.0.1:4533` | Navidrome address used to check logins |
| `LISTEN` | `127.0.0.1:4534` | Address the relay listens on |
| `WAVEFORM_DIR` | (none) | Waveform folder; unset: no waveforms |
| `NAVIDROME_USER` | (none) | re-with's own Navidrome user, for waveforms |
| `FFMPEG` | `ffmpeg` | ffmpeg to decode with |
| `ANALYZE_WORKERS` | cores | Songs analysed at once; fewer leaves more CPU free while a first pass runs |
| `RUNTIME_DIRECTORY` | (set by systemd) | The status socket goes here; unset: no status |

The password of `NAVIDROME_USER` is the systemd credential `navidrome-password` (`$CREDENTIALS_DIRECTORY`), never a
variable.

## Test

```bash
cargo test -p re-with -p rela-proto
```
