package app.rela.ui

import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.rela.core.Rela
import app.rela.core.Song
import kotlin.math.abs
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch

/**
 * The queue side by side, the playing song in view: a swipe brings the neighbour in under the finger and plays it. The
 * player's cover and the mini player's song are both this, so they answer to the same hand.
 */
@Composable
fun SongPager(queue: List<Song>, index: Int, enabled: Boolean, modifier: Modifier = Modifier, spacing: Dp = 0.dp, sides: Dp = 0.dp, page: @Composable (Song) -> Unit) {
    val pager = rememberPagerState(index.coerceAtLeast(0)) { queue.size }
    val now by rememberUpdatedState(index)
    val haptic = LocalHapticFeedback.current
    var swiped by remember { mutableStateOf(false) } // moved by the finger, not by a song that ended
    val song = queue.getOrNull(index)?.id
    val last = remember { arrayOf(song) }
    LaunchedEffect(index, song) {
        val same = last[0] == song
        last[0] = song
        // mid-swipe the finger decides; what it lands on is handled below
        if (index < 0 || index == pager.currentPage || (swiped && pager.isScrollInProgress)) return@LaunchedEffect
        swiped = false
        // a song on is a slide; a jump far away, or the same song in an edited queue, is there at once
        if (abs(index - pager.currentPage) == 1 && !same) pager.animateScrollToPage(index) else pager.scrollToPage(index)
    }
    LaunchedEffect(pager) {
        launch { pager.interactionSource.interactions.collect { if (it is DragInteraction.Start) swiped = true } }
        launch { snapshotFlow { pager.currentPage }.collect { if (swiped) haptic.performHapticFeedback(HapticFeedbackType.SegmentTick) } }
        snapshotFlow { pager.settledPage }.collectLatest { p ->
            if (!swiped) return@collectLatest
            swiped = false
            val core = Rela.core
            when (p) {
                now -> return@collectLatest
                now + 1 -> core?.next()
                now - 1 -> { core?.seek(0.0); core?.prev() } // from its start: later in a song, prev only restarts it
                else -> core?.jump(p.toLong())
            }
            delay(1500) // refused (offline, or the host said no meanwhile): back to what plays
            if (now >= 0 && p != now) pager.animateScrollToPage(now)
        }
    }
    HorizontalPager(
        pager, modifier, PaddingValues(horizontal = sides), pageSpacing = spacing, beyondViewportPageCount = 1, userScrollEnabled = enabled,
        flingBehavior = PagerDefaults.flingBehavior(pager, snapPositionalThreshold = 0.3f),
    ) { i -> queue.getOrNull(i)?.let { page(it) } }
}
