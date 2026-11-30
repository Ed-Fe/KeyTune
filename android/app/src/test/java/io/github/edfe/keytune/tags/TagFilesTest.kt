package io.github.edfe.keytune.tags

import io.github.edfe.keytune.core.TagRules
import io.github.edfe.keytune.core.TagRules.CoverAction
import io.github.edfe.keytune.core.TagRules.Field
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** Grava de verdade em arquivos pequenos de cada formato (em test/resources/tags). */
class TagFilesTest {
    private val folder: File = Files.createTempDirectory("keytune-tags").toFile()

    @After
    fun cleanUp() {
        folder.deleteRecursively()
    }

    private fun resource(name: String): ByteArray = javaClass.getResourceAsStream("/tags/$name")!!.use { it.readBytes() }

    private fun copy(name: String): File = File(folder, name).apply { writeBytes(resource(name)) }

    @Test
    fun everyFormatKeepsTheFourFieldsAndTheCover() {
        val jpeg = TagRules.Cover(resource("cover.jpg"), TagRules.MIME_JPEG)
        val png = TagRules.Cover(resource("cover.png"), TagRules.MIME_PNG)
        for (name in listOf("id3v24.mp3", "untagged.mp3", "tagged.flac", "tagged.ogg", "tagged.m4a")) {
            val file = copy(name)
            val cover = if (name.endsWith(".ogg")) png else jpeg
            TagFiles.write(
                file,
                TagRules.Changes(
                    mapOf(Field.TITLE to "Canção", Field.ARTIST to "Banda", Field.ALBUM to "Álbum", Field.TRACK to "4/10"),
                    CoverAction.REPLACE,
                    cover,
                ),
            )
            val written = TagFiles.read(file, name)
            assertEquals(name, "Canção", written.title)
            assertEquals(name, "Banda", written.artist)
            assertEquals(name, "Álbum", written.album)
            assertEquals(name, "4/10", written.track)
            assertEquals(name, cover.mime, written.coverMime)

            TagFiles.write(file, TagRules.Changes(mapOf(Field.TRACK to "5", Field.ALBUM to ""), CoverAction.REMOVE))
            val emptied = TagFiles.read(file, name)
            assertEquals(name, "5", emptied.track)
            assertEquals(name, "", emptied.album)
            assertEquals(name, "Canção", emptied.title)
            assertFalse(name, emptied.hasCover)
        }
    }

    @Test
    fun anMp3WithoutTagsGetsId3v23AndOneWith24KeepsIt() {
        val untagged = copy("untagged.mp3")
        TagFiles.write(untagged, TagRules.Changes(mapOf(Field.TITLE to "Nova")))
        assertEquals(3, untagged.readBytes()[3].toInt())
        val tagged = copy("id3v24.mp3")
        assertEquals("3/12", TagFiles.read(tagged, "x").track)
        TagFiles.write(tagged, TagRules.Changes(mapOf(Field.TITLE to "Nova")))
        assertEquals(4, tagged.readBytes()[3].toInt())
    }

    @Test
    fun unsupportedAndDamagedFilesGiveAProblem() {
        val opus = File(folder, "faixa.opus").apply { writeBytes(ByteArray(16)) }
        try {
            TagFiles.read(opus, "x")
            fail()
        } catch (exc: TagFiles.TagFileException) {
            assertEquals(TagFiles.Problem.UNSUPPORTED, exc.problem)
        }
        val damaged = File(folder, "faixa.mp3").apply { writeBytes(ByteArray(16)) }
        try {
            TagFiles.read(damaged, "x")
            fail()
        } catch (exc: TagFiles.TagFileException) {
            assertTrue(exc.problem == TagFiles.Problem.DAMAGED)
        }
    }
}
