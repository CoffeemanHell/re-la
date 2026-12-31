package app.rela.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class BackEasingTest {
    @Test
    fun the_finger_has_the_page_until_it_lifts() {
        val e = BackEasing()
        listOf(0f, 0.1f, 0.35f, 0.2f).forEach { assertEquals(it, e.transform(it), 0f) }
    }

    @Test
    fun let_go_the_page_comes_to_rest() {
        for (at in listOf(0f, 0.05f, 0.3f, 0.8f)) {
            val e = BackEasing()
            e.transform(at)
            e.release()
            assertEquals("no jump from $at", at, e.transform(at), 1e-4f)
            assertEquals(1f, e.transform(1f), 1e-4f)
            val steps = (0..20).map { e.transform(at + (1f - at) * it / 20f) }.zipWithNext { a, b -> b - a }
            assertTrue("never back, from $at: $steps", steps.all { it >= 0f })
            assertTrue("slower and slower, from $at: $steps", steps.zipWithNext().all { (a, b) -> b <= a + 1e-4f })
            assertTrue("at rest, from $at: $steps", steps.last() < steps.average() / 4)
        }
    }

    @Test
    fun let_go_at_the_end_it_is_there() {
        val e = BackEasing()
        e.transform(1f)
        e.release()
        assertEquals(1f, e.transform(1f), 0f)
    }
}
