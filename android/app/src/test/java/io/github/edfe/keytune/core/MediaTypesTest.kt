package io.github.edfe.keytune.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MediaTypesTest {
    @Test
    fun recognizesAudioAndPlaylists() {
        assertTrue(MediaTypes.isPlayableName("Música.FLAC"))
        assertTrue(MediaTypes.isPlayableName("sem extensão", "audio/mpeg"))
        assertFalse(MediaTypes.isPlayableName("capa.jpg", "image/jpeg"))
        assertTrue(MediaTypes.isPlaylistName("Favoritas.m3u8"))
        assertFalse(MediaTypes.isPlayableName("lista.m3u", "audio/x-mpegurl"))
        assertEquals("Favoritas", MediaTypes.baseName("Favoritas.m3u8"))
    }

    @Test
    fun remoteLocations() {
        assertTrue(MediaTypes.isRemote("HTTPS://exemplo.com/radio"))
        assertFalse(MediaTypes.isRemote("C:\\Músicas\\a.mp3"))
    }
}
