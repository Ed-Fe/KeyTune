package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream

class ChaptersTest {
    private val three = listOf(Chapter("Abertura", 0), Chapter("Entrevista", 60_000), Chapter("Fim", 120_000))

    @Test
    fun normalizeSortsAndDropsDuplicates() {
        val result = Chapters.normalize(listOf(Chapter("  B  dois ", 5_000), Chapter("", 0), Chapter("A", 0), Chapter("C", 5_000)))
        assertEquals(listOf(Chapter("A", 0), Chapter("B dois", 5_000)), result)
        assertEquals(emptyList<Chapter>(), Chapters.normalize(listOf(Chapter("Só", 0))))
    }

    @Test
    fun navigation() {
        assertEquals(1, Chapters.indexAt(three, 61_000))
        assertEquals(1, Chapters.nextIndex(three, 0))
        assertNull(Chapters.nextIndex(three, 119_900))
        // Passados 3 segundos, "anterior" volta ao começo do capítulo atual.
        assertEquals(1, Chapters.previousIndex(three, 65_000))
        assertEquals(0, Chapters.previousIndex(three, 61_000))
        assertNull(Chapters.previousIndex(three, 1_000))
    }

    @Test
    fun fromSeconds() {
        assertEquals(
            listOf(Chapter("Um", 0), Chapter("Dois", 90_500)),
            Chapters.fromSeconds(listOf("Um" to 0.0, "Dois" to 90.5, null to Double.NaN)),
        )
    }

    // --- Arquivos -------------------------------------------------------------

    private fun int32(value: Long) = byteArrayOf((value shr 24).toByte(), (value shr 16).toByte(), (value shr 8).toByte(), value.toByte())
    private fun int64(value: Long) = int32(value shr 32) + int32(value and 0xFFFFFFFFL)
    private fun synchsafe(value: Int) = byteArrayOf((value shr 21 and 0x7F).toByte(), (value shr 14 and 0x7F).toByte(), (value shr 7 and 0x7F).toByte(), (value and 0x7F).toByte())

    private fun id3Frame(id: String, body: ByteArray, major: Int) =
        id.toByteArray() + (if (major == 4) synchsafe(body.size) else int32(body.size.toLong())) + byteArrayOf(0, 0) + body

    private fun chap(element: String, startMs: Long, title: String, major: Int): ByteArray {
        val tit2 = id3Frame("TIT2", byteArrayOf(3) + title.toByteArray(Charsets.UTF_8), major)
        val body = element.toByteArray() + byteArrayOf(0) + int32(startMs) + int32(0) + int32(0xFFFFFFFFL) + int32(0xFFFFFFFFL) + tit2
        return id3Frame("CHAP", body, major)
    }

    private fun id3(major: Int, vararg frames: ByteArray): ByteArray {
        val body = frames.fold(ByteArray(0)) { acc, frame -> acc + frame } + ByteArray(20)
        return "ID3".toByteArray() + byteArrayOf(major.toByte(), 0, 0) + synchsafe(body.size) + body + ByteArray(100)
    }

    @Test
    fun readsId3Chapters() {
        for (major in listOf(3, 4)) {
            val file = id3(major, chap("c2", 30_000, "Segundo", major), chap("c1", 0, "Primeiro ção", major))
            assertEquals(
                listOf(Chapter("Primeiro ção", 0), Chapter("Segundo", 30_000)),
                ChapterReader.read(ChapterReader.BytesSource(file)),
            )
        }
    }

    private fun box(type: String, vararg content: ByteArray): ByteArray {
        val body = content.fold(ByteArray(0)) { acc, part -> acc + part }
        return int32(8L + body.size) + type.toByteArray() + body
    }

    @Test
    fun readsNeroChapters() {
        fun entry(startMs: Long, title: String) = int64(startMs * 10_000) + byteArrayOf(title.length.toByte()) + title.toByteArray()
        val chpl = box("chpl", byteArrayOf(1, 0, 0, 0), int32(0), byteArrayOf(2), entry(0, "Intro"), entry(45_000, "Parte 1"))
        val file = box("ftyp", "M4B ".toByteArray(), int32(0)) + box("moov", box("udta", chpl)) + box("mdat", ByteArray(32))
        assertEquals(listOf(Chapter("Intro", 0), Chapter("Parte 1", 45_000)), ChapterReader.read(ChapterReader.BytesSource(file)))
    }

    @Test
    fun readsQuickTimeChapterTrack() {
        fun sample(text: String) = byteArrayOf(0, text.length.toByte()) + text.toByteArray()
        val samples = listOf(sample("Um"), sample("Dois"), sample("Três".replace("ê", "e")))
        val mdatData = samples.fold(ByteArray(0)) { acc, s -> acc + s }
        val ftyp = box("ftyp", "M4B ".toByteArray(), int32(0))

        fun tkhd(id: Long) = box("tkhd", int32(0), int32(0), int32(0), int32(id), ByteArray(64))
        fun build(mdatOffset: Long): ByteArray {
            val audio = box("trak", tkhd(1), box("tref", box("chap", int32(2))))
            val offsets = mutableListOf<Long>()
            var at = mdatOffset
            samples.forEach { offsets += at; at += it.size }
            val stbl = box(
                "stbl",
                box("stts", int32(0), int32(2), int32(2), int32(30), int32(1), int32(15)),
                box("stsz", int32(0), int32(0), int32(3), int32(samples[0].size.toLong()), int32(samples[1].size.toLong()), int32(samples[2].size.toLong())),
                box("stsc", int32(0), int32(1), int32(1), int32(1), int32(1)),
                box("stco", int32(0), int32(3), int32(offsets[0]), int32(offsets[1]), int32(offsets[2])),
            )
            val mdhd = box("mdhd", int32(0), int32(0), int32(0), int32(1), int32(0), ByteArray(4))
            val text = box("trak", tkhd(2), box("mdia", mdhd, box("minf", stbl)))
            return ftyp + box("moov", audio, text)
        }
        val head = build(0)
        val file = build(head.size + 8L) + box("mdat", mdatData)
        val chapters = ChapterReader.read(ChapterReader.BytesSource(file))
        assertEquals(listOf(Chapter("Um", 0), Chapter("Dois", 30_000), Chapter("Tres", 60_000)), chapters)
    }

    @Test
    fun anythingElseGivesNothing() {
        assertTrue(ChapterReader.read(ChapterReader.BytesSource(ByteArray(0))).isEmpty())
        assertTrue(ChapterReader.read(ChapterReader.BytesSource("ID3garbage".toByteArray())).isEmpty())
        assertTrue(ChapterReader.read(ChapterReader.BytesSource(box("moov", box("udta", box("chpl", byteArrayOf(0)))))).isEmpty())
    }
}
