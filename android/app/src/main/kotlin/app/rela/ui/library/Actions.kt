package app.rela.ui.library

import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.currentCompositeKeyHash
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.rememberViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import app.rela.R
import app.rela.core.Rela
import app.rela.core.Song
import app.rela.core.listOf
import app.rela.core.obj
import app.rela.core.text
import app.rela.plural
import app.rela.str
import app.rela.ui.Cover
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject

/** What a screen fetched. [value] stays while a refresh runs; [failed] when the last fetch failed; [edit]: see [LoadState.edit]. */
class Loaded<T>(
    val value: T?, val loading: Boolean, val failed: Boolean, val refresh: () -> Unit,
    val edit: (from: T, to: T, send: suspend () -> Boolean) -> Unit,
    /** Asked for again by hand: not the first fetch, which may have something from disk to show. */
    val refreshing: Boolean,
)

/** What a screen keeps while it is on the back stack, one per nav entry; cleared when the entry is popped. */
class Kept : ViewModel() {
    val values = mutableMapOf<String, Any>()
}

/** [make] once per call site and [keys] in this nav entry: back to a screen finds what it had, no reload. */
@Composable
private fun <T : Any> kept(vararg keys: Any?, make: (CoroutineScope) -> T): T {
    val vm = viewModel { Kept() }
    val k = "$currentCompositeKeyHash:${keys.toList()}" // the call site, as rememberSaveable keys it
    @Suppress("UNCHECKED_CAST")
    return remember(k) { vm.values.getOrPut(k) { make(vm.viewModelScope) } as T }
}

/** What [content] loads goes when it closes: opened again it asks anew, however long the page under it stays. */
@Composable
fun Anew(content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalViewModelStoreOwner provides rememberViewModelStoreOwner(), content = content)

/** What [load] keeps of a screen: what it fetched, the fetches that read it and the edits that change it, never two at a time. */
internal class LoadState<T>(private val scope: CoroutineScope) {
    var value by mutableStateOf<T?>(null)
        private set
    var loading by mutableStateOf(true)
        private set
    var failed by mutableStateOf(false)
        private set
    var gen by mutableIntStateOf(0)
        private set
    private var done = -1 // the gen last fetched to the end; a screen gone mid-fetch fetches again when back
    private var editing: Job? = null

    fun refresh() {
        loading = true
        gen++
    }

    /** [v] from disk, until the first fetch is done. */
    fun show(v: T) {
        if (value == null) value = v
    }

    suspend fun fetched(fetch: suspend () -> T?) {
        if (done == gen) return
        loading = true
        editing?.join() // an answer from before the edit would bring back what it changed
        val v = fetch()
        failed = v == null
        if (v != null) value = v
        loading = false
        done = gen
    }

    /**
     * Shows [to] in place of [from] at once and asks the server with [send]; the screen may be gone when it answers.
     * Refused, [from] is back and read again: the answer may be lost, not the edit. Does nothing while [from] may not be what
     * the server has: another edit or a fetch is on its way, the last fetch failed, or [from] is no longer the value.
     */
    fun edit(from: T, to: T, send: suspend () -> Boolean) {
        if (loading || failed || value !== from || editing?.isActive == true) return
        value = to
        editing = scope.launch {
            if (!send()) {
                value = from
                refresh()
            }
        }
    }
}

/**
 * Runs [fetch] when the screen first shows (again for new [keys]) and on refresh; [last]: what to show until the first
 * one is done. A gone screen drops its reply.
 */
@Composable
fun <T : Any> load(vararg keys: Any?, last: suspend () -> T? = { null }, fetch: suspend () -> T?): Loaded<T> {
    val st = kept(*keys) { scope -> LoadState<T>(scope) }
    LaunchedEffect(st, st.gen) {
        if (st.value == null) last()?.let(st::show)
        st.fetched(fetch)
    }
    return Loaded(st.value, st.loading, st.failed, st::refresh, st::edit, refreshing = st.loading && st.gen > 0)
}

/** A piece of a long list; [more]: another may follow. */
class Part<T>(val items: List<T>, val more: Boolean)

/** A list fetched piece by piece while scrolling (albums, tracks). */
class Pager<T>(private val scope: CoroutineScope, private val page: suspend (offset: Int) -> Part<T>?) {
    val items = mutableStateListOf<T>()
    var loading by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set
    private var hasMore = true
    private var job: Job? = null

    fun next() {
        if (loading || !hasMore) return
        loading = true
        failed = false
        job = scope.launch {
            val p = page(items.size)
            if (p == null) failed = true else {
                items += p.items
                hasMore = p.more
            }
            loading = false
        }
    }

    fun reset() {
        job?.cancel()
        items.clear()
        hasMore = true
        loading = false
        next()
    }
}

@Composable
fun <T> pager(vararg keys: Any?, page: suspend (offset: Int) -> Part<T>?): Pager<T> {
    val p = kept(*keys) { scope -> Pager(scope, page) }
    LaunchedEffect(p) { if (p.items.isEmpty()) p.next() }
    return p
}

/** Not following, or the leader lets joiners control: what plays may change from here. */
@Composable
fun canControl(): Boolean = Rela.sync.collectAsStateWithLifecycle().value?.canControl ?: true

private fun songsJson(s: List<Song>) = JsonArray(s.map { it.json }).toString()

private fun allowed() = Rela.sync.value?.canControl ?: true

fun play(songs: List<Song>, start: Int = 0, shuffle: Boolean = false) {
    if (songs.isEmpty() || !allowed()) return
    if (shuffle) Rela.core?.playJson(songsJson(songs.shuffled()), 0)
    else Rela.core?.playJson(songsJson(songs), start.toLong())
}

/** where: 0 play now, 1 next, 2 end (Player.add). */
fun add(songs: List<Song>, where: Int) {
    if (songs.isNotEmpty() && allowed()) Rela.core?.addJson(songsJson(songs), where)
}

fun Context.say(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

/** The core's answer as a list; null when it failed. */
suspend fun askList(what: String, args: Map<String, Any?> = emptyMap()): List<JsonObject>? = (Rela.ask(what, args) as? JsonArray)?.map { it.obj() }

/** The core's answer as an object; null when it failed. */
suspend fun askObj(what: String, args: Map<String, Any?> = emptyMap()): JsonObject? = Rela.ask(what, args) as? JsonObject

/** A piece of a long list, each row made with [row]. */
suspend fun <T> askPart(what: String, args: Map<String, Any?>, row: (JsonObject) -> T): Part<T>? =
    askObj(what, args)?.let { Part(it.listOf("items").map(row), it["more"].text() == "true") }

/** What the core needs of an item: a song goes along whole (it is what plays), of the others the id and the name. */
private fun ref(kind: String, item: JsonObject) = if (kind == "song") item else JsonObject(item.filterKeys { it == "id" || it == "name" })

/**
 * Plays what is behind an item: a song, album, playlist, artist, genre, artistTop, songRadio or artistRadio. [how]: "" in place of
 * the queue, "shuffle" the same in random order, "now", "next" and "end" into the queue.
 */
suspend fun playItem(ctx: Context, kind: String, item: JsonObject, how: String = "") {
    if (!allowed()) return
    val args = mapOf("kind" to kind, "item" to if (kind == "songRadio") item else ref(kind, item), "how" to how)
    if (Rela.ask("play", args) == null) ctx.say(str(R.string.action_failed))
}

/** createShare, then the system share sheet with the link (a public share link, no login in it). */
suspend fun share(ctx: Context, id: String) {
    val url = askObj("share", mapOf("id" to id))?.get("url") ?: return ctx.say(str(R.string.action_failed))
    ctx.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url.text()), null))
}

/** Favorite state of an item: flips at once, flips back and says so when the server refuses. */
class Fav(private val kind: String, private val id: String, initial: Boolean, private val scope: CoroutineScope, private val ctx: Context) {
    var on by mutableStateOf(initial)
        private set

    fun toggle(quiet: Boolean = false) {
        val was = on
        on = !was
        scope.launch {
            if (Rela.ask("star", mapOf("kind" to kind, "id" to id, "on" to !was)) == null) {
                on = was
                ctx.say(str(R.string.action_failed))
            } else if (!quiet) ctx.say(str(if (was) R.string.removed_favorite else R.string.added_favorite))
        }
    }
}

@Composable
fun rememberFav(kind: String, item: JsonObject): Fav {
    val scope = rememberCoroutineScope()
    val ctx = LocalContext.current
    return remember(item) { Fav(kind, item["id"].text(), item["starred"] != null, scope, ctx) }
}

/** What can be done, in a sheet from the bottom: under the thumb, as the queue and the sort order are. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ActionSheet(open: MutableState<Boolean>, content: @Composable ColumnScope.(close: () -> Unit) -> Unit) {
    if (!open.value) return
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    ModalBottomSheet({ open.value = false }, sheetState = sheet) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
            content { scope.launch { sheet.hide() }.invokeOnCompletion { open.value = false } }
        }
    }
}

/** A row of an [ActionSheet]. */
@Composable
fun Action(text: String, icon: Int, enabled: Boolean = true, checked: Boolean = false, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().clickable(enabled = enabled, onClick = onClick).heightIn(min = 52.dp).padding(horizontal = 24.dp).alpha(if (enabled) 1f else 0.38f),
    Arrangement.spacedBy(20.dp), Alignment.CenterVertically,
) {
    Icon(painterResource(icon), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
    if (checked) Icon(painterResource(R.drawable.ic_check), null, tint = MaterialTheme.colorScheme.primary)
}

/**
 * What a song, album, artist or playlist can do (the desktop's ItemMenu), from its ⋮ or a long press on it ([open]).
 * Playing follows [canControl]; writes (favorite, rating, playlists, share) are left to the server. [remove]: a
 * playlist row's "Playlist'ten çıkar". [button] false: no ⋮ here, something else opens it. [extra] actions come first
 * (Now Playing's own: crossfade, DJ).
 */
@Composable
fun ItemMenu(
    kind: String, item: JsonObject, remove: (() -> Unit)? = null, fav: Fav = rememberFav(kind, item),
    open: MutableState<Boolean> = remember { mutableStateOf(false) }, button: Boolean = true,
    extra: @Composable (close: () -> Unit) -> Unit = {},
) {
    var picker by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val ctx = LocalContext.current
    val isSong = kind == "song"
    val id = item["id"].text()

    fun play(kind: String, how: String = "") = scope.launch { playItem(ctx, kind, item, how) }

    if (button) IconButton({ open.value = true }) { Icon(painterResource(R.drawable.ic_more_vert), str(R.string.more)) }
    ActionSheet(open) { close ->
        val ctl = canControl()

        @Composable
        fun Act(text: String, icon: Int, enabled: Boolean = true, onClick: () -> Unit) = Action(text, icon, enabled) { close(); onClick() }

        Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            Cover(item["coverArt"].text(), 56.dp, Modifier.size(56.dp), if (kind == "artist") CircleShape else RoundedCornerShape(8.dp))
            Column {
                Text(item[if (isSong) "title" else "name"].text(), style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val sub = item["artist"].text()
                if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (isSong) key(id) { // the song may change under the open menu
            Stars(Song(item).rating, scope) { n ->
                (Rela.ask("rate", mapOf("id" to id, "rating" to n)) != null).also { if (!it) ctx.say(str(R.string.action_failed)) }
            }
        }
        HorizontalDivider()
        extra(close)
        Act(str(R.string.play_item), R.drawable.ic_play_arrow_fill, ctl) {
            when (kind) {
                "song" -> play(kind, "now")
                "artist" -> play("artistTop")
                else -> play(kind)
            }
        }
        if (kind == "album" || kind == "playlist") Act(str(R.string.shuffle), R.drawable.ic_shuffle, ctl) { play(kind, "shuffle") }
        if (isSong || kind == "album") Act(str(R.string.play_next), R.drawable.ic_subdirectory_arrow_right, ctl) { play(kind, "next") }
        if (kind != "artist") Act(str(R.string.add_to_queue), R.drawable.ic_queue_music, ctl) { play(kind, "end") }
        if (isSong) Act(str(R.string.song_radio), R.drawable.ic_radio, ctl) { play("songRadio") }
        if (kind == "artist") Act(str(R.string.artist_radio), R.drawable.ic_radio, ctl) { play("artistRadio") }
        if (kind != "playlist") {
            HorizontalDivider()
            Act(str(if (fav.on) R.string.remove_favorite else R.string.add_favorite), if (fav.on) R.drawable.ic_star_fill else R.drawable.ic_star) { fav.toggle() }
        }
        if (isSong || kind == "album") {
            Act(str(R.string.add_to_playlist_menu), R.drawable.ic_playlist_add) { picker = true }
            Act(str(R.string.share), R.drawable.ic_share_fill) { scope.launch { share(ctx, id) } }
        }
        if (remove != null) Act(str(R.string.remove_from_playlist), R.drawable.ic_playlist_remove) { remove() }
    }
    if (picker) Anew { PlaylistPicker({ picker = false }, mapOf("kind" to kind, "item" to ref(kind, item))) { scope.launch { it() } } }
}

/** 1..5 stars; the current star again clears it. Refused by [send], the last rating the server took is back. */
@Composable
private fun Stars(current: Int, scope: CoroutineScope, send: suspend (Int) -> Boolean) {
    var rating by remember(current) { mutableIntStateOf(current) }
    var saved by remember(current) { mutableIntStateOf(current) }
    var taps by remember(current) { mutableIntStateOf(0) }
    fun rate(to: Int) {
        rating = to
        val tap = ++taps
        scope.launch { if (send(to)) saved = to else if (taps == tap) rating = saved } // unless a star was tapped since, the same one too
    }
    Row(Modifier.padding(start = 12.dp, bottom = 4.dp)) {
        for (n in 1..5) IconButton({ rate(if (n == rating) 0 else n) }) {
            Icon(painterResource(if (n <= rating) R.drawable.ic_star_fill else R.drawable.ic_star), plural(R.plurals.n_stars, n), tint = MaterialTheme.colorScheme.primary)
        }
    }
}

/**
 * "Playlist'e ekle": the user's own playlists and a new one, for what [added] names. [onPick] runs the add: this dialog is
 * gone by then.
 */
@Composable
private fun PlaylistPicker(onDismiss: () -> Unit, added: Map<String, Any?>, onPick: (suspend () -> Unit) -> Unit) {
    val ctx = LocalContext.current
    val lists = load { askList("playlists")?.filter { it["mine"].text() == "true" } }
    var name by remember { mutableStateOf("") }
    fun done(ok: Boolean, what: String) = ctx.say(if (ok) what else str(R.string.action_failed))
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(str(R.string.add_to_playlist)) },
        text = {
            Column {
                Row {
                    OutlinedTextField(name, { name = it }, Modifier.weight(1f), placeholder = { Text(str(R.string.new_playlist)) }, singleLine = true)
                    IconButton({
                        val n = name.trim()
                        onDismiss()
                        onPick { done(Rela.ask("playlistNew", added + ("name" to n)) != null, str(R.string.playlist_created, n)) }
                    }, enabled = name.isNotBlank()) { Icon(painterResource(R.drawable.ic_add), str(R.string.create)) }
                }
                when {
                    lists.value == null && lists.loading -> Text(str(R.string.loading))
                    lists.value == null -> Text(str(R.string.load_failed))
                }
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(lists.value ?: emptyList()) { p ->
                        val pn = p["name"].text()
                        ListItem(
                            headlineContent = { Text(pn) },
                            modifier = Modifier.clickable {
                                onDismiss()
                                onPick { done(Rela.ask("playlistAdd", added + ("id" to p["id"].text())) != null, str(R.string.added_to_playlist, pn)) }
                            },
                        )
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onDismiss) { Text(str(R.string.cancel)) } },
    )
}
