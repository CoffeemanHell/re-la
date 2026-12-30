package app.rela.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.AnchoredDraggableState
import androidx.compose.foundation.gestures.DraggableAnchors
import androidx.compose.foundation.gestures.FlingBehavior
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.foundation.gestures.anchoredDraggable
import androidx.compose.foundation.gestures.animateTo
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import kotlin.coroutines.cancellation.CancellationException
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** No bounce: past the top it would show what is under it. Over within a pixel, or the last ones hold a new pull back. */
private val glide = spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = 1f)

/** How far of the way a slow drag has to go to finish it by itself. */
private const val FAR = 0.3f

/** From this speed (a second) on, only the direction counts. */
private val FAST = 400.dp

/** A layer let go at [offset] of [way] (0 is up), having been [up], moving at [velocity] px/s: does it end up? */
fun endsUp(up: Boolean, offset: Float, way: Float, velocity: Float, fast: Float): Boolean = when {
    abs(velocity) >= fast -> velocity < 0
    up -> offset < way * FAR
    else -> offset < way * (1 - FAR)
}

/** Where a [Layer] is: up over everything, down, or under the finger in between. */
@Stable
class LayerState(up: Boolean) {
    val drag = AnchoredDraggableState(up)

    /** What stays in sight at the bottom in its place while it is down (the mini player and the tabs), px. */
    var peek by mutableIntStateOf(0)

    /** Up, or on its way there. */
    val open get() = drag.targetValue

    private val way get() = drag.anchors.positionOf(false)

    /** 0 down … 1 up. */
    fun progress(): Float {
        val at = drag.offset
        return if (at.isNaN() || way.isNaN() || way <= 0f) (if (drag.settledValue) 1f else 0f) else (1f - at / way).coerceIn(0f, 1f)
    }

    suspend fun move(up: Boolean) = drag.animateTo(up, glide)

    /** A back swipe shows where the layer will go; it goes once the finger lifts. */
    internal fun hint(back: Float) {
        drag.dispatchRawDelta(way * 0.2f * back - drag.offset)
    }

    /** Let go: on to the end it is heading for. Compose's own goes by the nearest end when the finger stopped first. */
    internal fun release(fast: Float) = object : FlingBehavior {
        override suspend fun ScrollScope.performFling(initialVelocity: Float): Float {
            var at = drag.offset
            animate(at, if (endsUp(drag.settledValue, at, way, initialVelocity, fast)) 0f else way, initialVelocity, glide) { v, _ ->
                scrollBy(v - at)
                at = v
            }
            return 0f
        }
    }

    /** A list inside gives the layer what it can't scroll: pulled down at its top, the layer comes along. */
    internal fun lists(fast: Float) = object : NestedScrollConnection {
        private fun take(dy: Float) = Offset(0f, drag.dispatchRawDelta(dy))
        override fun onPreScroll(available: Offset, source: NestedScrollSource) =
            if (source == NestedScrollSource.UserInput && available.y < 0) take(available.y) else Offset.Zero

        override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource) =
            if (source == NestedScrollSource.UserInput && available.y > 0) take(available.y) else Offset.Zero

        override suspend fun onPreFling(available: Velocity): Velocity {
            if (drag.offset <= 0f) return Velocity.Zero
            move(endsUp(drag.settledValue, drag.offset, way, available.y, fast))
            return available
        }
    }

    companion object {
        val Saver = Saver<LayerState, Boolean>({ it.open }, { LayerState(it) })
    }
}

/** The player's layer. */
val LocalPlayer = staticCompositionLocalOf<LayerState> { error("no player") }

/** A vertical drag here moves [layer]. */
@Composable
fun Modifier.pulls(layer: LayerState): Modifier {
    val fast = with(LocalDensity.current) { FAST.toPx() }
    return anchoredDraggable(layer.drag, Orientation.Vertical, flingBehavior = remember(layer, fast) { layer.release(fast) })
}

/**
 * A page that rises from the bottom over what is there and moves with the finger both ways: the player over the app, the
 * lyrics over the player. The back swipe sends it the same way down. [ready]: composed while it is down too, so the
 * first pull does not wait for it (the player takes some 100 ms).
 */
@Composable
fun Layer(state: LayerState, ready: Boolean = false, content: @Composable () -> Unit) {
    var height by remember { mutableIntStateOf(0) }
    Box(Modifier.fillMaxSize().onSizeChanged { height = it.height })
    LaunchedEffect(height, state.peek) {
        if (height > 0) state.drag.updateAnchors(DraggableAnchors { true at 0f; false at (height - state.peek).toFloat() })
    }
    // settled too: gone a frame earlier, it would take the coroutine that brings it down along, and never be down
    val up by remember(state) { derivedStateOf { state.drag.settledValue || state.open || state.progress() > 0f } }
    if (!up && !ready) return
    val scope = rememberCoroutineScope()
    val fast = with(LocalDensity.current) { FAST.toPx() }
    val lists = remember(state, fast) { state.lists(fast) }
    Box(Modifier.fillMaxSize().drawBehind { drawRect(Color.Black, alpha = 0.5f * state.progress()) })
    Box(
        Modifier.fillMaxSize()
            // down: out of the screen, or it would take the touches of the bars it waits under
            .offset { IntOffset(0, if (state.progress() <= 0f) height else state.drag.offset.takeUnless(Float::isNaN)?.roundToInt() ?: 0) }
            .graphicsLayer {
                val far = state.progress()
                if (state.peek > 0) alpha = (far * 8).coerceAtMost(1f) // out of the mini player, which fades as this comes
                clip = far < 1f
                shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
            }
            .then(if (up) Modifier else Modifier.clearAndSetSemantics {})
            .nestedScroll(lists)
            .pulls(state),
    ) { content() }
    if (state.open) PredictiveBackHandler { swipe ->
        try {
            swipe.collect { state.hint(it.progress) }
            scope.launch { state.move(false) } // not in here: this handler goes as soon as the layer is on its way down
        } catch (e: CancellationException) {
            scope.launch { state.move(true) }
            throw e
        }
    }
}
