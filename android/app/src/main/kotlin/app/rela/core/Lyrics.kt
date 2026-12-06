package app.rela.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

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
    data class Word(val startMs: Long, val text: String, val endMs: Long? = null)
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

    /** How far [word] of [line] has run at [seconds], 0..1: it ends at its cue's end, else where the next word starts,
     *  else at the line's end; without any of those it is sung whole (1). */
    fun wordDone(line: Int, word: Int, seconds: Double): Float {
        val l = lines.getOrNull(line) ?: return 0f
        val w = l.words?.getOrNull(word) ?: return 0f
        val end = w.endMs ?: l.words.getOrNull(word + 1)?.startMs ?: l.endMs ?: return 1f
        return ((seconds * 1000 - (w.startMs - offsetMs)) / maxOf(1L, end - w.startMs)).toFloat().coerceIn(0f, 1f)
    }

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
            val name = agents.associate { it["id"].text() to it["name"].text().ifEmpty { null } }
            val parts = cueLines.groupBy { Song(it).num("index").toInt() }
            val out = lines.flatMapIndexed { i, l ->
                val cs = parts[i] ?: return@flatMapIndexed listOf(l)
                val got = mutableListOf<Line>()
                val bgs = mutableMapOf<Int, StringBuilder>() // backing vocals by the part they go under
                val bgEnds = mutableMapOf<Int, Long>() // and when they end: no break while they still sing
                for (c in cs) {
                    val r = role[c["agentId"].text()]
                    val v = c["value"].text()
                    // backing vocals go under the part before them, unless the line has no other part
                    // shortcut: they are shown plain, without word timing
                    if (r == "bg" && got.isNotEmpty()) {
                        // shortcut: 300 characters of them per line keep one row's layout small; a real song has far fewer
                        val b = bgs.getOrPut(got.lastIndex) { StringBuilder() }
                        if (b.length < 300) { if (b.isNotEmpty()) b.append(' '); b.append(v) }
                        (c["end"] as? JsonPrimitive)?.longOrNull?.let { e -> bgEnds[got.lastIndex] = maxOf(e, bgEnds[got.lastIndex] ?: e) }
                        continue
                    }
                    val side = when (r) { null -> l.side; "main" -> -1; "voice" -> 1; else -> 0 }
                    val who = name[c["agentId"].text()]
                    // one of several parts: its own text and start, even without word timing
                    val base = if (cs.size > 1) Line(if (c.containsKey("start")) Song(c).num("start").toLong() else l.startMs, v, side = side, who = who, endMs = l.endMs)
                               else l.copy(side = side, who = who)
                    // the part's end (Navidrome sends it on cueLine only): breaks after the line are found from it
                    // (the later of it and line.end: the line may run on past this part)
                    val ended = (c["end"] as? JsonPrimitive)?.longOrNull?.takeIf { it > base.startMs }?.let { base.copy(endMs = maxOf(it, base.endMs ?: it)) } ?: base
                    val cues = c.listOf("cue")
                    var at = 0
                    val pos = cues.map { q -> v.indexOf(q["value"].text(), at).also { if (it >= 0) at = it + q["value"].text().length } }
                    got += if (cues.isEmpty() || pos.any { it < 0 }) ended
                    else ended.copy(text = v, words = cues.mapIndexed { k, q ->
                        val start = Song(q).num("start").toLong()
                        Word(start, v.substring(if (k == 0) 0 else pos[k], pos.getOrElse(k + 1) { v.length }), (q["end"] as? JsonPrimitive)?.longOrNull?.takeIf { it > start })
                    })
                }
                // bgEndMs: when the backing vocals end, apart from endMs, which the words' progress reads
                got.mapIndexed { k, g -> bgs[k]?.let { g.copy(bg = it.take(300).toString(), bgEndMs = bgEnds[k]?.takeIf { e -> e > g.startMs }) } ?: g }
            }
            // a later part must not come before the next line: lineAt reads the lines in start order (sortedBy keeps ties in order)
            return if (parts.values.any { it.size > 1 }) out.sortedBy { it.startMs } else out
        }

        /** Instrumental breaks of 5 s or more become lines of their own: before the first line (on the playback clock,
         *  so after [offsetMs]), a run of empty LRC lines, and the time after the latest end so far (songLyrics v2
         *  line.end; lines may overlap) up to the next line. They sit in the middle. */
        private fun withGaps(lines: List<Line>, offsetMs: Long): List<Line> {
            val min = 5000
            if (lines.isEmpty()) return lines
            val out = mutableListOf<Line>()
            if (lines[0].startMs - offsetMs >= min) out += Line(offsetMs, "", side = 0, gapUntilMs = lines[0].startMs)
            fun blank(l: Line) = l.words == null && l.bg == null && l.text.isBlank() // backing vocals alone are still singing
            var latest = Long.MIN_VALUE
            var i = 0
            while (i < lines.size) {
                val l = lines[i]
                if (blank(l)) {
                    var j = i + 1
                    while (j < lines.size && blank(lines[j])) j++
                    val start = maxOf(l.startMs, latest) // no break while an earlier line still sings
                    if (j < lines.size && lines[j].startMs - start >= min) out += l.copy(startMs = start, side = 0, gapUntilMs = lines[j].startMs) // the empty lines after it are part of it
                    else out += lines.subList(i, j) // too short: the run stays as it is, walked once
                    i = j
                    continue
                }
                out += l
                i++
                val end = listOfNotNull(l.endMs, l.bgEndMs).maxOrNull() ?: continue
                latest = maxOf(latest, end)
                val next = lines.getOrNull(i)
                if (next != null && next.startMs - latest >= min) out += Line(latest, "", side = 0, gapUntilMs = next.startMs)
            }
            return out
        }

        fun from(reply: JsonObject): Lyrics {
            val all = reply["lyricsList"].obj().listOf("structuredLyrics")
            val main = all.filter { it["kind"].text().let { k -> k.isEmpty() || k == "main" } }.ifEmpty { all }
            val synced: (JsonObject) -> Boolean = { (it["synced"] as? JsonPrimitive)?.booleanOrNull == true }
            return of(main.firstOrNull(synced) ?: main.firstOrNull() ?: return Lyrics(emptyList(), false, 0))
        }

        /** One track: a structuredLyrics entry (`line`) or SUB/WAVE's lyrics (`lines`, same line shape). */
        fun of(track: JsonObject): Lyrics {
            val lines = (track.listOf("line") + track.listOf("lines")).map {
                val l = split(Song(it).num("start").toLong(), it["value"].text())
                // an end not after the start is none: a break must not come before its line
                l.copy(endMs = (it["end"] as? JsonPrimitive)?.longOrNull?.takeIf { e -> e > l.startMs })
            }
            val synced = (track["synced"] as? JsonPrimitive)?.booleanOrNull == true
            val cued = withCues(lines, track.listOf("cueLine"), track.listOf("agents"))
            val offset = Song(track).num("offset").toLong()
            return Lyrics(if (synced) withGaps(cued, offset) else cued, synced, offset)
        }
    }
}
