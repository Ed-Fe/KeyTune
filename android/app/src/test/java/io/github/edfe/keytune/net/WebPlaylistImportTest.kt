package io.github.edfe.keytune.net

import io.github.edfe.keytune.core.M3uEntry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WebPlaylistImportTest {
    @Test fun importsNamedChannelsAndOnlyResolvesWebEntriesRelativeToThePlaylist() {
        val result = WebPlaylistImport.parse(
            "https://example.org/lists/br.m3u",
            """
            #EXTM3U
            #PLAYLIST:Brasil
            #EXTINF:-1 tvg-name="TV, Cultura",TV Cultura
            ../live/cultura.m3u8
            #EXTINF:-1,Canal Brasil
            https://streams.example.org/tv?id=brasil
            #KEYTUNE-AUTODJ:unexpected
            file:///data/private.mp4
            content://library/media/1
            javascript:alert(1)
            https://user:pass@example.org/program.mp4
            https://example.org/lists/nested.m3u
            """.trimIndent(),
        )
        assertFalse(result.hls)
        assertEquals("Brasil", result.name)
        assertEquals(
            listOf(
                M3uEntry("https://example.org/live/cultura.m3u8", "TV Cultura"),
                M3uEntry("https://streams.example.org/tv?id=brasil", "Canal Brasil"),
            ),
            result.entries,
        )
    }

    @Test fun hlsManifestWithM3uExtensionIsNotImportedAsAListOfSegments() {
        val url = "https://example.org/watch.m3u"
        val result = WebPlaylistImport.parse(url, "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nsegment.ts\n")
        assertTrue(result.hls)
        assertEquals(url, result.address)
        assertTrue(result.entries.isEmpty())
    }
}
