package app.rela.ui.library

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeFlexibleTopAppBar
import androidx.compose.material3.ListItem
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.rela.R
import app.rela.core.Rela
import app.rela.core.Song
import app.rela.core.text
import app.rela.plural
import app.rela.str
import app.rela.ui.Cover
import app.rela.ui.LocalLook
import app.rela.ui.LocalNav
import app.rela.ui.LocalTop
import app.rela.ui.Screen
import app.rela.ui.clock
import app.rela.ui.open
import app.rela.ui.rememberBack
import app.rela.ui.sharedCover
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign
import kotlinx.coroutines.flow.collectLatest
import kotlinx.serialization.json.JsonObject

/**
 * A library screen: large flexible top bar that collapses on scroll, back when there is somewhere to go back to,
 * pull to refresh when [onRefresh] is given; [compact]: a small bar for pages with a hero; [root]: a tab's first page, with the search and settings icons. [content] gets the padding for its list.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Page(
    title: String,
    subtitle: String = "",
    refreshing: Boolean = false,
    onRefresh: (() -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {},
    root: Boolean = false,
    compact: Boolean = false,
    content: @Composable (PaddingValues) -> Unit,
) {
    val nav = LocalNav.current
    val bar = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    val top = LocalTop.current
    if (root) LaunchedEffect(top, bar) { top.collect { animate(bar.state.heightOffset, 0f) { v, _ -> bar.state.heightOffset = v } } }
    Scaffold(
        // only for the large bar: a compact bar never sets the collapse limit, so the behaviour would eat every scroll
        if (compact) Modifier else Modifier.nestedScroll(bar.nestedScrollConnection),
        topBar = {
            val goBack = rememberBack()
            // fixed when the page first shows (saved, as it leaves composition while covered): a tab's first page
            // shows no ← while another page opens over it or closes back to it
            val hasBack = rememberSaveable { nav.size > 1 }
            val back = @Composable { if (hasBack) IconButton(goBack) { Icon(painterResource(R.drawable.ic_arrow_back), str(R.string.back)) } }
            val icons: @Composable RowScope.() -> Unit = {
                actions()
                if (root) { // a tab: search and settings live here
                    IconButton({ nav.open(Screen.Search) }) { Icon(painterResource(R.drawable.ic_search), str(R.string.search)) }
                    IconButton({ nav.open(Screen.Settings) }) { Icon(painterResource(R.drawable.ic_settings_fill), str(R.string.settings)) }
                }
            }
            // compact: a page with its own hero (album, artist, playlist) only needs back and the menu up here
            if (compact) TopAppBar({ Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) }, navigationIcon = back, actions = icons)
            else LargeFlexibleTopAppBar(
                title = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, fontWeight = FontWeight.Bold) },
                subtitle = if (subtitle.isEmpty()) null else ({ Text(subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis) }),
                navigationIcon = back,
                actions = icons,
                scrollBehavior = bar,
            )
        },
    ) { pad ->
        if (onRefresh == null) content(pad)
        else PullToRefreshBox(refreshing, onRefresh, Modifier.padding(top = pad.calculateTopPadding())) {
            content(PaddingValues(bottom = pad.calculateBottomPadding()))
        }
    }
}

/** Over an empty list: the loading indicator, a retry after a failure, or [empty]. Draws nothing once there are rows. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BoxScope.Status(rows: Int, loading: Boolean, failed: Boolean, empty: String, retry: () -> Unit) {
    if (rows > 0) return
    Column(Modifier.align(Alignment.Center).padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        when {
            loading -> LoadingIndicator()
            failed -> {
                Text(str(R.string.load_failed), color = MaterialTheme.colorScheme.onSurfaceVariant)
                Button(retry) { Text(str(R.string.retry)) }
            }
            else -> Text(empty, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Box filling the page with [Status] over [content]. */
@Composable
fun Listing(rows: Int, loading: Boolean, failed: Boolean, empty: String, retry: () -> Unit, content: @Composable () -> Unit) =
    Box(Modifier.fillMaxSize()) {
        content()
        Status(rows, loading, failed, empty, retry)
    }

/** A getAlbumList2 / getArtist / getStarred2 album: cover, name, artist; opens the album. */
@Composable
fun AlbumCard(a: JsonObject, modifier: Modifier = Modifier, size: Dp = 160.dp, from: String = "") {
    val nav = LocalNav.current
    val id = a["id"].text()
    val menu = remember { mutableStateOf(false) }
    Column(modifier.clip(RoundedCornerShape(12.dp)).combinedClickable(onLongClick = { menu.value = true }) { peeks["album:$id"] = a; nav.open(Screen.Album(id, from)) }.padding(6.dp)) {
        Cover(a["coverArt"].text(), size, Modifier.fillMaxWidth().aspectRatio(1f).sharedCover(albumCover(id, from)), coverShape(LocalLook.current.coverShape))
        Text(a["name"].text(), Modifier.padding(top = 6.dp), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(a["artist"].text(), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
    ItemMenu("album", a, open = menu, button = false)
}

/** An album as a list row: cover, name, artist; opens the album. */
@Composable
fun AlbumRow(a: JsonObject) {
    val nav = LocalNav.current
    val menu = remember { mutableStateOf(false) }
    ListItem(
        headlineContent = { Text(a["name"].text(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = { Text(a["artist"].text(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingContent = { Cover(a["coverArt"].text(), 56.dp, Modifier.size(56.dp).sharedCover(albumCover(a["id"].text())), coverShape(LocalLook.current.coverShape)) },
        trailingContent = { ItemMenu("album", a, open = menu) },
        modifier = Modifier.combinedClickable(onLongClick = { menu.value = true }) { peeks["album:${a["id"].text()}"] = a; nav.open(Screen.Album(a["id"].text())) },
    )
}

/** Fixed width for horizontal strips. */
@Composable
fun StripCard(a: JsonObject, from: String = "") = AlbumCard(a, Modifier.width(150.dp), 140.dp, from)

/**
 * What a card showed of an album or artist (cover, name, artist), by "album:id" / "artist:id": its page draws the hero
 * from it at once, so the cover has somewhere to fly to while the page is fetched. Main thread only.
 */
val peeks = object : LinkedHashMap<String, JsonObject>() {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, JsonObject>?) = size > 100
}

/** The [sharedCover] keys of an album's and an artist's cover. */
fun albumCover(id: String, from: String = "") = "album:$id:$from"
fun artistCover(id: String, from: String = "") = "artist:$id:$from"

@Composable
fun ArtistRow(a: JsonObject) {
    val nav = LocalNav.current
    val menu = remember { mutableStateOf(false) }
    val n = a["albumCount"].text()
    ListItem(
        headlineContent = { Text(a["name"].text(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = if (n.isEmpty()) null else ({ Text(plural(R.plurals.n_albums, n.toIntOrNull() ?: 0)) }),
        leadingContent = { Cover(a["coverArt"].text(), 48.dp, Modifier.size(48.dp).sharedCover(artistCover(a["id"].text())), CircleShape) },
        trailingContent = { ItemMenu("artist", a, open = menu) },
        modifier = Modifier.combinedClickable(onLongClick = { menu.value = true }) { peeks["artist:${a["id"].text()}"] = a; nav.open(Screen.Artist(a["id"].text())) },
    )
}

/**
 * A song: cover (or [number], e.g. the track on an album page), title, artist and length, ⋮ menu (a long press too);
 * swiped aside it goes to the queue. The song that is playing now is drawn in the primary color; the artist is left
 * out when it is the [albumArtist].
 */
@Composable
fun SongRow(song: Song, onClick: () -> Unit, number: String = "", remove: (() -> Unit)? = null, albumArtist: String = "") {
    val st = Rela.player.collectAsStateWithLifecycle()
    val queue = Rela.queue.collectAsStateWithLifecycle()
    // derived: the row redraws when the current song changes, not on every position tick
    val now by remember(song.id) { derivedStateOf { st.value?.let { queue.value.getOrNull(it.index.toInt())?.id } == song.id } }
    val color = if (now) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface
    val menu = remember { mutableStateOf(false) }
    ToQueue(song) {
        ListItem(
            headlineContent = { Text(song.title, color = color, fontWeight = if (now) FontWeight.SemiBold else null, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            supportingContent = {
                Text(listOf(song.artist.takeIf { it != albumArtist } ?: "", clock(song.duration)).filter { it.isNotEmpty() }.joinToString(" · "), maxLines = 1, overflow = TextOverflow.Ellipsis)
            },
            leadingContent = {
                if (number.isEmpty()) Cover(song.coverArt, 48.dp, Modifier.size(48.dp))
                else Box(Modifier.size(32.dp), contentAlignment = Alignment.Center) {
                    Text(number, color = color, style = MaterialTheme.typography.labelLarge)
                }
            },
            trailingContent = { ItemMenu("song", song.json, remove, open = menu) },
            modifier = Modifier.combinedClickable(onLongClick = { menu.value = true }, onClick = onClick),
        )
    }
}

/**
 * A row that gives way sideways: to the right [song] joins the end of the queue, to the left it plays next. Past the
 * mark it ticks and lights up; let go there it acts. The row always comes back: nothing is taken away.
 */
@Composable
private fun ToQueue(song: Song, content: @Composable () -> Unit) {
    val ctx = LocalContext.current
    val haptic = LocalHapticFeedback.current
    val mark = with(LocalDensity.current) { 72.dp.toPx() }
    var x by remember { mutableFloatStateOf(0f) }
    var past by remember { mutableStateOf(false) }
    val side by remember { derivedStateOf { sign(x) } }
    val held by rememberUpdatedState(song)
    val touch = remember { MutableInteractionSource() }
    LaunchedEffect(touch) {
        touch.interactions.collectLatest { // the next drag stops the way home
            if (it is DragInteraction.Start) return@collectLatest
            if (it is DragInteraction.Stop && past) { // not on Cancel: the back gesture took the finger over, say
                add(listOf(held), if (x > 0) 2 else 1)
                ctx.say(str(if (x > 0) R.string.added_to_queue else R.string.plays_next))
            }
            past = false
            animate(x, 0f, animationSpec = spring(stiffness = Spring.StiffnessMedium)) { v, _ -> x = v }
        }
    }
    Box {
        if (side != 0f) {
            val colors = MaterialTheme.colorScheme
            Box(Modifier.matchParentSize().background(if (past) colors.primaryContainer else colors.surfaceContainerHigh).padding(horizontal = 24.dp)) {
                Icon(
                    painterResource(if (side > 0) R.drawable.ic_queue_music else R.drawable.ic_subdirectory_arrow_right), null,
                    Modifier.align(if (side > 0) Alignment.CenterStart else Alignment.CenterEnd),
                    tint = if (past) colors.onPrimaryContainer else colors.onSurfaceVariant,
                )
            }
        }
        Box(
            Modifier.offset { IntOffset(x.roundToInt(), 0) }.draggable(
                rememberDraggableState { d ->
                    x = (x + d).coerceIn(-mark * 1.5f, mark * 1.5f)
                    if ((abs(x) >= mark) != past) {
                        past = !past
                        if (past) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                    }
                },
                Orientation.Horizontal, enabled = canControl(), interactionSource = touch,
            ),
        ) { content() }
    }
}

@Composable
fun Header(text: String, modifier: Modifier = Modifier) =
    Text(text, modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp), style = MaterialTheme.typography.titleLarge)
