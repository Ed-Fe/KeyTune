package io.github.edfe.keytune.download

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import java.io.File
import java.io.FileOutputStream
import java.io.OutputStream

/** O arquivo de um download: onde ele fica, para falar no fim, e como gravar, concluir ou apagar. */
internal interface DownloadTarget {
    val where: String
    fun open(): OutputStream
    fun finish()
    fun discard()
}

/**
 * Onde os downloads são gravados: a pasta Music/KeyTune pelo MediaStore no Android 10 em
 * diante, ou a pasta do app no Android 8 e 9. Um "Baixar tudo" vai numa subpasta.
 */
internal class DownloadTargets(private val context: Context) {
    fun create(name: String, mime: String, subfolder: String?): DownloadTarget =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) mediaStoreTarget(name, mime, subfolder) else fileTarget(name, subfolder)

    /** A pasta do app (Android 8 e 9), que não pede a permissão de gravar em todo o aparelho. */
    fun appFolder(): File =
        File(context.getExternalFilesDir(Environment.DIRECTORY_MUSIC) ?: context.filesDir, FOLDER)

    /**
     * Android 10 em diante: a pasta Music/KeyTune, pelo MediaStore, sem pedir permissão; um
     * "Baixar tudo" vai numa subpasta dela com o nome da lista.
     */
    @RequiresApi(Build.VERSION_CODES.Q)
    private fun mediaStoreTarget(name: String, mime: String, subfolder: String?): DownloadTarget {
        val resolver = context.contentResolver
        val audio = mime.startsWith("audio/")
        val folder = "${if (audio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_DOWNLOADS}/$FOLDER" +
            (subfolder?.let { "/$it" } ?: "")
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, folder)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val collection = if (audio) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        }
        val uri: Uri = resolver.insert(collection, values) ?: throw IllegalStateException("MediaStore refused $name")
        return object : DownloadTarget {
            override val where = folder
            override fun open(): OutputStream = resolver.openOutputStream(uri) ?: throw IllegalStateException("no stream for $uri")
            override fun finish() {
                resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            }
            override fun discard() {
                runCatching { resolver.delete(uri, null, null) }
            }
        }
    }

    /** Android 8 e 9: a pasta do app, que não pede a permissão de gravar em todo o aparelho. */
    private fun fileTarget(name: String, subfolder: String?): DownloadTarget {
        val folder = (if (subfolder == null) appFolder() else File(appFolder(), subfolder)).apply { mkdirs() }
        var file = File(folder, name)
        var copy = 2
        while (file.exists()) {
            file = File(folder, "${name.substringBeforeLast('.')} ($copy).${name.substringAfterLast('.')}")
            copy++
        }
        val chosen = file
        return object : DownloadTarget {
            override val where = folder.absolutePath
            override fun open(): OutputStream = FileOutputStream(chosen)
            override fun finish() {}
            override fun discard() {
                chosen.delete()
            }
        }
    }

    companion object {
        /** A pasta do KeyTune dentro de Music (ou Download, para o que não é áudio). */
        const val FOLDER = "KeyTune"
    }
}
