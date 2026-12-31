package app.rela.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.core.EaseOut
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.animation.unveilIn
import androidx.compose.animation.veilOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.Scaffold
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntOffset
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberDecoratedNavEntries
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import androidx.navigationevent.DirectNavigationEventInput
import androidx.navigationevent.NavigationEvent
import androidx.navigationevent.compose.LocalNavigationEventDispatcherOwner
import app.rela.R
import app.rela.core.Rela
import app.rela.str
import app.rela.ui.library.Album
import app.rela.ui.library.Albums
import app.rela.ui.library.Artist
import app.rela.ui.library.Artists
import app.rela.ui.library.Favorites
import app.rela.ui.library.Genre
import app.rela.ui.library.Genres
import app.rela.ui.library.Library
import app.rela.ui.library.Playlist
import app.rela.ui.library.Playlists
import app.rela.ui.library.Radio
import app.rela.ui.library.Search
import app.rela.ui.library.Settings
import app.rela.ui.library.SettingsPage
import app.rela.ui.library.Together
import app.rela.ui.library.Tracks
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/** Where the app is; each tab's back stack is a list of these. */
sealed interface Screen {
    data object Library : Screen
    data object Search : Screen
    data object Together : Screen
    data object Settings : Screen
    /** A settings category: look, player, bar, playback, data, account. */
    data class SettingsPage(val page: String) : Screen
    /** [type]: a getAlbumList2 order; null = the one last picked on the Albümler tab. */
    data class Albums(val type: String? = null) : Screen
    /** [from]: which list on the page below opened it, when one album can show twice there (its cover flies back to it). */
    data class Album(val id: String, val from: String = "") : Screen
    data class Artist(val id: String, val from: String = "") : Screen
    data class Genre(val name: String) : Screen
    data class Playlist(val id: String) : Screen
    data object Artists : Screen
    data object Genres : Screen
    data object Playlists : Screen
    data object Favorites : Screen
    data object Tracks : Screen
    data object Radio : Screen
}

data class Tab(val id: String, val screen: Screen, val label: String, val icon: Int)

/** All bottom bar tabs, in [tabIds] order; Settings → Alt çubuk picks which show. */
val tabs get() = listOf( // a getter: the labels follow the language
    Tab("library", Screen.Library, str(R.string.tab_library), R.drawable.ic_library_music_fill),
    Tab("albums", Screen.Albums(), str(R.string.albums), R.drawable.ic_album_fill),
    Tab("playlists", Screen.Playlists, str(R.string.playlists), R.drawable.ic_playlist_play),
    Tab("artists", Screen.Artists, str(R.string.artists), R.drawable.ic_artist_fill),
    Tab("radio", Screen.Radio, str(R.string.radio), R.drawable.ic_radio_fill),
    Tab("together", Screen.Together, str(R.string.together), R.drawable.ic_headphones_fill),
)

val LocalNav = staticCompositionLocalOf<SnapshotStateList<Screen>> { error("no nav") }

fun SnapshotStateList<Screen>.open(s: Screen) {
    if (lastOrNull() != s) add(s)
}

/** Told when this page's tab is tapped again on its first page: the page goes back to its top (see [topList]). */
val LocalTop = staticCompositionLocalOf<SharedFlow<Unit>> { error("no top") }

/** A tab's list: it returns to its top when the tab is tapped again. */
@Composable
fun topList(): LazyListState = rememberLazyListState().also { l ->
    val top = LocalTop.current
    LaunchedEffect(top, l) { top.collect { launch { l.animateScrollToItem(0) } } } // launched: a finger that stops it must not end the listening
}

/** Every tab's back stack, kept while another tab shows, and the player over them all. */
@Stable
class Places(playerUp: Boolean) {
    private val stacks = tabs.associate { it.id to mutableStateListOf(it.screen) }
    private val tops = tabs.associate { it.id to MutableSharedFlow<Unit>(extraBufferCapacity = 1) }
    var tab by mutableStateOf("library")
    val nav get() = stack(tab)
    val player = LayerState(playerUp)
    fun stack(tab: String) = stacks.getValue(tab)
    fun top(tab: String) = tops.getValue(tab)
}

/**
 * Back from a button (←), animated: sent as the back key sends it, started then completed a couple of frames
 * later. NavDisplay animates that path; a bare removeAt, or both events in one frame, cuts to the page below.
 */
@Composable
fun rememberBack(): () -> Unit {
    val nav = LocalNav.current
    val owner = LocalNavigationEventDispatcherOwner.current
    val scope = rememberCoroutineScope()
    val input = remember(owner) { DirectNavigationEventInput() }
    DisposableEffect(owner) {
        owner?.navigationEventDispatcher?.addInput(input)
        onDispose { owner?.navigationEventDispatcher?.removeInput(input) }
    }
    return {
        if (owner == null) { if (nav.size > 1) nav.removeAt(nav.lastIndex) } else {
            input.backStarted(NavigationEvent())
            scope.launch { repeat(2) { withFrameNanos { } }; input.backCompleted() }
        }
    }
}

/** A page under a back swipe: as far as the finger says until it lifts ([release]), then slower and slower to the end. */
class BackEasing : Easing {
    private var at = 0f
    private var from = Float.NaN // where the finger let go

    fun release() {
        from = at
    }

    override fun transform(fraction: Float): Float {
        if (from.isNaN()) return fraction.also { at = it }
        return if (from >= 1f) 1f else from + (1f - from) * EaseOut.transform(((fraction - from) / (1f - from)).coerceIn(0f, 1f))
    }
}

/**
 * Pages move sideways: a new one slides in from the right over the old, which drifts a quarter to the left; back
 * slides it out to the right ([out] = -1: to the left, for a back swipe from the right edge). Both stay opaque, the one
 * below in shade: they have the same background, so the edge between them would not show.
 */
private fun slide(forward: Boolean, out: Int = 1, easing: Easing = FastOutSlowInEasing): ContentTransform {
    val spec = tween<IntOffset>(350, easing = easing)
    val light = tween<Color>(350, easing = easing)
    val shade = Color.Black.copy(alpha = 0.3f)
    return if (forward) slideInHorizontally(spec) { it } togetherWith slideOutHorizontally(spec) { -it / 4 } + veilOut(light, shade)
    // going back the leaving page stays on top, or the one coming back covers it and it seems to vanish
    else (slideInHorizontally(spec) { -out * it / 4 } + unveilIn(light, shade) togetherWith slideOutHorizontally(spec) { out * it }).apply { targetContentZIndex = -1f }
}

/**
 * Album and artist pages, as in Navic: a quick fade (in with a slight slide), so the cover flying between the card and
 * the page carries the move; a back swipe flies it with the finger.
 */
private val coverPage = run {
    val pop = { fadeIn(tween(220)) togetherWith fadeOut(tween(120)) }
    NavDisplay.transitionSpec { (fadeIn(tween(220, delayMillis = 60)) + slideInHorizontally(tween(300)) { it / 12 }) togetherWith fadeOut(tween(120)) } +
        NavDisplay.popTransitionSpec { pop() } +
        // under the finger one after the other, or both pages show through each other for as long as it rests
        NavDisplay.predictivePopTransitionSpec { edge ->
            if (edge == NavigationEvent.EDGE_NONE) pop() // ←: no finger
            else fadeIn(tween(150, 150, LinearEasing)) togetherWith fadeOut(tween(150, easing = LinearEasing))
        }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun App() {
    val s by Rela.player.collectAsStateWithLifecycle()
    val lk = remember(s?.optionsJson) { look(s?.optionsJson ?: "{}") }
    // a saved login reconnecting at start: the app at once, its pages wait for the server (Rela.connected); once that
    // connect fails, the form
    val resume = remember { BooleanArray(2) } // [decided, resume]
    s?.let { st ->
        if (!resume[0]) { resume[0] = true; resume[1] = st.connecting }
        if (!st.online && !st.connecting) resume[1] = false
    }
    val offline = s?.offline == true
    val usable = s?.let { it.online || it.offline } == true || resume[1]
    val places = remember(usable) { Places(playerUp = offline) }
    LaunchedEffect(offline) { if (offline) places.player.move(true) } // only the queue plays: the player over the pages
    RelaTheme(s?.theme ?: "system", lk.amoled) {
        CompositionLocalProvider(LocalLook provides lk) { Surface(Modifier.fillMaxSize()) {
            val state = s
            when {
                state == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
                !usable -> Login(state)
                // the server is back: every page loads anew, where it was
                else -> key(offline) { Shell(places) }
            }
        } }
    }
}

/** What each [Screen] shows. */
private val pages = entryProvider<Screen> {
    entry<Screen.Library> { Library() }
    entry<Screen.Albums> { Albums(it.type) }
    entry<Screen.Album>(metadata = coverPage) { Album(it.id, it.from) }
    entry<Screen.Artist>(metadata = coverPage) { Artist(it.id, it.from) }
    entry<Screen.Genre> { Genre(it.name) }
    entry<Screen.Playlist> { Playlist(it.id) }
    entry<Screen.Artists> { Artists() }
    entry<Screen.Genres> { Genres() }
    entry<Screen.Playlists> { Playlists() }
    entry<Screen.Favorites> { Favorites() }
    entry<Screen.Tracks> { Tracks() }
    entry<Screen.Search> { Search() }
    entry<Screen.Together> { Together() }
    entry<Screen.Settings> { Settings() }
    entry<Screen.SettingsPage> { SettingsPage(it.page) }
    entry<Screen.Radio> { Radio() }
}

@Composable
private fun Shell(places: Places) {
    val s by Rela.player.collectAsStateWithLifecycle()
    val queue by Rela.queue.collectAsStateWithLifecycle()
    val player = places.player
    val scope = rememberCoroutineScope()
    val snack = remember { SnackbarHostState() }
    // connected over http outside the LAN (the login readable on the way): said once per connect, in full
    val warning = s?.httpWarning.orEmpty() // "" until connected (demo too): a new connection shows it again
    LaunchedEffect(warning) {
        if (warning.isNotEmpty()) snack.showSnackbar(warning, withDismissAction = true, duration = SnackbarDuration.Long)
    }
    LaunchedEffect(Unit) { Rela.refusals.collectLatest { snack.showSnackbar(it) } }
    BackHandler(places.tab != "library" && places.nav.size == 1) { places.tab = "library" } // the start tab is the way out
    CompositionLocalProvider(LocalNav provides places.nav, LocalPlayer provides player) { Box(Modifier.fillMaxSize()) {
        Scaffold(
            // under the player: not drawn, and nothing for a screen reader
            Modifier.then(if (player.open) Modifier.clearAndSetSemantics {} else Modifier).drawWithContent { if (player.progress() < 1f) drawContent() },
            contentWindowInsets = WindowInsets(0), // each screen's top bar takes the status bar
            bottomBar = {
                Column(Modifier.onSizeChanged { player.peek = it.height }) {
                    s?.let { st -> MiniPlayer(st, queue, player) { scope.launch { player.move(true) } } }
                    ShortNavigationBar {
                        val shown = LocalLook.current.tabs
                        tabs.filter { it.id in shown }.forEach { t ->
                            ShortNavigationBarItem(
                                selected = places.tab == t.id,
                                onClick = {
                                    val nav = places.stack(t.id)
                                    when {
                                        places.tab != t.id -> places.tab = t.id
                                        nav.size > 1 -> nav.removeRange(1, nav.size)
                                        else -> places.top(t.id).tryEmit(Unit)
                                    }
                                },
                                icon = { Icon(painterResource(t.icon), null) },
                                label = { Text(t.label) },
                            )
                        }
                    }
                }
            },
        ) { pad -> Tabs(places, Modifier.padding(pad).consumeWindowInsets(pad)) }
        Layer(player, ready = true) { NowPlaying() }
        // over the player too; above the bars while it is down
        val lift = if (player.open) WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding() else with(LocalDensity.current) { player.peek.toDp() }
        SnackbarHost(snack, Modifier.align(Alignment.BottomCenter).padding(bottom = lift))
    } }
}

/** The tab in view: tabs fade over one another, only pages inside one move sideways. */
@Composable
private fun Tabs(places: Places, modifier: Modifier) {
    val entries = tabIds.associateWith { id ->
        key(id) {
            // a ViewModel per entry: what a screen loaded stays while it is under another one (see kept()) or its tab is away
            rememberDecoratedNavEntries(places.stack(id), listOf(rememberSaveableStateHolderNavEntryDecorator(), rememberViewModelStoreNavEntryDecorator()), pages)
        }
    }
    AnimatedContent(places.tab, modifier, transitionSpec = { fadeIn(tween(200, delayMillis = 60)) togetherWith fadeOut(tween(90)) }, label = "tab") { id ->
        val nav = places.stack(id)
        val swiped = remember { mutableListOf<BackEasing>() } // the page moves under the finger
        SharedTransitionLayout { CompositionLocalProvider(LocalNav provides nav, LocalShared provides this, LocalTop provides places.top(id)) { NavDisplay(
            entries = entries.getValue(id),
            onBack = {
                swiped.forEach { it.release() }
                swiped.clear()
                if (nav.size > 1) nav.removeAt(nav.lastIndex)
            },
            transitionSpec = { slide(forward = true) },
            popTransitionSpec = { slide(forward = false) },
            // the back swipe moves the page with the finger, away from the edge it started at; ← has no finger
            predictivePopTransitionSpec = { edge ->
                if (edge == NavigationEvent.EDGE_NONE) slide(forward = false)
                else slide(forward = false, out = if (edge == NavigationEvent.EDGE_RIGHT) -1 else 1, easing = BackEasing().also { swiped += it })
            },
        ) } }
    }
}
