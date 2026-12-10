package app.rela.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** How the page follows lyrics the core parsed (`rela_core::lyrics`, where the parsing itself is tested). */
class LyricsTest {
    private fun read(parsed: String) = Lyrics.read(Json.parseToJsonElement(parsed) as JsonObject)

    private val synced = read("""{"synced":true,"offset":0,"lines":[{"start":1000,"value":"bir","side":-1},
        {"start":5000,"value":"iki","side":-1},{"start":10000,"value":"üç","side":-1}]}""")

    @Test
    fun syncedLineAtAPosition() {
        assertTrue(synced.synced)
        assertEquals(-1, synced.lineAt(0.5)) // before the first line
        assertEquals(0, synced.lineAt(4.999))
        assertEquals(1, synced.lineAt(5.0))
        assertEquals(2, synced.lineAt(600.0))
    }

    @Test
    fun offsetMovesTheLines() {
        assertEquals(1, read("""{"synced":true,"offset":500,"lines":[{"start":1000,"value":"a"},{"start":5000,"value":"b"}]}""").lineAt(4.5))
        val later = read("""{"synced":true,"offset":-200,"lines":[{"start":1000,"value":"a"},{"start":5000,"value":"b"}]}""")
        assertEquals(-1, later.lineAt(1.1))
        assertEquals(0, later.lineAt(5.1))
        assertEquals(1, later.lineAt(5.2))
    }

    @Test
    fun unsyncedHasNoCurrentLine() {
        val l = read("""{"synced":false,"offset":0,"lines":[{"start":0,"value":"bir"},{"start":0,"value":"iki"}]}""")
        assertFalse(l.synced)
        assertEquals(listOf("bir", "iki"), l.lines.map { it.text })
        assertEquals(-1, l.lineAt(3.0))
    }

    @Test
    fun nothingReadsAsNoLines() {
        assertTrue(read("{}").lines.isEmpty())
        assertTrue(read("""{"lines":[1,null,"x"]}""").lines.isEmpty())
    }

    @Test
    fun theCoresFieldsAreRead() {
        val l = read("""{"synced":true,"offset":0,"lines":[{"start":0,"value":"","side":0,"gap":true,"until":6000},
            {"start":6000,"value":"Bir iki","side":1,"who":"Mike","bg":"(ooh)","end":8000,"bgEnd":9000,
             "words":[{"start":6000,"value":"Bir "},{"start":6500,"value":"iki"}]}]}""")
        assertEquals(6000L, l.lines[0].gapUntilMs)
        val b = l.lines[1]
        assertEquals(listOf(6000L, 6500L), b.words!!.map { it.startMs })
        assertEquals(listOf(1, "Mike", "(ooh)", 8000L, 9000L, null), listOf(b.side, b.who, b.bg, b.endMs, b.bgEndMs, b.gapUntilMs))
        assertNull(synced.lines[0].words)
    }

    @Test
    fun sidesOnlyInADuet() {
        val duet = read("""{"synced":true,"lines":[{"start":0,"value":"Ben","side":-1},{"start":1000,"value":"Sen","side":1},{"start":2000,"value":"Biz","side":0}]}""")
        assertEquals(listOf(-1, 1, 0), duet.lines.indices.map(duet::side))
        val solo = read("""{"synced":true,"lines":[{"start":0,"value":"Sen","side":1}]}""")
        assertEquals(0, solo.side(0)) // one voice only, even if not the first: no sides
    }

    @Test
    fun namesWhereTheVoiceChanges() {
        val l = read("""{"synced":true,"lines":[{"start":0,"value":"Bir","who":"Chester"},{"start":1000,"value":"İki","who":"Chester"},
            {"start":2000,"value":"","side":0,"gap":true,"until":9000},{"start":9000,"value":"Üç","who":"Mike"}]}""")
        assertEquals(listOf("Chester", null, null, "Mike"), l.lines.indices.map(l::nameAt)) // breaks do not count
        val one = read("""{"synced":true,"lines":[{"start":0,"value":"a","who":"Limp Bizkit"}]}""")
        assertNull(one.nameAt(0)) // one name alone is not shown
    }

    @Test
    fun breakProgress() {
        val l = read("""{"synced":true,"lines":[{"start":0,"value":"","side":0,"gap":true,"until":6000},{"start":6000,"value":"a"}]}""")
        assertEquals(0, l.lineAt(3.0))
        assertEquals(0.5f, l.gapDone(0, 3.0))
        assertEquals(0f, l.gapDone(1, 6.5)) // a sung line
    }

    @Test
    fun sungWordFollowsThePosition() {
        val l = read("""{"synced":true,"offset":100,"lines":[{"start":0,"value":"a b c",
            "words":[{"start":0,"value":"a "},{"start":1000,"value":"b "},{"start":2000,"value":"c"}]}]}""")
        assertEquals(0, l.wordAt(0, 0.5))
        assertEquals(1, l.wordAt(0, 0.95)) // offset 100 ms: words light up sooner
        assertEquals(2, l.wordAt(0, 9.0))
        assertEquals(-1, synced.wordAt(0, 2.0)) // no word timing
    }
}
