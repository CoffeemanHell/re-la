package app.rela.ui.library

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DjKnobsTest {
    // the core's rela_core::dj::knobs::RANGES: "back to defaults" resets exactly these
    @Test
    fun sameKeysAsTheCore() = assertEquals(listOf("djSmooth", "radioBatch", "radioLanguage"), djKnobs.map { it.key }.sorted())

    // a slider lands on both ends only when its range is whole steps
    @Test
    fun rangesAreWholeSteps() = djKnobs.forEach { assertTrue(it.key, (it.to - it.from) % it.step == 0 && it.from < it.to) }

    // a stored value that is no preset (63 days) has no index: the page shows no preset as chosen
    @Test
    fun presetIndexFindsThePreset() {
        val presets = listOf(14, 30, 60, 91, 182, 364)
        assertEquals(2, presetIndex(presets, 60))
        assertEquals(-1, presetIndex(presets, 63))
    }

    // a number box moves one step and stays in its range
    @Test
    fun nudgedStepsWithinTheRange() {
        val k = djKnobs.first { it.key == "djSmooth" } // 0..100 by 10
        assertEquals(60, nudged(k, 50, 1))
        assertEquals(100, nudged(k, 100, 1))
        assertEquals(0, nudged(k, 0, -1))
    }
}
