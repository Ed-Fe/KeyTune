package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LibraryPathIndexTest {
    private val index = LibraryPathIndex(
        mapOf(
            "Rock/Album/01 Abertura.mp3" to "rock-01",
            "Jazz/Album/01 Abertura.mp3" to "jazz-01",
            "Playlists/../Solo.mp3" to "ignored",
            "Solo.mp3" to "solo",
            "Podcasts/Episódio.mp3" to "ep",
        ),
    )

    @Test
    fun resolvesRelativeToThePlaylistFolder() {
        assertEquals("rock-01", index.resolve("Rock", "Album\\01 Abertura.mp3"))
        assertEquals("solo", index.resolve("Playlists", "../Solo.mp3"))
        assertEquals("rock-01", index.resolve("", "rock/album/01 abertura.MP3"))
    }

    @Test
    fun resolvesAbsoluteWindowsPathsBySuffix() {
        assertEquals("jazz-01", index.resolve("Playlists", "C:\\Users\\Eu\\Música\\Jazz\\Album\\01 Abertura.mp3"))
        assertEquals("ep", index.resolve("", "file:///C:/Users/Eu/Podcasts/Epis%C3%B3dio.mp3"))
    }

    @Test
    fun ambiguousOrRemoteGivesNull() {
        assertNull(index.resolve("", "D:\\Outra\\01 Abertura.mp3"))
        assertNull(index.resolve("", "https://exemplo.com/a.mp3"))
        assertNull(index.resolve("", "Nada.mp3"))
    }
}
