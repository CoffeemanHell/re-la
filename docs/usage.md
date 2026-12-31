# Using re-la

The interface is in Turkish; button names are given here as you see them.

## Sign in

Enter your Navidrome address (e.g. `https://music.example.com`), user name and password. The password is not saved; re-la keeps a token and signs in automatically next time.

## Listening together

Click the button at the top right that says who is online (**… kişi çevrimiçi**, or **Yalnız** when nobody is) and press **Dinle** (listen) next to someone. You hear what they play, at the same second. **Ayrıl** (leave) goes back to playing on your own.

This needs the relay on the server ([relay/README.md](../relay/README.md)). Without it, re-la is a normal player.

## The DJ

With **DJ modu** on (Settings → DJ; on the desktop also the **DJ** button in the player bar, on Android the ⋯ menu on Now Playing), re-la keeps the queue going. Navidrome's similar songs are the backbone, in Navidrome's order; the DJ only bends that order gently: towards the language and the genres that are playing (related genres such as Hard Rock and Heavy Metal count as near), towards what this sitting liked, towards songs that sound alike and share mood tags with what plays, and away from jumps in tempo and energy between one song and the next. It also keeps to the tempo and energy of the last song you chose yourself, so a calm evening stays calm; to change direction, play or add a song. Tempo, energy and what a song sounds like come from re-with's analysis of each song (Navidrome's BPM tags when there is none); a song whose tempo wanders (it is measured in 30-second sections) is held less to it. Mood tags are Navidrome's, word by word; a song without any counts as Energetic or Mellow when its energy is clearly high or low and the library uses those words. Nothing is remembered between sittings, and nothing is kept on the server; "played lately" is Navidrome's own play date.

- **Skips:** early skips push the sitting away from a song; a few in a row mean you are looking for something else, and the DJ's upcoming picks make way. It then tries other genres and artists, but still near the energy of your own last song: skipping calm songs is not asking for loud ones. (The energy is only held with **Geçiş yumuşaklığı** above 0, and for songs re-with has analyzed.)
- **DJ durumu** (DJ state, in Settings → DJ): the songs the DJ weighed for its last pick, best first, with each score's parts: Navidrome's "similar", fit with this sitting, genre, language, flow (tempo and energy), feel (sounds alike, shares moods), played lately. The picked ones stand out, numbered in playing order.
- **Batches:** when fewer than 2 songs are left ahead, the DJ adds a batch that follows on from the last song in the queue. Navidrome's similar songs are asked for your own last song (the one you chose, not a DJ pick) and the last song queued by turns, so similar of similar does not walk away from what you chose. Similar songs far from your song's genre, or from where the music is now, count less, and being near your song's genre counts in the genre part; language and genre stay anchored to what you actually heard.
- **Song and artist radio:** with the DJ on, a radio plays the song (for an artist, one of their songs) and the DJ goes on from there. With the DJ or **Otomatik devam** off, or while the current song repeats, it is Navidrome's list of up to 50 similar songs as it comes.
- **Settings:** three. **Dil bağlılığı** (how strongly to stay in the language that plays; 0 takes Navidrome's mix as it comes), **Geçiş yumuşaklığı** (how little tempo and energy may jump; high makes a loud song after a calm one much less likely) and **Her seferde eklenen** (songs per batch: 1, 3, 5, 10 or 20; fewer keeps the queue closer to what you hear). **Varsayılanlara dön** puts them back.

## SUB/WAVE radio

If a radio station in Navidrome is a [SUB/WAVE](https://www.getsubwave.com) station, re-la shows what is on air: the real track and cover, the DJ and show, lyrics, the upcoming tracks, a heart button and a request button.

Add the station in Navidrome (Radio → add). The stream URL is enough: re-la asks the stream's own address (`https://radio.example.com/api/now-playing`) whether it is SUB/WAVE. If the SUB/WAVE site lives elsewhere, put its address in **Home page URL** and that is asked instead.

- **Stream URL:** `https://radio.example.com/stream.flac?auth=PASSWORD` (the `?auth=` part only for a private station; `https://user:PASSWORD@radio.example.com/stream.mp3` works too)
- **Home page URL:** optional

The password is sent only to the lyrics endpoint, as a header. Without it, lyrics say **Parola gerekli** (password needed). Other stations work as before.

While a SUB/WAVE station plays, the Now Playing panel has **Sözler** (lyrics) and **İstek** (request a song, with the upcoming tracks below), and the bar at the bottom shows how far into the track the station is. The bar follows what you hear when the station reports its stream buffer (`bufferSeconds`); a station that does not can run a few seconds ahead.

In the **listen together** window, someone on a radio station shows as `📻 Station · Title · Artist`. This needs the updated relay on the server; with an older relay the list shows the song the person's queue is paused on.

The line at the bottom of Now Playing shows what the stream is, as mpv decodes it, for any radio station: codec, sample rate, channels and bitrate (for example `FLAC · 44,1 kHz · stereo · 890 kbps`). Parts mpv does not know yet are left out.

While a SUB/WAVE station plays, re-la also tells Navidrome what is on air for **your** account, like it does for songs: it shows as now playing (so a Discord presence plugin on the server picks it up) and the play counts once half of the track (at most 4 minutes) was heard. SUB/WAVE has its own Navidrome user, so the counts do not add up twice. A track you tuned in to half way through is shown but not counted. The settings that switch reporting and scrobbling off for songs switch it off here too.

Hearts and requests go out from your own connection, so they are counted for you, not for the person you listen with.

## Discord

With **Discord'da göster** on (Settings → Scrobble; off by default, desktop only) the Discord app on the same computer shows what you play: cover, song, artist, album and a time bar. While paused it says so, with the place in the song. While listening together it says how many you are, never who. A radio station shows by its name, a SUB/WAVE station with the real song. It goes away when the queue ends, when you switch it off and when you quit re-la.

- **Nothing shows:** Discord must be the desktop app, not the browser, with its activity sharing on (User Settings → Activity Privacy). Vesktop and Equibop need **Rich Presence** switched on in their own settings; it is off at first. A Discord opened after re-la is found within 15 seconds; changes show within a few.
- **The re-la logo or a question mark in place of the cover:** Discord loads the cover from your Navidrome, so the server must be reachable from the internet (`ND_BASEURL` set to its public address when it is behind a proxy). Discord asks from Google Cloud as `Discordbot`: a firewall that blocks data centers or bots has to let `/share/img/*` through. The link holds the server's address and a signature for that one picture, not your login.
- **The song shows twice:** Navidrome's own Discord plugin is on too; keep one.

## Without the server

With a size limit set (settings, **Önbellek**; on Android **Veri ve depolama**) re-la keeps songs on disk: the next ones in the queue (**Önden inen** says how many) and each song that counted as played. When the limit is reached, the one not heard for the longest time goes. If the server can't be reached at start, re-la opens with the last queue and plays the songs it has; it keeps trying to connect. Plays made meanwhile are not counted on the server. A song you jump to yourself is loaded twice, once for playing and once for the disk.

## Gestures (Android)

- **Mini player:** pull it up (or tap) for the player; swipe the song left for the next one, right for the previous one.
- **Player:** pull it down to close it; swipe the cover for the next or previous song. The lyrics close the same way, and the back gesture always goes where the pull would.
- **A song row:** swipe right to add it to the end of the queue, left to play it next. Hold it (or an album, artist or playlist) for its menu, the same as ⋮.
- **Queue:** drag a row by its handle, past the edge too; swipe it aside to remove it.
- **Tabs:** each keeps its place. Tap the open one again to go back to its first page, then to its top; back from another tab leads to the library.

## Mouse and keyboard (desktop)

- **A song row:** a click selects it, a double click plays the list from it. Under the pointer its number becomes a play button, or pause when it is the song that plays. Right-click it for its menu.
- **The selected row:** ↑ and ↓, Page Up / Page Down and Home / End move the selection, Enter plays, Delete takes the song out of the queue or out of your own playlist, the Menu key (or Shift+F10) opens the menu.
- **Queue:** drag a row to its new place, past the edge too, or move the selected one with Alt+↑ / Alt+↓. After the coming songs were cleared, **Geri al** in the message brings them back.
- **Seek bar:** it shows the time under the pointer. In Default and Basic ← and → move it by 5 seconds once it was clicked.
- **Lyrics:** a click on a synced line plays from there. Scroll them and they wait a few seconds before they follow the song again.
- **Cover in the player bar:** opens Now Playing, and closes it again.
- **Search:** Esc or ✕ ends it and goes back to the page it started from.

## Transcoding (Android)

**Veri ve depolama** has a choice for Wi-Fi and for mobile data. With re-with (and its Navidrome account, see `relay/README.md`) it lists Navidrome's own transcoding profiles with their bitrates. Without it, it lists the formats the server says it can make (OpenSubsonic `transcoding`, recent Navidrome versions), with a slider for the bitrate; Navidrome also counts its built-in formats there, even when their profile was deleted. A server that can't tell leaves only **Orijinal**. A change applies from the next song on, and a song that is already at or under the bitrate comes as it is.

## Shortcuts

| Key | Action |
|---|---|
| Space | Play / pause |
| Ctrl+→ / Ctrl+← | Next / previous |
| Shift+→ / Shift+← | 5 seconds forward / back |
| Ctrl+↑ / Ctrl+↓ | Volume up / down |
| M | Mute |
| Ctrl+F | Search |
| Alt+← / Alt+→ | Back / forward |

They can be changed in the settings (**Klavye**).

Right-click a song, album, artist or playlist for more actions.

## Troubleshooting

- **Cannot connect:** open the address in a browser and check that Navidrome loads.
- **No button for who is online:** the relay is not installed or not reachable.
- **Closing the window quits:** switch on **Sistem tepsisi** in the settings to keep playing in the tray. Right-click the tray icon → **Çıkış** quits then.
- **Sound from the wrong device:** pick it in the settings, **Çalma** → **Ses çıkışı**.
