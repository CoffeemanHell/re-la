package app.rela.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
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
}
