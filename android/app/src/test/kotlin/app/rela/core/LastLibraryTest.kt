package app.rela.core

import java.io.File
import kotlin.concurrent.thread
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class LastLibraryTest {
    private val lists = listOf(listOf(JsonObject(mapOf("id" to JsonPrimitive("al1")))), null, emptyList())

    @Test
    fun it_comes_back_as_it_was() {
        assertEquals(lists, LastLibrary.open("me", LastLibrary.pack("me", lists)))
    }

    @Test
    fun another_accounts_is_not_shown() {
        assertNull(LastLibrary.open("you", LastLibrary.pack("me", lists)))
    }

    @Test
    fun a_file_cut_short_is_none() {
        assertNull(LastLibrary.open("me", LastLibrary.pack("me", lists).dropLast(3)))
        assertNull(LastLibrary.open("me", ""))
    }

    @Test
    fun a_logout_during_a_write_leaves_no_file() {
        val f = File.createTempFile("library", ".json")
        lateinit var out: Thread
        LastLibrary.write(f, "old") {
            out = thread { LastLibrary.forget(f) }
            out.join(200) // it should wait for the write
            true
        }
        out.join()
        assertFalse(f.exists())
    }

    @Test
    fun a_write_after_the_logout_makes_no_file() {
        val f = File.createTempFile("library", ".json")
        LastLibrary.forget(f)
        LastLibrary.write(f, "old") { false }
        assertFalse(f.exists())
    }
}
