package app.rela.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LyricsTest {
    private fun reply(structured: String) = Json.parseToJsonElement("""{"lyricsList":{"structuredLyrics":$structured}}""") as JsonObject

    private val synced = """{"synced":true,"line":[{"start":1000,"value":"bir"},{"start":5000,"value":"iki"},{"start":10000,"value":"üç"}]}"""

    @Test
    fun syncedLineAtAPosition() {
        val l = Lyrics.from(reply("[$synced]"))
        assertTrue(l.synced)
        assertEquals(-1, l.lineAt(0.5)) // before the first line
        assertEquals(0, l.lineAt(4.999))
        assertEquals(1, l.lineAt(5.0))
        assertEquals(2, l.lineAt(600.0))
    }

    @Test
    fun offsetShowsLinesSooner() {
        val l = Lyrics.from(reply("""[{"synced":true,"offset":500,"line":[{"start":1000,"value":"a"},{"start":5000,"value":"b"}]}]"""))
        assertEquals(1, l.lineAt(4.5))
    }

    @Test
    fun unsyncedFallback() {
        val l = Lyrics.from(reply("""[{"synced":false,"line":[{"value":"bir"},{"value":"iki"}]}]"""))
        assertFalse(l.synced)
        assertEquals(listOf("bir", "iki"), l.lines.map { it.text })
        assertEquals(-1, l.lineAt(3.0))
    }

    @Test
    fun syncedMainTrackWins() {
        val unsynced = """{"synced":false,"line":[{"value":"düz"}]}"""
        val translation = """{"kind":"translation","synced":true,"line":[{"start":0,"value":"çeviri"}]}"""
        assertEquals("bir", Lyrics.from(reply("[$unsynced,$translation,$synced]")).lines[0].text)
        assertEquals("çeviri", Lyrics.from(reply("[$translation]")).lines[0].text) // only a translation: show it
    }

    @Test
    fun wordTagsAreStripped() {
        val l = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"<00:00.10>Merhaba <00:00.80>dünya"}]}]"""))
        assertEquals("Merhaba dünya", l.lines[0].text)
    }

    @Test
    fun nothingWithoutLyrics() {
        assertTrue(Lyrics.from(JsonObject(emptyMap())).lines.isEmpty())
    }

    @Test
    fun oneTrackAsSubwaveSendsIt() {
        val t = Json.parseToJsonElement("""{"synced":true,"offset":-200,"lines":[{"start":1000,"value":"a"},{"start":5000,"value":"b"}]}""") as JsonObject
        val l = Lyrics.of(t)
        assertEquals(listOf("a", "b"), l.lines.map { it.text })
        assertEquals(-1, l.lineAt(1.1)) // offset -200: lines show later
        assertEquals(0, l.lineAt(5.1))
        assertEquals(1, l.lineAt(5.2))
    }

    @Test
    fun wordTagsBecomeWords() {
        val l = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"<00:00.10>Merhaba <00:00.80>dünya"}]}]"""))
        assertEquals("Merhaba dünya", l.lines[0].text)
        assertEquals(listOf(100L, 800L), l.lines[0].words!!.map { it.startMs })
        assertEquals("Merhaba dünya", l.lines[0].words!!.joinToString("") { it.text }) // words keep their spaces
    }

    @Test
    fun cuesSplitTheLine() {
        val l = Lyrics.from(reply("""[{"synced":true,"line":[{"start":1000,"value":"Hey there"}],
            "cueLine":[{"index":0,"value":"Hey there","cue":[{"start":1000,"value":"Hey"},{"start":1500,"value":"there"}]}]}]"""))
        assertEquals(listOf("Hey ", "there"), l.lines[0].words!!.map { it.text })
        assertEquals(listOf(1000L, 1500L), l.lines[0].words!!.map { it.startMs })
    }

    @Test
    fun cuesThatDoNotMatchKeepThePlainLine() {
        val l = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"abc"}],
            "cueLine":[{"index":0,"value":"abc","cue":[{"start":0,"value":"xyz"}]}]}]"""))
        assertEquals("abc", l.lines[0].text)
        assertEquals(null, l.lines[0].words)
    }

    @Test
    fun agentsPlaceTheVoices() {
        val l = Lyrics.from(reply("""[{"synced":true,"agents":[{"id":"a","role":"main"},{"id":"b","role":"voice"},{"id":"c","role":"group"}],
            "line":[{"start":0,"value":"Ben"},{"start":1000,"value":"Sen"},{"start":2000,"value":"Biz ve onlar"}],
            "cueLine":[{"index":0,"value":"Ben","agentId":"a","cue":[{"start":0,"value":"Ben"}]},
                       {"index":1,"value":"Sen","agentId":"b","cue":[{"start":1000,"value":"Sen"}]},
                       {"index":2,"start":2000,"value":"Biz","agentId":"a","cue":[{"start":2000,"value":"Biz"}]},
                       {"index":2,"start":2500,"value":"ve onlar","agentId":"c","cue":[{"start":2500,"value":"ve"},{"start":2700,"value":"onlar"}]}]}]"""))
        assertEquals(listOf("Ben", "Sen", "Biz", "ve onlar"), l.lines.map { it.text })
        assertEquals(listOf(-1, 1, -1, 0), l.lines.indices.map(l::side))
        assertEquals(3, l.lineAt(2.6)) // a shared line: each part has its own start
        assertEquals(listOf("ve ", "onlar"), l.lines[3].words!!.map { it.text })
    }

    @Test
    fun lrcVoicePrefix() {
        val l = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"v1: <00:00.00>Ben"},{"start":1000,"value":"v2:Sen"}]}]"""))
        assertEquals(listOf("Ben", "Sen"), l.lines.map { it.text })
        assertEquals(listOf(-1, 1), l.lines.indices.map(l::side))
        val solo = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"v1: Ben"}]}]"""))
        assertEquals(0, solo.side(0)) // one voice only: no sides
        assertEquals(0, Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"v2: Sen"}]}]""")).side(0)) // even if not the first
    }

    @Test
    fun duetPartsInStartOrder() {
        val l = Lyrics.from(reply("""[{"synced":true,"agents":[{"id":"a","role":"main"},{"id":"b","role":"voice"}],
            "line":[{"start":0,"value":"Bir iki"},{"start":1000,"value":"Üç"}],
            "cueLine":[{"index":0,"start":0,"value":"Bir","agentId":"a","cue":[{"start":0,"value":"Bir"}]},
                       {"index":0,"start":2000,"value":"iki","agentId":"b","cue":[{"start":2000,"value":"iki"}]},
                       {"index":1,"start":1000,"value":"Üç","agentId":"a","cue":[{"start":1000,"value":"Üç"}]}]}]"""))
        assertEquals(listOf("Bir", "Üç", "iki"), l.lines.map { it.text })
        assertEquals(1, l.lineAt(1.5)) // the line at 1000 ms is not held back by the part at 2000 ms
    }

    @Test
    fun singerNamesAndBackingVocals() {
        val l = Lyrics.from(reply("""[{"synced":true,"agents":[{"id":"a","role":"main","name":"Chester"},{"id":"b","role":"voice","name":"Mike"},{"id":"c","role":"bg"}],
            "line":[{"start":0,"value":"Bir"},{"start":1000,"value":"İki"},{"start":2000,"value":"Üç"}],
            "cueLine":[{"index":0,"value":"Bir","agentId":"a","cue":[{"start":0,"value":"Bir"}]},
                       {"index":1,"value":"İki","agentId":"a","cue":[{"start":1000,"value":"İki"}]},
                       {"index":2,"start":2000,"value":"Üç","agentId":"b","cue":[{"start":2000,"value":"Üç"}]},
                       {"index":2,"start":2200,"value":"(üç)","agentId":"c","cue":[{"start":2200,"value":"(üç)"}]}]}]"""))
        assertEquals(listOf("Bir", "İki", "Üç"), l.lines.map { it.text }) // backing vocals are no line of their own
        assertEquals(listOf("Chester", null, "Mike"), l.lines.indices.map(l::nameAt)) // a name where the voice changes
        assertEquals("(üç)", l.lines[2].bg)
    }

    @Test
    fun instrumentalBreaks() {
        val l = Lyrics.of(Json.parseToJsonElement("""{"synced":true,"lines":[{"start":6000,"value":"a","end":7000},{"start":20000,"value":""},
            {"start":30000,"value":"b"},{"start":31000,"value":""},{"start":32000,"value":"c"}]}""") as JsonObject)
        assertEquals(listOf(true, false, true, true, false, false, false), l.lines.map { it.gapUntilMs != null }) // a 1 s empty line is no break
        assertEquals(7000L, l.lines[2].startMs)
        assertEquals(20000L, l.lines[2].gapUntilMs)
        assertEquals(0, l.lineAt(3.0))
        assertEquals(0.5f, l.gapDone(0, 3.0))
        assertEquals(0f, l.gapDone(1, 6.5)) // a sung line
    }

    @Test
    fun breakEdges() {
        fun of(j: String) = Lyrics.of(Json.parseToJsonElement(j) as JsonObject)
        assertEquals(1, of("""{"synced":true,"offset":1000,"lines":[{"start":5000,"value":"a"}]}""").lines.size) // shown at 4 s: no intro break
        assertEquals(-2000L, of("""{"synced":true,"offset":-2000,"lines":[{"start":4000,"value":"a"}]}""").lines[0].startMs)
        val run = of("""{"synced":true,"lines":[{"start":0,"value":"a"},{"start":1000,"value":""},{"start":3000,"value":""},{"start":7000,"value":"b"}]}""")
        assertEquals(listOf(null, 7000L, null), run.lines.map { it.gapUntilMs }) // empty lines in a row are one break
        val overlap = of("""{"synced":true,"lines":[{"start":0,"value":"A","end":20000},{"start":1000,"value":"B","end":2000},
            {"start":10000,"value":"C","end":11000},{"start":30000,"value":"D"}]}""")
        assertEquals("ABC-D", overlap.lines.joinToString("") { if (it.gapUntilMs != null) "-" else it.text }) // no break while A still sings
        assertEquals(20000L, overlap.lines[3].startMs)
        val under = of("""{"synced":true,"lines":[{"start":0,"value":"A","end":20000},{"start":1000,"value":""},
            {"start":10000,"value":"C"},{"start":12000,"value":""},{"start":30000,"value":"D"}]}""")
        assertEquals(listOf(null, null, null, 30000L, null), under.lines.map { it.gapUntilMs }) // the empty line under A is no break
        assertEquals(20000L, under.lines[3].startMs)
        // the lyric itself, not the intro break before it
        assertEquals(null, of("""{"synced":true,"lines":[{"start":5000,"value":"a","end":4000}]}""").lines.last().endMs) // an end before its start is none
        assertEquals(null, of("""{"synced":true,"lines":[{"start":5000,"value":"a","end":"x"}]}""").lines.last().endMs)
        assertEquals(9000L, of("""{"synced":true,"lines":[{"start":5000,"value":"a","end":9000}]}""").lines.last().endMs)
        val bgOnly = of("""{"synced":true,"agents":[{"id":"a","role":"main"},{"id":"b","role":"bg"}],"line":[{"start":0,"value":""},{"start":9000,"value":"b"}],
            "cueLine":[{"index":0,"value":"","agentId":"a","cue":[]},{"index":0,"value":"ooh","agentId":"b","cue":[]}]}""")
        assertEquals(listOf("ooh", null), bgOnly.lines.map { it.bg }) // backing vocals alone are no break
    }

    @Test
    fun navidromeTiming() {
        val l = Lyrics.from(reply("""[{"synced":true,"agents":[{"id":"v1","role":"main","name":"Limp Bizkit"}],
            "line":[{"start":1000,"value":"Abcd efgh"},{"start":20000,"value":"Son"}],
            "cueLine":[{"index":0,"start":1000,"end":3000,"value":"Abcd efgh","agentId":"v1","cue":[{"start":1000,"end":2000,"value":"Abcd "},{"start":2000,"end":3000,"value":"efgh"}]},
                       {"index":1,"start":20000,"end":21000,"value":"Son","agentId":"v1","cue":[{"start":20000,"end":21000,"value":"Son"}]}]}]"""))
        assertEquals(3000L, l.lines[0].endMs) // cueLine.end ends the line
        assertEquals(3000L, l.lines[1].startMs); assertEquals(20000L, l.lines[1].gapUntilMs) // so a break follows it
        assertEquals(null, l.nameAt(0)) // one name alone is not shown
        assertEquals(0.5f, l.wordDone(0, 0, 1.5))
        assertEquals(0.75f, l.wordDone(0, 1, 2.75))
        val lrc = Lyrics.from(reply("""[{"synced":true,"line":[{"start":0,"value":"<00:00.00>a <00:01.00>b"}]}]"""))
        assertEquals(0.5f, lrc.wordDone(0, 0, 0.5)) // no cue end: the next word's start
        assertEquals(1f, lrc.wordDone(0, 1, 1.2)) // the last word with no end is sung whole
    }

    @Test
    fun backingVocalsHoldTheBreak() {
        val l = Lyrics.from(reply("""[{"synced":true,"agents":[{"id":"a","role":"main"},{"id":"b","role":"bg"}],
            "line":[{"start":0,"value":"Bir (iki)","end":12000},{"start":20000,"value":"Üç"}],
            "cueLine":[{"index":0,"start":0,"end":1000,"value":"Bir","agentId":"a","cue":[{"start":0,"end":1000,"value":"Bir"}]},
                       {"index":0,"start":0,"end":10000,"value":"(iki)","agentId":"b","cue":[{"start":0,"end":10000,"value":"(iki)"}]},
                       {"index":1,"start":20000,"end":21000,"value":"Üç","agentId":"a","cue":[{"start":20000,"end":21000,"value":"Üç"}]}]}]"""))
        assertEquals(12000L, l.lines[0].endMs) // line.end outlasts its cue
        assertEquals(10000L, l.lines[0].bgEndMs)
        assertEquals(12000L, l.lines[1].startMs) // the break waits for both
        assertEquals(0.5f, l.wordDone(0, 0, 0.5)) // the words still follow their own end
    }

    @Test
    fun sungWordFollowsThePosition() {
        val l = Lyrics.from(reply("""[{"synced":true,"offset":100,"line":[{"start":0,"value":"<00:00.00>a <00:01.00>b <00:02.00>c"}]}]"""))
        assertEquals(0, l.wordAt(0, 0.5))
        assertEquals(1, l.wordAt(0, 0.95)) // offset 100 ms: words light up sooner
        assertEquals(2, l.wordAt(0, 9.0))
        assertEquals(-1, Lyrics.from(reply("[$synced]")).wordAt(0, 2.0)) // no word timing
    }

    @Test
    fun subwaveLinesCarryWordsToo() {
        val t = Json.parseToJsonElement("""{"synced":true,"lines":[{"start":0,"value":"<00:00.00>a <00:00.50>b"}]}""") as JsonObject
        assertEquals(2, Lyrics.of(t).lines[0].words!!.size)
    }
}
