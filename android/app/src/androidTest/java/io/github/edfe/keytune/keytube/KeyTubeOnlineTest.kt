package io.github.edfe.keytune.keytube

import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.net.HttpURLConnection
import java.net.URL

/**
 * Busca e toca de verdade, pela internet do emulador: confere que a NewPipeExtractor
 * ainda acha músicas e que o endereço do áudio abre com os cabeçalhos que o player manda.
 * Depende do YouTube, então roda num passo à parte do CI, que não derruba a compilação.
 */
@RunWith(AndroidJUnit4::class)
class KeyTubeOnlineTest {
    @Test
    fun searchesAndOpensTheAudio() {
        val songs = KeyTubeExtractor.search("Beethoven Für Elise", KeyTubeExtractor.SearchKind.SONGS).items
        Log.i(TAG, "songs: ${songs.size} first: ${songs.firstOrNull()}")
        assertFalse("no songs found", songs.isEmpty())
        val song = songs.first { it.isPlayable }

        val audio = KeyTubeExtractor.resolveAudio(song.videoId!!)
        Log.i(TAG, "client: ${StreamHeaders.client(audio.url)} expires: ${audio.expiresAtMs}")
        val connection = URL(audio.url).openConnection() as HttpURLConnection
        try {
            audio.headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
            connection.setRequestProperty("Range", "bytes=0-65535")
            val code = connection.responseCode
            Log.i(TAG, "audio status: $code type: ${connection.contentType}")
            assertTrue("audio answered HTTP $code for client ${StreamHeaders.client(audio.url)}", code == 200 || code == 206)
            val bytes = connection.inputStream.use { it.readBytes() }
            assertTrue("audio body is empty", bytes.isNotEmpty())
        } finally {
            connection.disconnect()
        }

        val albums = KeyTubeExtractor.search("Beethoven Symphony 5", KeyTubeExtractor.SearchKind.ALBUMS).items
        Log.i(TAG, "albums: ${albums.size} first: ${albums.firstOrNull()}")
        val album = albums.firstOrNull { it.openRef != null }
        assertNotNull("no album found", album)
        val tracks = KeyTubeExtractor.playlist(album!!.openRef!!).items
        Log.i(TAG, "album tracks: ${tracks.size}")
        assertFalse("album has no tracks", tracks.isEmpty())
    }

    private companion object {
        const val TAG = "KeyTubeOnline"
    }
}
