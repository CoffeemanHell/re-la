package app.rela.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull

/**
 * A song's lyrics from getLyricsBySongId (OpenSubsonic structuredLyrics): the main track, synced if there is one.
 * Word timing as the desktop's LyricsData.qml reads it: enhanced LRC `<mm:ss.xx>` tags, or `cueLine` (songLyrics v2).
 */
data class Lyrics(val lines: List<Line>, val synced: Boolean, val offsetMs: Long) {
    /** The main voice and another one both sing: the main voice goes on the left, the other on the right. */
    val duet = lines.any { it.side == 1 } && lines.any { it.side == -1 }

    /** Where line [i] sits: -1 left, 0 middle, 1 right; the middle unless a duet. */
    fun side(i: Int): Int = if (duet) lines.getOrNull(i)?.side ?: 0 else 0

    /** A timed word or syllable; [text] keeps the spaces after it, so the words joined give the line back. */
    data class Word(val startMs: Long, val text: String)
    /** [side]: -1 the main voice, 1 another voice, 0 a group or backing vocals (songLyrics v2 agents, or LRC `v1:`/`v2:`). */
    data class Line(val startMs: Long, val text: String, val words: List<Word>? = null, val side: Int = -1)

    /** The sung line at [seconds]; -1 before the first line or when not synced. */
    fun lineAt(seconds: Double): Int {
        if (!synced) return -1
        val ms = seconds * 1000
        var k = -1
        for ((i, l) in lines.withIndex()) if (l.startMs - offsetMs <= ms) k = i else break
        return k
    }

    /** The sung word of [line] at [seconds]; -1 before its first word, or when the line has no word timing. */
    fun wordAt(line: Int, seconds: Double): Int {
        val words = lines.getOrNull(line)?.words ?: return -1
        if (!synced) return -1
        val ms = seconds * 1000
        var k = -1
        for ((i, w) in words.withIndex()) if (w.startMs - offsetMs <= ms) k = i else break
        return k
    }

    companion object {
        private val tag = Regex("<(\\d+):(\\d+(?:\\.\\d+)?)>")
        private val voice = Regex("^\\s*v(\\d+):\\s*")

        /** Enhanced LRC: a tag before each word; whitespace between tags joins the word before it. */
        private fun split(start: Long, raw: String): Line {
            // "v1:" / "v2:" / "v1000:" before a line (enhanced LRC duets): who sings it, v1000 being everyone
            val who = voice.find(raw)?.groupValues?.get(1)
            val side = when (who) { null, "1" -> -1; "1000" -> 0; else -> 1 }
            val value = if (who == null) raw else raw.replaceFirst(voice, "")
            if (!tag.containsMatchIn(value)) return Line(start, value.trim(), side = side)
            val words = mutableListOf<Word>()
            var at = 0
            var t0 = start
            fun take(t: String) {
                if (t.isNotBlank()) words += Word(t0, t)
                else if (words.isNotEmpty()) words[words.lastIndex] = words.last().let { it.copy(text = it.text + t) }
            }
            for (m in tag.findAll(value)) {
                take(value.substring(at, m.range.first))
                t0 = Math.round((m.groupValues[1].toDouble() * 60 + m.groupValues[2].toDouble()) * 1000)
                at = m.range.last + 1
            }
            take(value.substring(at))
            return Line(start, words.joinToString("") { it.text }.trim(), words.ifEmpty { null }, side)
        }

        /** cueLine[].cue: timed pieces of line[index], found in order in cueLine.value; a piece not found keeps the line plain.
         *  With agents (songLyrics v2) each cueLine is one singer's part: a line sung by several becomes one line per part. */
        private fun withCues(lines: List<Line>, cueLines: List<JsonObject>, agents: List<JsonObject>): List<Line> {
            val role = agents.associate { it["id"].text() to it["role"].text() }
            val parts = cueLines.groupBy { Song(it).num("index").toInt() }
            val out = lines.flatMapIndexed { i, l ->
                val cs = parts[i] ?: return@flatMapIndexed listOf(l)
                cs.map { c ->
                    val side = when (role[c["agentId"].text()]) { null -> l.side; "main" -> -1; "voice" -> 1; else -> 0 }
                    val v = c["value"].text()
                    // one of several parts: its own text and start, even without word timing
                    val base = if (cs.size > 1) Line(if (c.containsKey("start")) Song(c).num("start").toLong() else l.startMs, v, side = side) else l.copy(side = side)
                    val cues = c.listOf("cue")
                    var at = 0
                    val pos = cues.map { q -> v.indexOf(q["value"].text(), at).also { if (it >= 0) at = it + q["value"].text().length } }
                    if (cues.isEmpty() || pos.any { it < 0 }) base
                    else base.copy(text = v, words = cues.mapIndexed { k, q -> Word(Song(q).num("start").toLong(), v.substring(if (k == 0) 0 else pos[k], pos.getOrElse(k + 1) { v.length })) })
                }
            }
            // a later part must not come before the next line: lineAt reads the lines in start order (sortedBy keeps ties in order)
            return if (parts.values.any { it.size > 1 }) out.sortedBy { it.startMs } else out
        }

        fun from(reply: JsonObject): Lyrics {
            val all = reply["lyricsList"].obj().listOf("structuredLyrics")
            val main = all.filter { it["kind"].text().let { k -> k.isEmpty() || k == "main" } }.ifEmpty { all }
            val synced: (JsonObject) -> Boolean = { (it["synced"] as? JsonPrimitive)?.booleanOrNull == true }
            return of(main.firstOrNull(synced) ?: main.firstOrNull() ?: return Lyrics(emptyList(), false, 0))
        }

        /** One track: a structuredLyrics entry (`line`) or SUB/WAVE's lyrics (`lines`, same line shape). */
        fun of(track: JsonObject): Lyrics {
            val lines = (track.listOf("line") + track.listOf("lines")).map { split(Song(it).num("start").toLong(), it["value"].text()) }
            return Lyrics(withCues(lines, track.listOf("cueLine"), track.listOf("agents")), (track["synced"] as? JsonPrimitive)?.booleanOrNull == true, Song(track).num("offset").toLong())
        }
    }
}
