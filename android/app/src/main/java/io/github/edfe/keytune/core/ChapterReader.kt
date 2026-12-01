package io.github.edfe.keytune.core

import java.nio.charset.Charset

/**
 * Lê os capítulos guardados no próprio arquivo, sem tocar nele:
 *
 * - MP3: os quadros `CHAP` da etiqueta ID3v2 (2.3 e 2.4), com o título no `TIT2` de dentro.
 * - M4B e M4A: a lista de capítulos do Nero (`moov/udta/chpl`) e a faixa de capítulos do
 *   QuickTime (a faixa de texto que outra faixa aponta em `tref/chap`), que é o que o iTunes
 *   e a maioria dos programas de audiolivro gravam.
 *
 * O arquivo é lido aos pedaços ([Source]), porque um audiolivro passa fácil de 500 MB.
 * Qualquer coisa fora do formato esperado dá lista vazia, nunca erro.
 */
object ChapterReader {
    /** Um arquivo lido aos pedaços. */
    interface Source {
        val size: Long

        /** Até [length] bytes a partir de [offset]; menos no fim do arquivo. */
        fun read(offset: Long, length: Int): ByteArray
    }

    /** Uma lista de bytes já na memória, para os testes. */
    class BytesSource(private val bytes: ByteArray) : Source {
        override val size: Long get() = bytes.size.toLong()
        override fun read(offset: Long, length: Int): ByteArray {
            if (offset >= bytes.size) return ByteArray(0)
            val end = minOf(bytes.size.toLong(), offset + length).toInt()
            return bytes.copyOfRange(offset.toInt(), end)
        }
    }

    private const val MAX_ID3_BYTES = 16 * 1024 * 1024
    private const val MAX_BOX_BYTES = 8 * 1024 * 1024
    private const val MAX_CHAPTERS = 2_000

    fun read(source: Source): List<Chapter> = try {
        val head = source.read(0, 12)
        when {
            head.size >= 10 && head[0] == 'I'.code.toByte() && head[1] == 'D'.code.toByte() && head[2] == '3'.code.toByte() -> readId3(source)
            head.size >= 8 && String(head, 4, 4, Charsets.ISO_8859_1) in MP4_FIRST_BOXES -> readMp4(source)
            else -> emptyList()
        }
    } catch (exc: RuntimeException) {
        emptyList()
    }

    private val MP4_FIRST_BOXES = setOf("ftyp", "moov", "free", "skip", "wide", "mdat")

    // --- ID3v2 -----------------------------------------------------------------

    private fun readId3(source: Source): List<Chapter> {
        val header = source.read(0, 10)
        val major = header[3].toInt()
        if (major != 3 && major != 4) return emptyList()
        val flags = header[5].toInt()
        val size = synchsafe(header, 6)
        if (size <= 0 || size > MAX_ID3_BYTES) return emptyList()
        val tag = source.read(10, size)
        var position = 0
        if (flags and 0x40 != 0 && tag.size >= 4) {
            // Cabeçalho estendido: o tamanho dele vem no começo.
            val extended = if (major == 4) synchsafe(tag, 0) else int32(tag, 0) + 4
            position = extended.coerceIn(0, tag.size)
        }
        val chapters = mutableListOf<Chapter>()
        forEachFrame(tag, position, tag.size, major) { id, start, length ->
            if (id == "CHAP" && chapters.size < MAX_CHAPTERS) chapterFrame(tag, start, length, major)?.let(chapters::add)
        }
        return Chapters.normalize(chapters)
    }

    private inline fun forEachFrame(tag: ByteArray, from: Int, to: Int, major: Int, block: (String, Int, Int) -> Unit) {
        var position = from
        while (position + 10 <= to) {
            if (tag[position].toInt() == 0) break // o resto é preenchimento
            val id = String(tag, position, 4, Charsets.ISO_8859_1)
            val length = if (major == 4) synchsafe(tag, position + 4) else int32(tag, position + 4)
            val start = position + 10
            if (length < 0 || start + length > to) break
            block(id, start, length)
            position = start + length
        }
    }

    private fun chapterFrame(tag: ByteArray, start: Int, length: Int, major: Int): Chapter? {
        val end = start + length
        var position = start
        while (position < end && tag[position].toInt() != 0) position++ // o id do elemento
        position++
        if (position + 16 > end) return null
        val startMs = int32(tag, position).toLong() and 0xFFFFFFFFL
        position += 16
        var title = ""
        forEachFrame(tag, position, end, major) { id, frameStart, frameLength ->
            if (id == "TIT2" && title.isEmpty()) title = textFrame(tag, frameStart, frameLength)
        }
        return Chapter(title, startMs)
    }

    private fun textFrame(tag: ByteArray, start: Int, length: Int): String {
        if (length < 1) return ""
        val charset: Charset = when (tag[start].toInt()) {
            1 -> Charsets.UTF_16
            2 -> Charsets.UTF_16BE
            3 -> Charsets.UTF_8
            else -> Charsets.ISO_8859_1
        }
        return String(tag, start + 1, length - 1, charset).trimEnd('\u0000').substringBefore('\u0000')
    }

    private fun synchsafe(bytes: ByteArray, at: Int): Int =
        ((bytes[at].toInt() and 0x7F) shl 21) or ((bytes[at + 1].toInt() and 0x7F) shl 14) or
            ((bytes[at + 2].toInt() and 0x7F) shl 7) or (bytes[at + 3].toInt() and 0x7F)

    private fun int32(bytes: ByteArray, at: Int): Int =
        ((bytes[at].toInt() and 0xFF) shl 24) or ((bytes[at + 1].toInt() and 0xFF) shl 16) or
            ((bytes[at + 2].toInt() and 0xFF) shl 8) or (bytes[at + 3].toInt() and 0xFF)

    private fun int64(bytes: ByteArray, at: Int): Long =
        (int32(bytes, at).toLong() shl 32) or (int32(bytes, at + 4).toLong() and 0xFFFFFFFFL)

    private fun int16(bytes: ByteArray, at: Int): Int = ((bytes[at].toInt() and 0xFF) shl 8) or (bytes[at + 1].toInt() and 0xFF)

    // --- MP4 ---------------------------------------------------------------------

    /** Uma caixa do MP4: o tipo, onde começa o conteúdo e o tamanho dele. */
    private class Box(val type: String, val dataStart: Long, val dataSize: Long)

    private fun boxes(source: Source, from: Long, to: Long): List<Box> {
        val result = mutableListOf<Box>()
        var position = from
        while (position + 8 <= to && result.size < 10_000) {
            val header = source.read(position, 16)
            if (header.size < 8) break
            var size = int32(header, 0).toLong() and 0xFFFFFFFFL
            val type = String(header, 4, 4, Charsets.ISO_8859_1)
            var headerSize = 8L
            if (size == 1L) {
                if (header.size < 16) break
                size = int64(header, 8)
                headerSize = 16
            } else if (size == 0L) {
                size = to - position
            }
            if (size < headerSize || position + size > to) break
            result += Box(type, position + headerSize, size - headerSize)
            position += size
        }
        return result
    }

    private fun child(source: Source, parent: Box, type: String, skip: Long = 0): Box? =
        boxes(source, parent.dataStart + skip, parent.dataStart + parent.dataSize).firstOrNull { it.type == type }

    private fun data(source: Source, box: Box): ByteArray? =
        if (box.dataSize > MAX_BOX_BYTES) null else source.read(box.dataStart, box.dataSize.toInt())

    private fun readMp4(source: Source): List<Chapter> {
        val moov = boxes(source, 0, source.size).firstOrNull { it.type == "moov" } ?: return emptyList()
        val fromTrack = quickTimeChapters(source, moov)
        if (fromTrack.isNotEmpty()) return fromTrack
        val udta = child(source, moov, "udta") ?: return emptyList()
        val chpl = child(source, udta, "chpl") ?: return emptyList()
        return neroChapters(data(source, chpl) ?: return emptyList())
    }

    /** `chpl`: versão, bandeiras, (na versão 1, 4 bytes), a contagem e, para cada um, o início em 100 ns e o título. */
    private fun neroChapters(bytes: ByteArray): List<Chapter> {
        if (bytes.size < 5) return emptyList()
        var position = 4
        if (bytes[0].toInt() != 0) position += 4
        if (position >= bytes.size) return emptyList()
        val count = bytes[position].toInt() and 0xFF
        position++
        val chapters = mutableListOf<Chapter>()
        repeat(count) {
            if (position + 9 > bytes.size) return@repeat
            val start100ns = int64(bytes, position)
            val length = bytes[position + 8].toInt() and 0xFF
            position += 9
            if (position + length > bytes.size) return@repeat
            chapters += Chapter(String(bytes, position, length, Charsets.UTF_8), start100ns / 10_000)
            position += length
        }
        return Chapters.normalize(chapters)
    }

    private fun quickTimeChapters(source: Source, moov: Box): List<Chapter> {
        val tracks = boxes(source, moov.dataStart, moov.dataStart + moov.dataSize).filter { it.type == "trak" }
        // A faixa de capítulos é a que alguma outra aponta em tref/chap.
        val chapterIds = tracks.mapNotNull { trak ->
            val tref = child(source, trak, "tref") ?: return@mapNotNull null
            val chap = child(source, tref, "chap") ?: return@mapNotNull null
            val bytes = data(source, chap) ?: return@mapNotNull null
            if (bytes.size >= 4) int32(bytes, 0) else null
        }.toSet()
        if (chapterIds.isEmpty()) return emptyList()
        val textTrack = tracks.firstOrNull { trak ->
            val tkhd = child(source, trak, "tkhd")?.let { data(source, it) } ?: return@firstOrNull false
            val id = if (tkhd.isNotEmpty() && tkhd[0].toInt() == 1) int32(tkhd, 20) else int32(tkhd, 12)
            id in chapterIds
        } ?: return emptyList()
        return textTrackChapters(source, textTrack)
    }

    private fun textTrackChapters(source: Source, trak: Box): List<Chapter> {
        val mdia = child(source, trak, "mdia") ?: return emptyList()
        val mdhd = child(source, mdia, "mdhd")?.let { data(source, it) } ?: return emptyList()
        val timescale = (if (mdhd[0].toInt() == 1) int32(mdhd, 20) else int32(mdhd, 12)).toLong() and 0xFFFFFFFFL
        if (timescale <= 0) return emptyList()
        val minf = child(source, mdia, "minf") ?: return emptyList()
        val stbl = child(source, minf, "stbl") ?: return emptyList()
        val stts = child(source, stbl, "stts")?.let { data(source, it) } ?: return emptyList()
        val stsz = child(source, stbl, "stsz")?.let { data(source, it) } ?: return emptyList()
        val stsc = child(source, stbl, "stsc")?.let { data(source, it) } ?: return emptyList()
        val chunkOffsets = child(source, stbl, "stco")?.let { data(source, it) }?.let { offsets(it, wide = false) }
            ?: child(source, stbl, "co64")?.let { data(source, it) }?.let { offsets(it, wide = true) }
            ?: return emptyList()

        // Quando cada amostra começa (stts: grupos de amostras com a mesma duração).
        val starts = mutableListOf<Long>()
        var time = 0L
        val sttsCount = int32(stts, 4)
        for (entry in 0 until sttsCount) {
            val at = 8 + entry * 8
            if (at + 8 > stts.size) break
            val samples = int32(stts, at)
            val delta = int32(stts, at + 4).toLong() and 0xFFFFFFFFL
            repeat(samples.coerceIn(0, MAX_CHAPTERS - starts.size)) {
                starts += time
                time += delta
            }
        }
        // O tamanho de cada amostra (stsz: um tamanho para todas ou um para cada).
        val fixedSize = int32(stsz, 4)
        val sampleCount = int32(stsz, 8).coerceAtMost(starts.size)
        val sizes = (0 until sampleCount).map { index ->
            if (fixedSize != 0) fixedSize else if (12 + index * 4 + 4 <= stsz.size) int32(stsz, 12 + index * 4) else 0
        }
        // Onde cada amostra está (stsc diz quantas amostras cada pedaço tem).
        val sampleOffsets = mutableListOf<Long>()
        val stscCount = int32(stsc, 4)
        var sample = 0
        for (entry in 0 until stscCount) {
            val at = 8 + entry * 12
            if (at + 12 > stsc.size) break
            val firstChunk = int32(stsc, at) - 1
            val perChunk = int32(stsc, at + 4)
            val nextFirst = if (entry + 1 < stscCount && at + 24 <= stsc.size) int32(stsc, at + 12) - 1 else chunkOffsets.size
            for (chunk in firstChunk until nextFirst.coerceAtMost(chunkOffsets.size)) {
                var offset = chunkOffsets[chunk]
                repeat(perChunk) {
                    if (sample < sampleCount) {
                        sampleOffsets += offset
                        offset += sizes[sample]
                        sample++
                    }
                }
            }
        }
        val chapters = sampleOffsets.indices.map { index ->
            val text = source.read(sampleOffsets[index], sizes[index].coerceAtMost(4096))
            Chapter(sampleText(text), starts[index] * 1000 / timescale)
        }
        return Chapters.normalize(chapters)
    }

    /** Uma amostra de texto do QuickTime: 2 bytes com o tamanho e o texto (UTF-8, ou UTF-16 com BOM). */
    private fun sampleText(bytes: ByteArray): String {
        if (bytes.size < 2) return ""
        val length = int16(bytes, 0).coerceAtMost(bytes.size - 2)
        if (length >= 2 && (bytes[2].toInt() and 0xFF) == 0xFE && (bytes[3].toInt() and 0xFF) == 0xFF) {
            return String(bytes, 2, length, Charsets.UTF_16)
        }
        return String(bytes, 2, length, Charsets.UTF_8)
    }

    private fun offsets(bytes: ByteArray, wide: Boolean): List<Long> {
        if (bytes.size < 8) return emptyList()
        val count = int32(bytes, 4)
        val width = if (wide) 8 else 4
        return (0 until count).mapNotNull { index ->
            val at = 8 + index * width
            if (at + width > bytes.size) null
            else if (wide) int64(bytes, at) else int32(bytes, at).toLong() and 0xFFFFFFFFL
        }
    }
}
