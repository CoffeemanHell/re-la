package app.rela.core

import app.rela.RelaApp
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/**
 * The library page's albums as they last came: at start the page shows them until the server answers. Only the account
 * they are of sees them; a logout deletes them.
 */
object LastLibrary {
    private val file get() = File(RelaApp.instance.cacheDir, "library.json")
    private fun who() = Rela.core?.run { setting("url") + " " + setting("user") } ?: ""

    suspend fun read(): List<List<JsonObject>?>? = withContext(Dispatchers.IO) { runCatching { file.readText() }.getOrNull()?.let { open(who(), it) } }

    suspend fun write(lists: List<List<JsonObject>?>) {
        withContext(Dispatchers.IO) { runCatching { file.writeText(pack(who(), lists)) } } // cut short, it is none
    }

    fun forget() {
        file.delete()
    }

    fun pack(who: String, lists: List<List<JsonObject>?>): String =
        JsonObject(mapOf("who" to JsonPrimitive(who), "lists" to JsonArray(lists.map { l -> l?.let(::JsonArray) ?: JsonNull }))).toString()

    fun open(who: String, text: String): List<List<JsonObject>?>? = runCatching {
        val o = Json.parseToJsonElement(text) as JsonObject
        (o["lists"] as JsonArray).takeIf { o["who"].text() == who }?.map { l -> (l as? JsonArray)?.map { it as JsonObject } }
    }.getOrNull()
}
