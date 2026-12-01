package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class LrcTest {
    @Test
    fun parsesAndSortsTimedLines() {
        assertEquals(
            listOf(Lrc.Line(1000, "Primeira"), Lrc.Line(12_500, "Segunda")),
            Lrc.parse("[00:12.50]Segunda\n[00:01.00]Primeira\n"),
        )
    }

    @Test
    fun fractionPrecisionAndMissingFraction() {
        val lines = Lrc.parse("[01:02]a\n[01:02.5]b\n[01:02.123]c\n[01:02:25]d")
        assertEquals(listOf(62_000L, 62_123L, 62_250L, 62_500L), lines.map { it.timeMs })
    }

    @Test
    fun repeatedChorusWithSeveralTimestamps() {
        val lines = Lrc.parse("[00:10.00][00:30.00]Refrão\n[00:20.00]Verso")
        assertEquals(listOf(10_000L to "Refrão", 20_000L to "Verso", 30_000L to "Refrão"), lines.map { it.timeMs to it.text })
    }

    @Test
    fun metadataTagsAndUntimedLinesAreSkipped() {
        assertEquals(listOf(Lrc.Line(5000, "Letra")), Lrc.parse("[ar:Artista]\n[ti:Música]\nsem tempo\n\n[00:05.00]Letra"))
    }

    @Test
    fun emptyTimedLineIsKeptAsABreak() {
        assertEquals(listOf("Canta", "", "Volta"), Lrc.parse("[00:05.00]Canta\n[00:09.00]\n[00:15.00]Volta").map { it.text })
    }

    @Test
    fun offsetShiftsLinesEarlier() {
        assertEquals(listOf(0L, 9500L), Lrc.parse("[offset:+500]\n[00:10.00]a\n[00:00.20]b").map { it.timeMs })
    }

    @Test
    fun wordTimestampsAreRemoved() {
        assertEquals("Olá mundo", Lrc.parse("[00:01.00]<00:01.00>Olá <00:01.50>mundo").first().text)
    }

    @Test
    fun windowsLineEndingsAndEmptyInput() {
        assertEquals(2, Lrc.parse("[00:01.00]a\r\n[00:02.00]b\r\n").size)
        assertEquals(emptyList<Lrc.Line>(), Lrc.parse(""))
        assertEquals(emptyList<Lrc.Line>(), Lrc.parse(null))
    }

    @Test
    fun plainText() {
        assertEquals("a\n\nb", Lrc.plainText(Lrc.parse("[00:01.00]a\n[00:02.00]\n[00:03.00]b")))
    }

    @Test
    fun lineIndexAt() {
        val lines = Lrc.parse("[00:05.00]a\n[00:10.00]b\n[00:20.00]c")
        assertEquals(-1, Lrc.lineIndexAt(lines, 0))
        assertEquals(-1, Lrc.lineIndexAt(lines, 4_990))
        assertEquals(0, Lrc.lineIndexAt(lines, 5_000))
        assertEquals(0, Lrc.lineIndexAt(lines, 9_900))
        assertEquals(1, Lrc.lineIndexAt(lines, 10_000))
        assertEquals(2, Lrc.lineIndexAt(lines, 999_000))
        assertEquals(-1, Lrc.lineIndexAt(emptyList(), 3_000))
    }
}
