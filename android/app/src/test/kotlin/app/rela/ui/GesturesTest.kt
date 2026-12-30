package app.rela.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GesturesTest {
    private fun ends(up: Boolean, offset: Float, velocity: Float = 0f) = endsUp(up, offset, way = 1000f, velocity, fast = 1000f)

    @Test
    fun a_slow_pull_counts_by_its_length() {
        assertTrue(ends(up = true, offset = 290f)) // too short: back up
        assertFalse(ends(up = true, offset = 310f))
        assertFalse(ends(up = false, offset = 710f)) // from below: the same share of the way
        assertTrue(ends(up = false, offset = 690f))
    }

    @Test
    fun a_flick_counts_by_its_direction() {
        assertFalse(ends(up = true, offset = 20f, velocity = 1500f))
        assertTrue(ends(up = true, offset = 900f, velocity = -1500f))
        assertTrue(ends(up = false, offset = 980f, velocity = -1500f))
    }

    @Test
    fun queue_rows_keep_their_names_when_moved() {
        assertEquals(listOf("a#1", "b#1", "a#2"), queueKeys(listOf("a", "b", "a")))
        assertEquals(queueKeys(listOf("a", "b", "c")).toSet(), queueKeys(listOf("c", "a", "b")).toSet())
    }
}
