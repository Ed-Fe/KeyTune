package io.github.edfe.keytune.core

import io.github.edfe.keytune.core.TagRules.CoverAction
import io.github.edfe.keytune.core.TagRules.Field
import io.github.edfe.keytune.core.TagRules.FileTags
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TagRulesTest {
    private val jpeg = byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0xFF.toByte(), 0xE0.toByte()) + "capa-jpeg".toByteArray()
    private val png = byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(), 0x0D, 0x0A, 0x1A, 0x0A) + "capa".toByteArray()

    @Test
    fun trackParsing() {
        assertEquals(TagRules.Track(3, null), TagRules.parseTrack("3"))
        assertEquals(TagRules.Track(3, 12), TagRules.parseTrack(" 03 / 12 "))
        assertEquals(TagRules.Track(null, null), TagRules.parseTrack(""))
        assertNull(TagRules.parseTrack("0"))
        assertNull(TagRules.parseTrack("3/0"))
        assertNull(TagRules.parseTrack("faixa 3"))
        assertEquals("3/12", TagRules.normalizeTrack("03/12"))
        assertEquals("faixa", TagRules.normalizeTrack("faixa"))
    }

    @Test
    fun coverTypeComesFromTheBytes() {
        assertEquals(TagRules.MIME_JPEG, TagRules.coverMimeFor(jpeg))
        assertEquals(TagRules.MIME_PNG, TagRules.coverMimeFor(png))
        assertEquals("", TagRules.coverMimeFor("GIF89a".toByteArray()))
    }

    @Test
    fun imageSizeFromTheHeader() {
        val image = javaClass.getResourceAsStream("/tags/cover.png")!!.use { it.readBytes() }
        assertEquals(40 to 30, TagRules.imageSize(image))
        val photo = javaClass.getResourceAsStream("/tags/cover.jpg")!!.use { it.readBytes() }
        assertEquals(64 to 48, TagRules.imageSize(photo))
        assertNull(TagRules.imageSize(jpeg))
    }

    @Test
    fun whichFilesAreAccepted() {
        assertTrue(TagRules.isTaggable("faixa.MP3"))
        assertTrue(TagRules.isTaggable("faixa.oga"))
        assertTrue(TagRules.isTaggable("livro.m4b"))
        assertFalse(TagRules.isTaggable("faixa.opus"))
        assertFalse(TagRules.isTaggable("faixa.wav"))
        assertFalse(TagRules.isTaggable(""))
    }

    @Test
    fun initialValuesShowWhatEveryFileShares() {
        val files = listOf(FileTags("a", artist = "Banda", album = "Disco", title = "Um"), FileTags("b", artist = "Banda", album = "Outro"))
        val initial = TagRules.initialValues(files)
        assertEquals("Banda" to false, initial[Field.ARTIST])
        assertEquals("" to true, initial[Field.ALBUM])
        assertEquals("" to false, initial[Field.TRACK])
    }

    @Test
    fun aFieldLeftAsItWasIsNotWritten() {
        val files = listOf(FileTags("a", album = "Disco", title = "Um"), FileTags("b", album = "Outro", title = "Dois"))
        val plan = TagRules.plan(files, mapOf(Field.TITLE to "", Field.ALBUM to "", Field.ARTIST to "Banda", Field.TRACK to ""))
        assertEquals(listOf("a" to mapOf(Field.ARTIST to "Banda"), "b" to mapOf(Field.ARTIST to "Banda")), plan.map { it.first.id to it.second.fields })
    }

    @Test
    fun emptyingASharedFieldKeepsIt() {
        val files = listOf(FileTags("a", artist = "Banda"), FileTags("b", artist = "Banda"))
        assertEquals(emptyList<Any>(), TagRules.plan(files, mapOf(Field.ARTIST to "  ")))
    }

    @Test
    fun explicitClearRemovesMixedValuesWithoutTouchingOtherFields() {
        val files = listOf(
            FileTags("a", artist = "Um", title = "Primeira", album = "Disco"),
            FileTags("b", artist = "Outro", title = "Segunda", album = "Disco"),
            FileTags("c", title = "Terceira", album = "Disco"),
        )
        val plan = TagRules.plan(files, emptyMap(), clearFields = setOf(Field.ARTIST))
        assertEquals(
            listOf("a" to mapOf(Field.ARTIST to ""), "b" to mapOf(Field.ARTIST to "")),
            plan.map { it.first.id to it.second.fields },
        )
    }

    @Test
    fun editOnlyTheSelectedTrack() {
        val files = listOf(FileTags("a", artist = "Um", track = "01"), FileTags("b", artist = "Outro", track = "02"))
        val plan = TagRules.plan(listOf(files[1]), mapOf(Field.ARTIST to "Novo", Field.TRACK to "02"))
        assertEquals(listOf("b" to mapOf(Field.ARTIST to "Novo")), plan.map { it.first.id to it.second.fields })
    }

    @Test
    fun numberingTakesPrecedenceOverExplicitClear() {
        val files = listOf(FileTags("a", track = "7/12"), FileTags("b", track = "3"))
        val plan = TagRules.plan(files, emptyMap(), numberInOrder = true, clearFields = setOf(Field.TRACK))
        assertEquals(listOf(mapOf(Field.TRACK to "1/12"), mapOf(Field.TRACK to "2")), plan.map { it.second.fields })
    }

    @Test
    fun filesThatAlreadyHaveTheValueAreLeftAlone() {
        assertEquals(emptyList<Any>(), TagRules.plan(listOf(FileTags("a", album = "Disco")), mapOf(Field.ALBUM to "Disco")))
    }

    @Test
    fun numberingInListOrder() {
        val files = listOf(FileTags("a", track = "7"), FileTags("b", track = "2"), FileTags("c", track = "3"))
        val plan = TagRules.plan(files, mapOf(Field.TRACK to ""), numberInOrder = true)
        assertEquals(listOf("a" to mapOf(Field.TRACK to "1")), plan.map { it.first.id to it.second.fields })
    }

    @Test
    fun numberingKeepsTheTotalTheFileHad() {
        val files = listOf(FileTags("a", track = "2/12"), FileTags("b", track = "2/12"), FileTags("c", track = "9/2"))
        val plan = TagRules.plan(files, mapOf(Field.TRACK to "2/12"), numberInOrder = true)
        assertEquals(
            listOf("a" to mapOf(Field.TRACK to "1/12"), "c" to mapOf(Field.TRACK to "3")),
            plan.map { it.first.id to it.second.fields },
        )
    }

    @Test
    fun removingTheCoverSkipsFilesWithoutOne() {
        val files = listOf(FileTags("a", coverMime = TagRules.MIME_JPEG, coverSize = 10), FileTags("b"))
        val plan = TagRules.plan(files, emptyMap(), coverAction = CoverAction.REMOVE)
        assertEquals(listOf("a" to CoverAction.REMOVE), plan.map { it.first.id to it.second.coverAction })
        val replace = TagRules.plan(files, emptyMap(), coverAction = CoverAction.REPLACE, cover = TagRules.Cover(jpeg, TagRules.MIME_JPEG))
        assertEquals(2, replace.size)
        assertEquals(emptyList<Any>(), TagRules.plan(files, emptyMap(), coverAction = CoverAction.KEEP))
    }
}
