package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadFilenameTest {
    private val playlist = DownloadFilename.PlaylistPosition("Favoritas", 7, 125)

    @Test
    fun retainsOriginalPositionAndWidthWhenTracksAreSkipped() {
        assertEquals("007 - Artista - Música", DownloadFilename.stem(null, true, playlist, "Artista", "Música"))
        assertEquals("07 - Música", DownloadFilename.stem(null, true,
            DownloadFilename.PlaylistPosition("Favoritas", 7, 9), "", "Música"))
        assertNull(DownloadFilename.stem(null, true, null, "Artista", "Música"))
        assertNull(DownloadFilename.stem(null, false, playlist, "Artista", "Música"))
    }

    @Test
    fun rendersAliasesAndDoesNotDuplicateTheNumber() {
        assertEquals("Favoritas - 007 - Música", DownloadFilename.stem(
            "{playlist} - {NUMBER} - {titulo}", true, playlist, "Artista", "Música",
        ))
        assertEquals("007 - Música", DownloadFilename.stem("{título}", true, playlist, "", "Música"))
        assertEquals("Música", DownloadFilename.stem("{número}_{artista} - {título}", false, playlist, "", "Música"))
        assertEquals("007 - Música", DownloadFilename.stem("{número}_{artista} - {título}", true, playlist, "", "Música"))
    }

    @Test
    fun rejectsPathsUnsafeSyntaxAndUnknownFields() {
        assertTrue(DownloadFilename.valid("{artista} - {title}"))
        for (invalid in listOf("", " ", "{artist", "}}", "{album}", "../{title}", "p\\{título}", "%(title)s",
            "{título}\n", "\u007f", "😀".repeat(81))) {
            assertFalse(invalid, DownloadFilename.valid(invalid))
        }
    }

    @Test
    fun sanitizesMetadataAndPreservesUnicodeBoundaries() {
        assertEquals("A_B", DownloadFilename.stem("{title}", false, null, "", "A/B"))
        assertEquals("_NUL .mix", DownloadFilename.stem("{title}", false, null, "", "NUL .mix"))
        val nearLimit = "a".repeat(119)
        assertEquals(nearLimit, DownloadFilename.stem("{title}", false, null, "", nearLimit + "😀"))
        assertEquals("Não informado", DownloadFilename.stem("{artista}", false, null, "", "Não informado"))
    }
}
