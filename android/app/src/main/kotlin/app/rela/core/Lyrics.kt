package app.rela.core

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull
import uniffi.rela.lyricsJson

/**
 * A song's lyrics as the page shows them: the core (`rela_core::lyrics`) works out the lines, their word timing, voices
 * and breaks for both apps; this follows the position through them.
 */
data class Lyrics(val lines: List<Line>, val synced: Boolean, val offsetMs: Long) {
    /** The main voice and another one both sing: the main voice goes on the left, the other on the right. */
    val duet = lines.any { it.side == 1 } && lines.any { it.side == -1 }

    /** Where line [i] sits: -1 left, 0 middle, 1 right; the middle unless a duet. */
    fun side(i: Int): Int = if (duet) lines.getOrNull(i)?.side ?: 0 else 0

    /** A timed word or syllable; [text] keeps the spaces after it, so the words joined give the line back. */
    data class Word(val startMs: Long, val text: String)
    /** [side]: -1 the main voice, 1 another voice, 0 a group (songLyrics v2 agents, or LRC `v1:`/`v2:`); [who]: the singer's name;
     *  [bg]: backing vocals sung with it; [gapUntilMs]: set on an instrumental break, which lasts until then; [endMs]: line.end. */
    data class Line(
        val startMs: Long, val text: String, val words: List<Word>? = null, val side: Int = -1,
        val who: String? = null, val bg: String? = null, val gapUntilMs: Long? = null, val endMs: Long? = null, val bgEndMs: Long? = null,
    )

    /** The singer's name to show above line [i]: where the voice changes (breaks do not count), else null. */
    fun nameAt(i: Int): String? {
        val l = lines.getOrNull(i) ?: return null
        if (!named || l.who == null || l.gapUntilMs != null) return null
        val before = lines.subList(0, i).lastOrNull { it.gapUntilMs == null }
        return if (before?.who == l.who) null else l.who
    }

    /** How far the break at [line] has run at [seconds], 0..1; 0 when [line] is not a break. */
    fun gapDone(line: Int, seconds: Double): Float {
        val l = lines.getOrNull(line) ?: return 0f
        val until = l.gapUntilMs ?: return 0f
        return ((seconds * 1000 - (l.startMs - offsetMs)) / maxOf(1L, until - l.startMs)).toFloat().coerceIn(0f, 1f)
    }

    /** The sung line at [seconds]; -1 before the first line or when not synced. */
    fun lineAt(seconds: Double): Int {
        if (!synced) return -1
        val ms = seconds * 1000
        var k = -1
        for ((i, l) in lines.withIndex()) if (l.startMs - offsetMs <= ms) k = i else break
        return k
    }

    /** The sung word of [line] at [seconds]; -1 before its first word, or when the line has no word timing. */
    /** Two or more singers have names: one name alone (often the band's) tells nothing. */
    private val named = lines.filter { it.gapUntilMs == null }.mapNotNull { it.who }.distinct().size > 1

    fun wordAt(line: Int, seconds: Double): Int {
        val words = lines.getOrNull(line)?.words ?: return -1
        if (!synced) return -1
        val ms = seconds * 1000
        var k = -1
        for ((i, w) in words.withIndex()) if (w.startMs - offsetMs <= ms) k = i else break
        return k
    }

    companion object {
        /** A getLyricsBySongId answer: the main track, synced if there is one (the core picks and parses it). */
        fun from(reply: JsonObject): Lyrics = read(json(lyricsJson(reply.toString())))

        /** Lyrics as the core gives them (`rela_core::lyrics`): {synced, offset, lines}, SUB/WAVE's too. */
        fun read(parsed: JsonObject): Lyrics {
            fun ms(o: JsonObject, k: String): Long? = (o[k] as? JsonPrimitive)?.longOrNull
            val lines = parsed.listOf("lines").map { l ->
                Line(
                    startMs = ms(l, "start") ?: 0, text = l["value"].text(),
                    words = (l["words"] as? JsonArray)?.mapNotNull { (it as? JsonObject)?.let { w -> Word(ms(w, "start") ?: 0, w["value"].text()) } },
                    side = ms(l, "side")?.toInt() ?: -1, who = l["who"].text().ifEmpty { null }, bg = l["bg"].text().ifEmpty { null },
                    gapUntilMs = if ((l["gap"] as? JsonPrimitive)?.booleanOrNull == true) ms(l, "until") else null,
                    endMs = ms(l, "end"), bgEndMs = ms(l, "bgEnd"),
                )
            }
            return Lyrics(lines, (parsed["synced"] as? JsonPrimitive)?.booleanOrNull == true, ms(parsed, "offset") ?: 0)
        }
    }
}
