package io.github.edfe.keytune.playback

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.webkit.MimeTypeMap
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.core.Cue
import java.io.File
import java.io.IOException

/**
 * O arquivo que a pessoa escolhe para tocar no lugar de um som de aviso, como
 * `interface_sounds/custom.py` no Windows. O arquivo é copiado para a pasta do app: assim
 * ele continua valendo se o original for movido ou apagado. Um aviso é curto, então um
 * áudio com mais de [MAX_SECONDS] segundos é recusado.
 */
object CustomCueSounds {
    const val MAX_SECONDS = 5
    private const val MAX_BYTES = 5L * 1024 * 1024
    private val EXTENSIONS = setOf("wav", "mp3", "ogg", "oga", "opus", "flac", "m4a", "aac")

    /** Por que o arquivo não serve: [NOT_FOUND], [NOT_AUDIO] ou [TOO_LONG]. */
    class Problem(val reason: Int) : Exception()

    const val NOT_FOUND = 1
    const val NOT_AUDIO = 2
    const val TOO_LONG = 3

    private fun folder(context: Context) = File(context.filesDir, "interface_sounds")

    /**
     * Copia [source] como o som de [cue] e passa a usá-lo; o arquivo de antes é apagado.
     * Roda fora da thread principal. Lança [Problem] quando o arquivo não serve.
     */
    fun importFile(context: Context, cue: Cue, source: Uri) {
        val app = context.applicationContext as KeyTuneApp
        val resolver = app.contentResolver
        val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(resolver.getType(source))
            ?.lowercase()?.takeIf { it in EXTENSIONS } ?: "audio"
        val dir = folder(app).apply { mkdirs() }
        val target = File(dir, "${cue.key}-${System.currentTimeMillis()}.$extension")
        try {
            val input = resolver.openInputStream(source) ?: throw Problem(NOT_FOUND)
            input.use { stream ->
                target.outputStream().use { out ->
                    val buffer = ByteArray(BUFFER)
                    var total = 0L
                    while (true) {
                        val read = stream.read(buffer)
                        if (read < 0) break
                        total += read
                        if (total > MAX_BYTES) throw Problem(TOO_LONG)
                        out.write(buffer, 0, read)
                    }
                }
            }
            checkAudio(target)
        } catch (exc: Problem) {
            target.delete()
            throw exc
        } catch (exc: IOException) {
            target.delete()
            throw Problem(NOT_FOUND)
        } catch (exc: SecurityException) {
            target.delete()
            throw Problem(NOT_FOUND)
        }
        val old = app.settings.customSound(cue)
        app.settings.setCustomSound(cue, target.absolutePath)
        deleteOwn(app, old)
        Cues.invalidate()
    }

    /** Volta [cue] ao som original e apaga o arquivo escolhido. Diz se havia um. */
    fun reset(context: Context, cue: Cue): Boolean {
        val app = context.applicationContext as KeyTuneApp
        val old = app.settings.customSound(cue) ?: return false
        app.settings.setCustomSound(cue, null)
        deleteOwn(app, old)
        Cues.invalidate()
        return true
    }

    private fun checkAudio(file: File) {
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(file.absolutePath)
            if (retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) != "yes") throw Problem(NOT_AUDIO)
            val millis = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
                ?: throw Problem(NOT_AUDIO)
            if (millis > MAX_SECONDS * 1000L + DURATION_SLACK_MS) throw Problem(TOO_LONG)
        } catch (exc: Problem) {
            throw exc
        } catch (exc: RuntimeException) {
            throw Problem(NOT_AUDIO)
        } finally {
            try {
                retriever.release()
            } catch (_: Exception) {
            }
        }
    }

    /** Apaga só arquivos da pasta dos sons escolhidos, nunca outro caminho guardado. */
    private fun deleteOwn(context: Context, path: String?) {
        val file = path?.let(::File) ?: return
        if (file.parentFile?.canonicalPath == folder(context).canonicalPath) file.delete()
    }

    private const val BUFFER = 64 * 1024
    private const val DURATION_SLACK_MS = 250L
}
