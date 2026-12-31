package app.rela.core

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import uniffi.rela.Core
import uniffi.rela.CoreListener
import uniffi.rela.DeckFactory
import uniffi.rela.PlayerChanges
import uniffi.rela.PlayerState
import uniffi.rela.SubwaveState
import uniffi.rela.SyncNote
import uniffi.rela.SyncState
import uniffi.rela.setLanguage

/**
 * The Rust core of this process and what it last said. RelaService starts it and stops it; screens read the flows
 * and call [core] (or [ask] for what a page shows or does).
 */
object Rela {
    private var running: Core? = null

    private val _player = MutableStateFlow<PlayerState?>(null)
    val player = _player.asStateFlow()
    private val _queue = MutableStateFlow<List<Song>>(emptyList())
    val queue = _queue.asStateFlow()
    private val _refusals = MutableSharedFlow<String>(extraBufferCapacity = 4)
    /** Why what the listener asked for was not done (the queue is full, the song is not saved). */
    val refusals = _refusals.asSharedFlow()
    private val _sync = MutableStateFlow<SyncState?>(null)
    val sync = _sync.asStateFlow()
    private val _syncNotes = MutableSharedFlow<SyncNote>(extraBufferCapacity = 16)
    val syncNotes = _syncNotes.asSharedFlow()
    private val _subwave = MutableStateFlow<SubwaveState?>(null)
    val subwave = _subwave.asStateFlow()

    private val replies = ConcurrentHashMap<ULong, CompletableDeferred<String?>>()
    private val ids = AtomicLong(0)

    /** Null while the service isn't running. */
    val core: Core? get() = running

    /** Certificates are Android's to judge: the core needs the app's context for it, before it first connects. */
    private external fun initTls(context: Context)

    @Synchronized
    fun start(context: Context, decks: DeckFactory): Core = running ?: run {
        System.loadLibrary("rela") // for initTls: JNA, which makes the other calls, loads it for itself only
        initTls(context.applicationContext)
        setLanguage(context.resources.configuration.locales[0].language) // the app's language (per-app or the system's)
        val net = context.getSystemService(ConnectivityManager::class.java)
        val mobile = net.getNetworkCapabilities(net.activeNetwork)?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true
        Core(context.filesDir.path, context.cacheDir.path, mobile, decks, Listener).also { running = it; it.refresh() }
    }

    /** Saves the queue, says bye to followers, frees the core. */
    @Synchronized
    fun stop() {
        val c = running ?: return
        running = null
        c.persistNow()
        c.stopSync(true)
        c.destroy()
        replies.values.forEach { it.cancel() }
        replies.clear()
    }

    /** Waits while a saved login connects, as at start: until then the core has only what is on disk. */
    suspend fun connected() {
        _player.first { it != null && (it.online || it.offline || !it.connecting) }
    }

    /** The core's answer to [what] (the names are in docs/themes.md), or null when it failed (the core shows why in status). */
    suspend fun ask(what: String, args: Map<String, Any?> = emptyMap()): JsonElement? {
        connected()
        val c = running ?: return null
        val id = ids.incrementAndGet().toULong()
        val reply = CompletableDeferred<String?>()
        replies[id] = reply
        try {
            if (!c.ask(id, what, paramsJson(args))) return null
            return reply.await()?.let(Json::parseToJsonElement)
        } finally {
            replies.remove(id) // a screen that went away: its reply is dropped
        }
    }

    private object Listener : CoreListener {
        override fun onPlayer(changes: PlayerChanges, state: PlayerState, queueJson: String?) {
            if (queueJson != null) _queue.value = Song.list(Json.parseToJsonElement(queueJson))
            val out = _player.value?.signedIn == true && !state.signedIn
            _player.value = state
            if (out) LastLibrary.forget() // after the state, which a write looks at
            if (changes.refused) _refusals.tryEmit(state.status)
        }

        override fun onReply(id: ULong, json: String, call: Boolean) {
            val r = replies.remove(id) ?: return
            if (call) r.complete(json.takeIf { it != "null" }) else r.cancel()
        }

        override fun onSync(note: SyncNote, state: SyncState) {
            _sync.value = state
            _syncNotes.tryEmit(note)
        }

        override fun onSubwave(state: SubwaveState) {
            _subwave.value = state
        }

        override fun onSubwaveTick(elapsedMs: Long) {
            _subwave.value = _subwave.value?.copy(elapsedMs = elapsedMs) // same thread as onSubwave
        }
    }
}

/** Kotlin values (String, Number, Boolean, List of those) as the JSON object the core's ask takes. */
fun paramsJson(params: Map<String, Any?>): String = JsonObject(params.mapValues { (_, v) -> toJson(v) }).toString()

private fun toJson(v: Any?): JsonElement = when (v) {
    null -> JsonNull
    is JsonElement -> v
    is String -> kotlinx.serialization.json.JsonPrimitive(v)
    is Number -> kotlinx.serialization.json.JsonPrimitive(v)
    is Boolean -> kotlinx.serialization.json.JsonPrimitive(v)
    is List<*> -> kotlinx.serialization.json.JsonArray(v.map(::toJson))
    else -> kotlinx.serialization.json.JsonPrimitive(v.toString())
}

fun json(text: String): JsonObject = (runCatching { Json.parseToJsonElement(text) }.getOrNull() as? JsonObject) ?: JsonObject(emptyMap())
