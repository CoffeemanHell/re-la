package app.rela.ui

import android.os.SystemClock
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonGroup
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilledTonalIconToggleButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconButtonShapes
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Surface
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxState
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.rela.R
import app.rela.core.Lyrics
import app.rela.core.Rela
import app.rela.core.Song
import app.rela.core.json
import app.rela.core.listOf
import app.rela.core.text
import app.rela.playback.queueSong
import app.rela.plural
import app.rela.str
import app.rela.ui.library.Action
import app.rela.ui.library.ActionSheet
import app.rela.ui.library.Anew
import app.rela.ui.library.Fav
import app.rela.ui.library.ItemMenu
import app.rela.ui.library.askObj
import app.rela.ui.library.canControl
import app.rela.ui.library.load
import app.rela.ui.library.rememberFav
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import uniffi.rela.PlayerState
import uniffi.rela.SubwaveState
import uniffi.rela.Wave

/** m:ss (h:mm:ss past an hour). */
fun clock(seconds: Double): String {
    val t = seconds.coerceAtLeast(0.0).toLong()
    val (h, m, s) = Triple(t / 3600, t / 60 % 60, t % 60)
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** "FLAC · 44.1 kHz · 891 kbps": the file as the server describes it, the bitrate mpv/ExoPlayer measured if any. */
fun format(song: Song, bitrate: Long): String {
    val kbps = if (bitrate > 0) bitrate else song.num("bitRate").toLong()
    val sr = song.num("samplingRate")
    return listOfNotNull(
        song.suffix.uppercase().ifEmpty { null },
        if (sr > 0) "${(sr / 1000).toString().removeSuffix(".0")} kHz" else null,
        if (kbps > 0) "$kbps kbps" else null,
    ).joinToString(" · ")
}

/** What the spectrum says of a lossless file's source (re-with's cutoff): " · 16.1 kHz üstü boş: kayıplı kaynak". */
@Composable
fun source(song: Song, cutoff: Int): String {
    if (cutoff <= 0 || !LocalLook.current.sourceCheck || !Regex("flac|wav|aiff?|ape|wv|dsf|dff|tta", RegexOption.IGNORE_CASE).matches(song.suffix)) return ""
    val khz = "%.1f".format(java.util.Locale.ROOT, cutoff / 1000.0)
    val up = song.num("samplingRate") > 50000 && cutoff >= 20000
    return " · " + stringResource(if (up) R.string.source_upsampled else R.string.source_lossy, khz)
}

/** The player page, in the cover's colors when that setting is on. */
@Composable
fun NowPlaying() {
    val st by Rela.player.collectAsStateWithLifecycle()
    val queue by Rela.queue.collectAsStateWithLifecycle()
    val sw by Rela.subwave.collectAsStateWithLifecycle()
    val s = st ?: return
    val station = json(s.stationJson)
    val cover = if (station.isNotEmpty()) (if (sw?.active == true) json(sw!!.nowJson)["id"].text() else "") else queueSong(s, queue)?.coverArt ?: ""
    CoverTheme(cover) { Surface(Modifier.fillMaxSize()) { Player() } }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Player() {
    val st by Rela.player.collectAsStateWithLifecycle()
    val queue by Rela.queue.collectAsStateWithLifecycle()
    val s = st ?: return
    val song = queueSong(s, queue)
    val station = json(s.stationJson)
    val sw by Rela.subwave.collectAsStateWithLifecycle()
    val live = station.isNotEmpty() && sw?.active == true // a SUB/WAVE station: its DJ, lyrics, heart and requests
    val now = if (live) json(sw!!.nowJson) else null
    // not saved: when Android makes the app anew the player starts closed, and these would be open on their own
    val lyrics = remember { LayerState(false) }
    val scope = rememberCoroutineScope()
    val player = LocalPlayer.current
    var sheet by remember { mutableStateOf(false) }
    var request by remember { mutableStateOf(false) }
    var fade by remember { mutableStateOf(false) }
    val hasLyrics = live || (song != null && station.isEmpty())
    // one favourite state for ☆ and the ⋯ menu
    val songFav = if (song != null && station.isEmpty()) rememberFav("song", song.json) else null
    val showLyrics: () -> Unit = { scope.launch { lyrics.move(true) } }
    val ctl = canControl() // following without control: the host decides
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Grip()
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            // shortcut: the track's cover from this Navidrome by its subsonic id; a station on another server shows
            // none. Ask that server when one should
            val onCover: (() -> Unit)? = when (LocalLook.current.coverTap) { // Settings → Çalan ekran
                "lyrics" -> if (hasLyrics) showLyrics else null
                "queue" -> if (station.isEmpty()) ({ sheet = true }) else null
                else -> null
            }
            Covers(song, queue, s.index.toInt(), ctl, now, onCover)
        }
        Column(Modifier.padding(horizontal = 24.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Titles(song, station, now, sw, Modifier.weight(1f))
                Heart(sw.takeIf { live }, songFav)
                More(song.takeIf { station.isEmpty() }, songFav, live, s.dj, onFade = { fade = true }, onRequest = { request = true })
            }
            // the relay's waveform of this song; a new song drops the old one (the effect of the old id is cancelled)
            val waveId = song?.id.orEmpty()
            var wave by remember(waveId) { mutableStateOf<Wave?>(null) } // a new song: none at once, not the last one's
            LaunchedEffect(waveId) {
                wave = null
                Rela.connected()
                if (waveId.isNotEmpty()) wave = Rela.core?.waveform(waveId)
            }
            if (station.isEmpty() && s.duration > 0) SeekBar(s, waveId, wave, ctl)
            val info = if (station.isNotEmpty()) s.streamInfo else song?.let { format(it, s.bitrate) + source(it, wave?.cutoff ?: 0) } ?: ""
            if (info.isNotEmpty() || s.signalPath.isNotEmpty()) Info(info, s.signalPath)
            Transport(s, ctl, skips = ctl && station.isEmpty())
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalIconButton({ scope.launch { player.move(false) } }, shapes = IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.ic_keyboard_arrow_down), str(R.string.close)) }
                Text(str(R.string.now_playing), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                FilledTonalIconButton(showLyrics, enabled = hasLyrics, shapes = IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.ic_lyrics), str(R.string.lyrics)) }
                FilledTonalIconButton({ sheet = true }, enabled = station.isEmpty(), shapes = IconButtonDefaults.shapes()) { Icon(painterResource(R.drawable.ic_queue_music), str(R.string.queue)) }
            }
        }
    }
    if (hasLyrics) Layer(lyrics) {
        Surface(Modifier.fillMaxSize()) {
            LyricsPage({ scope.launch { lyrics.move(false) } }) { if (live) LiveLyrics(sw!!) else Anew { LyricsView(song!!.id, s.position) } }
        }
    }
    if (sheet) QueueSheet(s, queue) { sheet = false }
    if (request && live) RequestSheet(sw!!, s.user) { request = false }
    if (fade) CrossfadeDialog(s.crossfade) { fade = false }
}

/** The bar on top of what can be pulled down, as on the sheets. */
@Composable
private fun Grip() = Box(Modifier.size(32.dp, 4.dp).background(MaterialTheme.colorScheme.onSurfaceVariant, CircleShape))

/** The lines over the whole page. Pull down the strip on top (or the lines, once at their start), ⌄ or back: the player. */
@Composable
private fun LyricsPage(onClose: () -> Unit, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding()) {
        Box(Modifier.fillMaxSize().padding(horizontal = 24.dp), contentAlignment = Alignment.Center) { content() }
        // takes the touch from the lines under it, so a pull here is the layer's
        Box(Modifier.fillMaxWidth().height(64.dp).pointerInput(Unit) {}) {
            Box(Modifier.align(Alignment.TopCenter).padding(top = 8.dp)) { Grip() }
            FilledTonalIconButton(onClose, Modifier.padding(12.dp)) { Icon(painterResource(R.drawable.ic_keyboard_arrow_down), str(R.string.close_lyrics)) }
        }
    }
}

@Composable
private fun BigCover(id: String, onClick: (() -> Unit)?) = Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
    val art = RoundedCornerShape(24.dp)
    Cover(id, 360.dp, Modifier.aspectRatio(1f).clip(art).then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier), art)
}

/** The song's cover, its neighbours a swipe away; of a station, the cover of what is on air. */
@Composable
private fun Covers(song: Song?, queue: List<Song>, index: Int, ctl: Boolean, now: JsonObject?, onClick: (() -> Unit)?) {
    if (song != null) SongPager(queue, index, ctl, spacing = 24.dp, sides = 24.dp) { BigCover(it.coverArt, onClick) }
    else Box(Modifier.padding(horizontal = 24.dp)) { BigCover(now?.get("id").text(), onClick) }
}

/** Title and artist; of a station, what is on air. */
@Composable
private fun Titles(song: Song?, station: JsonObject, now: JsonObject?, sw: SubwaveState?, modifier: Modifier) {
    val nav = LocalNav.current
    val player = LocalPlayer.current
    val scope = rememberCoroutineScope()
    fun go(to: Screen) { // under the player, which then goes down to it
        nav.open(to)
        scope.launch { player.move(false) }
    }
    Column(modifier) {
        Text(
            now?.get("title").text().ifEmpty { null } ?: song?.title ?: station["name"].text(),
            Modifier.clickable(enabled = station.isEmpty() && !song?.albumId.isNullOrEmpty()) { go(Screen.Album(song!!.albumId)) },
            style = MaterialTheme.typography.titleLarge, maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        Text(
            if (now != null) now["artist"].text() else if (station.isNotEmpty()) str(R.string.radio) else song?.artist ?: "",
            Modifier.clickable(enabled = !song?.artistId.isNullOrEmpty()) { go(Screen.Artist(song!!.artistId)) },
            style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        if (now != null) OnAir(now, sw!!.online)
    }
}

@Composable
private fun OnAir(now: JsonObject, online: Boolean) {
    val dj = now["dj"].text()
    if (dj.isNotEmpty()) Text(
        listOf("DJ $dj", now["show"].text(), "${now["listeners"].text().ifEmpty { "0" }} dinleyici").filter { it.isNotEmpty() }.joinToString(" · "),
        style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    if (!online) Text(str(R.string.no_connection), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.error)
}

/** ☆: the song's favourite; on SUB/WAVE ([sw]) the station's heart. */
@Composable
private fun Heart(sw: SubwaveState?, fav: Fav?) {
    if (sw != null) {
        FilledTonalIconToggleButton(sw.liked, { Rela.core?.subwaveLike() }, enabled = sw.likeEnabled && !sw.liked && sw.likeBlockedMs == 0L) {
            Text(if (sw.liked) "♥" else "♡", style = MaterialTheme.typography.titleLarge)
        }
    } else if (fav != null) {
        FilledTonalIconToggleButton(fav.on, { fav.toggle(quiet = true) }) {
            Icon(painterResource(if (fav.on) R.drawable.ic_star_fill else R.drawable.ic_star), str(if (fav.on) R.string.remove_favorite else R.string.add_favorite))
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SeekBar(s: PlayerState, songId: String, wave: Wave?, enabled: Boolean) {
    // the slider follows the core until the finger lifts, then seeks once
    val sl = remember(s.duration) { SliderState(0f, 0, 0f..s.duration.toFloat()) }
    var hold by remember { mutableStateOf<SeekHold?>(null) }
    if (!sl.isDragging) SideEffect {
        val h = hold
        val held = h != null && stillHeld(h, s.position, songId, SystemClock.uptimeMillis())
        if (!held) hold = null
        sl.value = (if (held) h!!.to else s.position).toFloat().coerceIn(0f, s.duration.toFloat())
    }
    val pos = sl.value.toDouble()
    Column {
        Slider(
            state = sl,
            onValueChange = { sl.value = it },
            enabled = enabled,
            onValueChangeFinished = {
                hold = SeekHold(sl.value.toDouble(), SystemClock.uptimeMillis(), songId)
                Rela.core?.seek(sl.value.toDouble())
            },
            track = {
                val progress = { (sl.value / s.duration.toFloat()).coerceIn(0f, 1f) }
                // the song's waveform; until it comes, or without the relay: waves while playing, flat while paused; switched off: flat
                val look = LocalLook.current
                if (wave != null && look.waveform) WaveTrack(wave, progress, colours = look.moodbar)
                else LinearWavyProgressIndicator(
                    progress = progress,
                    modifier = Modifier.fillMaxWidth(),
                    amplitude = { if (s.playing && look.waveform) 1f else 0f },
                )
            },
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock(pos), style = MaterialTheme.typography.labelMedium)
            Text(clock(s.duration), style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun Info(info: String, signalPath: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (info.isNotEmpty()) Surface(shape = CircleShape, color = MaterialTheme.colorScheme.surfaceContainerHigh) {
            Text(info, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (signalPath.isNotEmpty() && signalPath != info) {
            Text(signalPath, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Transport(s: PlayerState, ctl: Boolean, skips: Boolean) {
    val core = Rela.core
    // a button group: the pressed button widens and its neighbours give way; the play button is a circle
    // while paused and a rounded square while playing
    ButtonGroup(overflowIndicator = {}, modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly) {
        fun item(content: @Composable (MutableInteractionSource, Modifier) -> Unit) = customItem({
            val src = remember { MutableInteractionSource() }
            content(src, Modifier.animateWidth(src).align(Alignment.CenterVertically))
        }, {})
        item { src, m ->
            IconToggleButton(s.shuffle, { core?.setShuffle(it) }, modifier = m, enabled = ctl, shapes = IconButtonDefaults.toggleableShapes(), interactionSource = src) {
                Icon(painterResource(if (s.shuffle) R.drawable.ic_shuffle_on_fill else R.drawable.ic_shuffle), str(R.string.shuffle))
            }
        }
        item { src, m ->
            FilledTonalIconButton({ core?.prev() }, modifier = m.size(64.dp, 56.dp), enabled = skips, shapes = IconButtonDefaults.shapes(), interactionSource = src) {
                Icon(painterResource(R.drawable.ic_skip_previous_fill), str(R.string.previous), Modifier.size(32.dp))
            }
        }
        item { src, m ->
            val round = if (s.playing) 28.dp else 48.dp
            FilledIconButton(
                { core?.toggle() }, modifier = m.size(96.dp), enabled = ctl, interactionSource = src,
                shapes = IconButtonShapes(RoundedCornerShape(animateDpAsState(round).value), RoundedCornerShape(20.dp)),
            ) {
                Icon(playPausePainter(!s.playing), str(if (s.playing) R.string.pause else R.string.play), Modifier.size(44.dp))
            }
        }
        item { src, m ->
            FilledTonalIconButton({ core?.next() }, modifier = m.size(64.dp, 56.dp), enabled = skips, shapes = IconButtonDefaults.shapes(), interactionSource = src) {
                Icon(painterResource(R.drawable.ic_skip_next_fill), str(R.string.next), Modifier.size(32.dp))
            }
        }
        item { src, m ->
            IconToggleButton(s.repeat != 0L, { core?.setRepeat((s.repeat + 1) % 3) }, modifier = m, enabled = ctl, shapes = IconButtonDefaults.toggleableShapes(), interactionSource = src) {
                Icon(
                    painterResource(when (s.repeat) {
                        1L -> R.drawable.ic_repeat_on_fill
                        2L -> R.drawable.ic_repeat_one_on_fill
                        else -> R.drawable.ic_repeat
                    }),
                    str(R.string.repeat),
                )
            }
        }
    }
}

/** Now Playing's ⋯: crossfade and DJ (İstek on SUB/WAVE) first, then the song's own actions when a song plays. */
@Composable
private fun More(song: Song?, fav: Fav?, live: Boolean, dj: Boolean, onFade: () -> Unit, onRequest: () -> Unit) {
    val open = remember { mutableStateOf(false) }
    val extra: @Composable (() -> Unit) -> Unit = { close ->
        if (live) Action(str(R.string.send_request), R.drawable.ic_send) { close(); onRequest() }
        else {
            Action(str(R.string.crossfade_menu), R.drawable.ic_graphic_eq) { close(); onFade() }
            Action(str(R.string.dj_mode), R.drawable.ic_album_fill, checked = dj) { close(); Rela.core?.setDj(!dj) }
        }
        if (song != null) HorizontalDivider()
    }
    FilledTonalIconButton({ open.value = true }) { Icon(painterResource(R.drawable.ic_more_horiz), str(R.string.more)) }
    if (song != null && fav != null) ItemMenu("song", song.json, fav = fav, open = open, button = false, extra = extra)
    else ActionSheet(open) { extra(it) }
}

/** SUB/WAVE's lyrics of the track on air, following the station's clock. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun LiveLyrics(sw: SubwaveState) {
    val ly = remember(sw.lyricsJson) { Lyrics.read(json(sw.lyricsJson)) }
    when {
        ly.lines.isEmpty() && (sw.lyricsState == "loading" || sw.lyricsState == "retry") -> LoadingIndicator()
        ly.lines.isEmpty() -> Text(str(R.string.no_lyrics), color = MaterialTheme.colorScheme.onSurfaceVariant)
        else -> LyricLines(ly, sw.elapsedMs / 1000.0, seek = false)
    }
}

/** Ask the SUB/WAVE DJ for a song and follow the answer; what is coming up below. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RequestSheet(sw: SubwaveState, user: String, onDismiss: () -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf(user) }
    val req = json(sw.requestJson)
    val state = req["state"].text()
    val upcoming = json(sw.nowJson).listOf("upcoming")
    val labels = mapOf(
            "pending" to str(R.string.request_pending), "done" to str(R.string.request_done), "rejected" to str(R.string.request_rejected),
            "failed" to str(R.string.request_failed), "unknown" to str(R.string.request_unknown),
        )
    ModalBottomSheet(onDismiss) {
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(text, { text = it }, Modifier.fillMaxWidth(), placeholder = { Text(str(R.string.request_hint)) })
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(name, { name = it }, Modifier.weight(1f), placeholder = { Text(str(R.string.your_name)) }, singleLine = true)
                Button({ Rela.core?.subwaveRequest(text.trim(), name.trim()) }, enabled = text.isNotBlank() && state != "pending") { Text(str(R.string.send)) }
            }
            labels[state]?.let { Text(it, fontWeight = FontWeight.SemiBold) }
            val track = listOf(req["title"].text(), req["artist"].text()).filter { it.isNotEmpty() }.joinToString(" — ")
            if (track.isNotEmpty()) Text(track)
            req["queuePosition"].text().toIntOrNull()?.takeIf { it > 0 }?.let { Text(str(R.string.queue_position, it), color = MaterialTheme.colorScheme.onSurfaceVariant) }
            req["message"].text().takeIf { it.isNotEmpty() }?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            if (upcoming.isNotEmpty()) Text(str(R.string.up_next), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp))
        }
        LazyColumn {
            items(upcoming) { u ->
                ListItem(
                    headlineContent = { Text(u["title"].text(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    supportingContent = { Text(listOf(u["artist"].text(), u["requestedBy"].text()).filter { it.isNotEmpty() }.joinToString(" · ")) },
                )
            }
        }
    }
}

/** Crossfade seconds (0 off, up to 12): a dialog with a slider; 0 is gapless. */
@Composable
private fun CrossfadeDialog(seconds: Long, onDismiss: () -> Unit) {
    var v by remember(seconds) { mutableFloatStateOf(seconds.toFloat()) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (v.roundToInt() == 0) str(R.string.crossfade_off) else str(R.string.crossfade_length, plural(R.plurals.n_seconds, v.roundToInt()))) },
        text = { Slider(v, { v = it }, valueRange = 0f..12f, steps = 11, onValueChangeFinished = { Rela.core?.setCrossfade(v.roundToInt().toLong()) }) },
        confirmButton = { TextButton(onDismiss) { Text(str(R.string.ok)) } },
    )
}

/** A song's lyrics: synced lines follow the position and seek on tap; plain lyrics just scroll. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun LyricsView(songId: String, position: Double) {
    val l = load(songId) { askObj("lyrics", mapOf("id" to songId))?.let(Lyrics::read) }
    val ly = l.value
    when {
        ly == null && l.loading -> LoadingIndicator()
        ly == null -> Text(str(R.string.lyrics_failed), color = MaterialTheme.colorScheme.onSurfaceVariant)
        ly.lines.isEmpty() -> Text(str(R.string.no_lyrics), color = MaterialTheme.colorScheme.onSurfaceVariant)
        else -> LyricLines(ly, position, seek = canControl())
    }
}

/**
 * The lines, the current one bold and a third down the view, its sung words lit when it has word timing;
 * [seek]: a tap jumps there (not on a live station).
 */
@Composable
private fun LyricLines(ly: Lyrics, position: Double, seek: Boolean) {
    val cur = ly.lineAt(position)
    val word = ly.wordAt(cur, position)
    val list = rememberLazyListState()
    LaunchedEffect(cur) {
        if (cur < 0) return@LaunchedEffect
        // a slow glide to the next line while it is on screen; a seek far away jumps
        val item = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == cur }
        if (item != null) list.animateScrollBy(item.offset.toFloat(), tween(700, easing = FastOutSlowInEasing))
        else list.animateScrollToItem(cur)
    }
    // the padding puts the sung line a third down even near the start and end (and clear of the close button)
    BoxWithConstraints(Modifier.fillMaxSize()) { LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(top = if (ly.synced) maxHeight / 3 else 72.dp, bottom = maxHeight * 2 / 3)) {
        itemsIndexed(ly.lines) { i, _ -> LyricLine(ly, i, current = i == cur, position, word, seek) }
    } }
}

@Composable
private fun LyricLine(ly: Lyrics, i: Int, current: Boolean, position: Double, word: Int, seek: Boolean) {
    val line = ly.lines[i]
    val on = MaterialTheme.colorScheme.onSurface
    val off = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f)
    val lit = !ly.synced || current
    // the line in focus fades in and sharpens instead of snapping
    val color by animateColorAsState(if (lit) on else off, tween(500))
    val blur by animateDpAsState(if (lit) 0.dp else 4.dp, tween(500))
    val words = line.words
    val who = ly.nameAt(i)
    Text(
        buildAnnotatedString {
            if (line.gapUntilMs != null) { // a break: three dots that light up one by one as it runs
                val done = if (current) ly.gapDone(i, position) else 0f
                repeat(3) { k -> if (k > 0) append("  "); withStyle(SpanStyle(color = if (current && done > k / 3f) on else off)) { append("●") } }
                return@buildAnnotatedString
            }
            // the singer's name where the voice changes, backing vocals under the line
            if (who != null) { withStyle(SpanStyle(color = off, fontSize = 0.55.em)) { append(who) }; append("\n") }
            // each cue (a word or a syllable, as the server times them) lights up whole when it starts
            if (current && words != null) words.forEachIndexed { k, w -> withStyle(SpanStyle(color = if (k <= word) on else off)) { append(w.text) } }
            else append(line.text.ifEmpty { "♪" })
            line.bg?.let { append("\n"); withStyle(SpanStyle(color = off, fontSize = 0.7.em, fontStyle = FontStyle.Italic)) { append(it) } }
        },
        Modifier.fillMaxWidth()
            .clickable(enabled = seek && ly.synced) { Rela.core?.seek((line.startMs - ly.offsetMs).coerceAtLeast(0) / 1000.0) }
            .padding(vertical = 10.dp)
            .blur(blur), // the other lines out of focus
        style = if (ly.synced) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.bodyLarge,
        // one weight for every synced line: a line turning bold would rewrap and jump
        fontWeight = if (ly.synced) FontWeight.Bold else null,
        color = color,
        textAlign = when (ly.side(i)) { 0 -> if (ly.duet) TextAlign.Center else TextAlign.Start; 1 -> TextAlign.End; else -> TextAlign.Start },
    )
}

/** The queue: tap to jump, drag the handle to move, swipe aside or ✕ to remove, clear upcoming. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun QueueSheet(s: PlayerState, queue: List<Song>, onDismiss: () -> Unit) {
    // full height: near the queue's end the list can't put the current song on top, half a sheet would hide it
    ModalBottomSheet(onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Text(str(R.string.queue_count, queue.size), Modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.titleLarge)
        QueueList(s, queue)
    }
}

/** A name for every row that stays with its song when the queue changes: the id, and which copy of it. */
fun queueKeys(ids: List<String>): List<String> {
    val seen = HashMap<String, Int>()
    return ids.map { id -> "$id#${seen.merge(id, 1, Int::plus)}" }
}

@Composable
private fun QueueList(s: PlayerState, queue: List<Song>) {
    val core = Rela.core
    val ctl = canControl()
    val haptic = LocalHapticFeedback.current
    val index = s.index.toInt()
    val list = rememberLazyListState(initialFirstVisibleItemIndex = index.coerceAtLeast(0))
    val rowPx = with(LocalDensity.current) { 72.dp.toPx() }
    val keyed = remember(queue) { queueKeys(queue.map { it.id }).zip(queue) }
    val nowKey = keyed.getOrNull(index)?.first
    var rows by remember(keyed) { mutableStateOf(keyed) } // in the order the finger has made; the core hears it at the end
    var drag by remember(keyed) { mutableStateOf<String?>(null) } // a queue changed under the finger lets go of it
    var dy by remember(keyed) { mutableFloatStateOf(0f) }

    /** The held row moves by [d]; each neighbour it passes the middle of trades places with it. */
    fun pull(d: Float) {
        dy += d
        while (true) {
            val at = rows.indexOfFirst { it.first == drag }
            val to = if (dy > rowPx / 2) at + 1 else if (dy < -rowPx / 2) at - 1 else return
            if (at < 0 || to !in rows.indices) return
            // no further than what is on screen: a row past the edge is dropped by the list, and the hold with it
            if (list.layoutInfo.visibleItemsInfo.none { it.index == to }) return
            // the list holds on to its first row: it would scroll along with it
            if (minOf(at, to) <= list.firstVisibleItemIndex) list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
            rows = rows.toMutableList().apply { add(to, removeAt(at)) }
            dy += (at - to) * rowPx
            haptic.performHapticFeedback(HapticFeedbackType.SegmentFrequentTick)
        }
    }
    LaunchedEffect(rows, drag) { // not taken over: back to the queue as it is
        delay(ANSWER_MS)
        if (drag == null) rows = keyed
    }
    LaunchedEffect(drag) { // held past an edge, the list runs on under it
        while (drag != null) {
            withFrameNanos { }
            val row = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == drag } ?: continue
            val top = row.offset + dy
            val over = minOf(top, 0f) + maxOf(top + row.size - list.layoutInfo.viewportEndOffset, 0f)
            if (over != 0f) pull(list.scrollBy(over * 0.15f))
        }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(str(R.string.queue_total, clock(queue.sumOf { it.duration })), Modifier.weight(1f), color = MaterialTheme.colorScheme.onSurfaceVariant)
        TextButton({ core?.clearUpcoming() }, enabled = ctl && index < queue.size - 1) { Text(str(R.string.clear_upcoming)) }
    }
    LazyColumn(state = list) {
        items(rows, key = { it.first }) { (key, song) ->
            fun place() = keyed.indexOfFirst { it.first == key }
            val held = drag == key
            val swipe = rememberSwipeToDismissBoxState()
            val scope = rememberCoroutineScope() // gone with the row
            LaunchedEffect(swipe.targetValue) {
                if (swipe.targetValue != SwipeToDismissBoxValue.Settled) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            }
            LaunchedEffect(keyed) { swipe.snapTo(SwipeToDismissBoxValue.Settled) } // another copy of a removed song takes over its key
            SwipeToDismissBox(
                swipe,
                backgroundContent = { Bin(swipe) },
                modifier = if (held) Modifier.zIndex(1f).graphicsLayer { translationY = dy } else Modifier.animateItem(),
                gesturesEnabled = ctl && drag == null,
                onDismiss = {
                    core?.remove(place().toLong())
                    scope.launch { delay(ANSWER_MS); swipe.reset() } // still here: not taken over
                },
            ) {
                QueueRow(
                    song, now = key == nowKey, held, ctl, onRemove = { core?.remove(place().toLong()) },
                    modifier = Modifier.clickable(enabled = ctl) { core?.jump(place().toLong()) },
                    handle = Modifier.pointerInput(key, ctl, keyed) {
                        if (!ctl) return@pointerInput
                        detectDragGestures(
                            onDragStart = { drag = key; dy = 0f; haptic.performHapticFeedback(HapticFeedbackType.LongPress) },
                            onDrag = { c, d -> c.consume(); pull(d.y) },
                            onDragEnd = {
                                val to = rows.indexOfFirst { it.first == key }
                                drag = null
                                if (to != place()) core?.moveSong(place().toLong(), to.toLong())
                            },
                            onDragCancel = { drag = null; rows = keyed },
                        )
                    },
                )
            }
        }
    }
}

/** Under a row that is swiped aside, on the side it leaves free. */
@Composable
private fun Bin(swipe: SwipeToDismissBoxState) {
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.errorContainer).padding(horizontal = 24.dp)) {
        val side = if (swipe.dismissDirection == SwipeToDismissBoxValue.StartToEnd) Alignment.CenterStart else Alignment.CenterEnd
        Icon(painterResource(R.drawable.ic_delete), null, Modifier.align(side), tint = MaterialTheme.colorScheme.onErrorContainer)
    }
}

@OptIn(ExperimentalMaterial3Api::class) // the sheet's color
@Composable
private fun QueueRow(song: Song, now: Boolean, held: Boolean, ctl: Boolean, onRemove: () -> Unit, modifier: Modifier, handle: Modifier) = ListItem(
    headlineContent = {
        Text(song.title, color = if (now) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
            fontWeight = if (now) FontWeight.SemiBold else null, maxLines = 1, overflow = TextOverflow.Ellipsis)
    },
    supportingContent = { Text(listOf(song.artist, clock(song.duration)).filter { it.isNotEmpty() }.joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis) },
    leadingContent = { Cover(song.coverArt, 48.dp, Modifier.size(48.dp)) },
    trailingContent = {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onRemove, enabled = ctl) { Icon(painterResource(R.drawable.ic_close), str(R.string.remove_from_queue)) }
            Icon(painterResource(R.drawable.ic_drag_handle), str(R.string.move), handle.padding(12.dp))
        }
    },
    colors = ListItemDefaults.colors(containerColor = if (held) MaterialTheme.colorScheme.surfaceContainerHighest else BottomSheetDefaults.ContainerColor),
    modifier = Modifier.height(72.dp).then(modifier),
)
