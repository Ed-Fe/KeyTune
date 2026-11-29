package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Test

class M3uTest {
    @Test
    fun parsesTitlesAndKeepsKeytuneDirectives() {
        val text = "\uFEFF#EXTM3U\n#KEYTUNE-AUTODJ:{\"enabled\":true}\n" +
            "#EXTINF:-1 tvg-name=\"a,b\",Rádio Exemplo\nhttps://exemplo.com/stream\n\nRock\\01.mp3\n#comentário\n"
        val document = M3u.parse(text)
        assertEquals(
            listOf(M3uEntry("https://exemplo.com/stream", "Rádio Exemplo"), M3uEntry("Rock\\01.mp3", null)),
            document.entries,
        )
        assertEquals(listOf("#KEYTUNE-AUTODJ:{\"enabled\":true}"), document.keytuneDirectives)
    }

    @Test
    fun writeRoundTrips() {
        val document = M3uDocument(
            listOf(M3uEntry("Rock/01.mp3", "01.mp3"), M3uEntry("https://x/y", "Minha  rádio")),
            listOf("#KEYTUNE-AUTODJ:{}"),
        )
        val text = M3u.write(document)
        assertEquals("#EXTM3U\n#KEYTUNE-AUTODJ:{}\nRock/01.mp3\n#EXTINF:-1,Minha rádio\nhttps://x/y\n", text)
        assertEquals("Minha rádio", M3u.parse(text).entries[1].title)
    }

    @Test
    fun playlistNameLine() {
        val text = M3u.write(M3uDocument(listOf(M3uEntry("a.mp3")), name = "Para  correr"))
        assertEquals("#EXTM3U\n#PLAYLIST:Para correr\na.mp3\n", text)
        assertEquals("Para correr", M3u.parse(text).name)
    }

    @Test
    fun decodesWindows1252WhenNotUtf8() {
        val bytes = byteArrayOf('M'.code.toByte(), 0xFA.toByte(), 's'.code.toByte())
        assertEquals("Mús", M3u.decode(bytes))
        assertEquals("Mús", M3u.decode("Mús".toByteArray(Charsets.UTF_8)))
    }
}
