package app.rela.ui.library

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A playlist's rows as a list; the server takes a removal by its row number, so the rows shown must be the server's. */
class LoadStateTest {
    private val scope = CoroutineScope(Dispatchers.Unconfined)
    private var server = listOf("A", "B", "C")
    private var sent = 0

    private fun loaded() = LoadState<List<String>>(scope).also { st -> scope.launch { st.fetched { server } } }

    /** Removes row [i]; the server does it and answers once [answer] is there. */
    private fun LoadState<List<String>>.remove(i: Int, answer: CompletableDeferred<Boolean>) {
        val rows = value!!
        edit(rows, rows.filterIndexed { n, _ -> n != i }) {
            sent++
            answer.await().also { ok -> if (ok) server = server.filterIndexed { n, _ -> n != i } }
        }
    }

    @Test
    fun oneEditAtATime() {
        val st = loaded()
        val answer = CompletableDeferred<Boolean>()
        st.remove(0, answer)
        st.remove(0, answer) // a page opened again has the same state: still on its way
        assertEquals(1, sent)
        assertEquals(listOf("B", "C"), st.value)
        answer.complete(true)
        st.remove(0, CompletableDeferred(true))
        assertEquals(listOf("C"), server)
        assertEquals(server, st.value)
    }

    @Test
    fun aRefreshWaitsForTheEdit() {
        val st = loaded()
        val answer = CompletableDeferred<Boolean>()
        st.remove(0, answer)
        st.refresh()
        scope.launch { st.fetched { server } }
        assertEquals("not the rows from before the removal", listOf("B", "C"), st.value)
        answer.complete(true)
        assertEquals(listOf("B", "C"), st.value)
        assertFalse(st.loading)
    }

    @Test
    fun noEditDuringARefreshOrAfterAFailedOne() {
        val st = loaded()
        st.refresh() // the fetch starts with the next frame
        st.remove(0, CompletableDeferred(true))
        assertEquals(0, sent)
        scope.launch { st.fetched { null } }
        st.remove(0, CompletableDeferred(true))
        assertTrue(st.failed)
        assertEquals(0, sent)
    }

    @Test
    fun noEditOfRowsThatAreGone() {
        val st = loaded()
        val old = st.value!!
        server = listOf("X", "A", "B", "C")
        st.refresh()
        scope.launch { st.fetched { server } }
        st.edit(old, old.drop(1)) { sent++; true } // tapped before the new rows were drawn
        assertEquals(0, sent)
        assertEquals(server, st.value)
    }

    @Test
    fun aRefusedEditIsTakenBackAndReadAgain() {
        val st = loaded()
        val before = st.gen
        st.remove(0, CompletableDeferred(false))
        assertEquals(listOf("A", "B", "C"), st.value)
        assertEquals("the answer may be lost, not the edit", before + 1, st.gen)
        assertTrue(st.loading)
    }

    @Test
    fun whatIsOnDiskShowsUntilTheServerAnswers() {
        val st = LoadState<List<String>>(scope)
        val answer = CompletableDeferred<List<String>?>()
        st.show(listOf("old"))
        scope.launch { st.fetched { answer.await() } }
        assertEquals(listOf("old"), st.value)
        assertTrue(st.loading)
        answer.complete(server)
        assertEquals(server, st.value)
        st.show(listOf("old")) // too late
        assertEquals(server, st.value)
        assertFalse(st.loading)
    }
}
