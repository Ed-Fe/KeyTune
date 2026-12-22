package io.github.edfe.keytune.download

import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class HlsSegmentsTest {
    private val base = "https://cdn.example.com/a/list.m3u8"

    @Test fun listsTheInitializationOnceAndThenEverySegmentInOrder() {
        val playlist = "#EXTM3U\r\n#EXT-X-KEY:METHOD=NONE\r\n#EXT-X-MAP:URI=\"init.mp4\"\r\n#EXTINF:5,\r\n0.m4s\r\n" +
            "#EXT-X-MAP:URI=\"init.mp4\"\r\n#EXTINF:5,\r\n/b/1.m4s\r\n#EXTINF:5,\r\nhttps://other.example.com/2.m4s?x=1\r\n#EXT-X-ENDLIST\r\n"
        assertEquals(
            listOf(
                "https://cdn.example.com/a/init.mp4", "https://cdn.example.com/a/0.m4s",
                "https://cdn.example.com/b/1.m4s", "https://other.example.com/2.m4s?x=1",
            ),
            HlsSegments.parse(playlist, base),
        )
    }

    @Test fun refusesWhatJoiningBytesWouldNotTurnIntoAWholeFile() {
        for (body in listOf(
            "#EXTINF:5,\n0.ts", // ao vivo: sem o fim
            "#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n0.ts\n#EXT-X-ENDLIST",
            "#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n#EXT-X-ENDLIST",
            "#EXT-X-BYTERANGE:10@0\n0.ts\n#EXT-X-ENDLIST",
            "#EXT-X-MAP:URI=\"a\"\n0.ts\n#EXT-X-MAP:URI=\"b\"\n1.ts\n#EXT-X-ENDLIST",
        )) {
            assertThrows(body, UnsupportedDownloadStream::class.java) { HlsSegments.parse("#EXTM3U\n$body", base) }
        }
    }

    @Test fun dropsOnlyALastSegmentTooShortToHoldSound() {
        fun names(vararg seconds: String) = HlsSegments.parse(
            "#EXTM3U\n" + seconds.withIndex().joinToString("") { (i, s) -> "#EXTINF:$s,\n$i.ts\n" } + "#EXT-X-ENDLIST", base,
        ).map { it.substringAfterLast('/') }
        assertEquals(listOf("0.ts"), names("5.0", "0.003"))
        assertEquals(listOf("0.ts", "1.ts"), names("5.0", "0.054"))
        assertEquals(listOf("0.ts", "1.ts", "2.ts"), names("5.0", "0.003", "5.0"))
        assertEquals(listOf("0.ts"), names("0.003"))
    }

    @Test fun encodesNamesThatAreNotValidAddresses() {
        assertEquals(
            listOf("https://cdn.example.com/a/parte%201%5Ba%5D.ts", "https://cdn.example.com/a/%C3%A1%20b.ts?x=%7C", "https://cdn.example.com/a/100%25.ts"),
            HlsSegments.parse("#EXTM3U\nparte 1[a].ts\ná%20b.ts?x=|\n100%.ts\n#EXT-X-ENDLIST", base),
        )
    }

    @Test fun refusesAPageAndAnEmptyList() {
        for (body in listOf("<html></html>", "#EXTM3U\n#EXT-X-ENDLIST", "#EXTM3U\nfile:///etc/hosts\n#EXT-X-ENDLIST")) {
            assertThrows(body, IOException::class.java) { HlsSegments.parse(body, base) }
        }
    }
}
