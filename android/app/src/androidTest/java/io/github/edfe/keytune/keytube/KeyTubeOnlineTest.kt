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
        val failures = mutableListOf<String>()
        step("songs", failures) {
            val songs = KeyTubeExtractor.search("Beethoven Für Elise", KeyTubeExtractor.SearchKind.SONGS).items
            Log.i(TAG, "songs: ${songs.size} first: ${songs.firstOrNull()}")
            assertFalse("no songs found", songs.isEmpty())
            val song = songs.first { it.isPlayable }
            step("audio", failures) { openAudio(song.videoId!!) }
        }
        step("albums", failures) {
            val albums = KeyTubeExtractor.search("Beethoven Symphony 5", KeyTubeExtractor.SearchKind.ALBUMS).items
            Log.i(TAG, "albums: ${albums.size} first: ${albums.firstOrNull()}")
            val album = albums.firstOrNull { it.openRef != null }
            assertNotNull("no album found", album)
            val tracks = KeyTubeExtractor.playlist(album!!.openRef!!).items
            Log.i(TAG, "album tracks: ${tracks.size}")
            assertFalse("album has no tracks", tracks.isEmpty())
        }
        assertTrue("failed steps: $failures", failures.isEmpty())
    }

    private fun openAudio(videoId: String) {
        val audio = KeyTubeExtractor.resolveAudio(videoId)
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
    }

    /** Roda um passo e, se ele falhar, anota o erro com a causa inteira no log e segue. */
    private fun step(name: String, failures: MutableList<String>, block: () -> Unit) {
        try {
            block()
            Log.i(TAG, "$name: ok")
        } catch (error: Throwable) {
            if (KeyTubeException.reasonOf(error) == KeyTubeException.Reason.BOT_CHECK) {
                // Os servidores do GitHub costumam cair na verificação de robô do YouTube.
                // Isso é do lugar onde o teste roda, não do app: fica anotado e o resto segue.
                Log.w(TAG, "$name blocked: YouTube asked this IP to confirm it is not a bot")
                return
            }
            Log.e(TAG, "$name failed", error)
            var cause: Throwable? = error
            while (cause != null) {
                Log.e(TAG, "$name cause: ${cause.javaClass.name}: ${cause.message}")
                cause = cause.cause.takeIf { it !== cause }
            }
            failures += name
        }
    }

    private companion object {
        const val TAG = "KeyTubeOnline"
    }
}
