package io.github.edfe.keytune.download

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.provider.MediaStore
import java.io.IOException
import androidx.annotation.RequiresApi
import java.io.File
import java.io.FileOutputStream
import java.io.OutputStream

/** O arquivo de um download: onde ele fica, para falar no fim, e como gravar, concluir ou apagar. */
internal interface DownloadTarget {
    val where: String
    val documentUri: Uri? get() = null
    fun open(): OutputStream
    fun finish()
    fun discard()
}

/**
 * Onde os downloads são gravados: a pasta Music/KeyTune pelo MediaStore no Android 10 em
 * diante, ou a pasta do app no Android 8 e 9. Um "Baixar tudo" vai numa subpasta.
 */
internal class DownloadTargets(private val context: Context) {
    fun create(name: String, mime: String, subfolder: String?, options: DownloadOptions = DownloadOptions()): DownloadTarget =
        when {
            options.folderUri != null -> documentTarget(Uri.parse(options.folderUri), name, mime, subfolder)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> mediaStoreTarget(name, mime, subfolder)
            else -> fileTarget(name, subfolder)
        }

    fun folderText(subfolder: String?, options: DownloadOptions): String {
        val base = when {
            options.folderUri != null -> runCatching {
                DocumentsContract.getTreeDocumentId(Uri.parse(options.folderUri)).substringAfter(':').ifBlank { FOLDER }
            }.getOrDefault(FOLDER)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> {
                val root = if (options.kind == DownloadKind.VIDEO) Environment.DIRECTORY_DOWNLOADS else Environment.DIRECTORY_MUSIC
                "$root/$FOLDER"
            }
            else -> appFolder().absolutePath
        }
        return if (subfolder == null) base else "$base/$subfolder"
    }

    private fun documentTarget(tree: Uri, name: String, mime: String, subfolder: String?): DownloadTarget {
        if (!DocumentsContract.isTreeUri(tree)) throw IOException("Missing document tree")
        val resolver = context.contentResolver
        val root = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        val folder = if (subfolder == null) root else {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, DocumentsContract.getDocumentId(root))
            val columns = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE)
            val existing = resolver.query(children, columns, null, null, null)?.use { cursor ->
                var id: String? = null
                while (cursor.moveToNext()) {
                    if (cursor.getString(1) == subfolder && cursor.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
                        id = cursor.getString(0)
                        break
                    }
                }
                id
            }
            if (existing != null) DocumentsContract.buildDocumentUriUsingTree(tree, existing)
            else DocumentsContract.createDocument(resolver, root, DocumentsContract.Document.MIME_TYPE_DIR, subfolder)
                ?: throw IOException("Could not create playlist download folder")
        }
        val uri = DocumentsContract.createDocument(resolver, folder, mime, name)
            ?: throw IOException("Could not create download")
        // ACTION_CREATE_DOCUMENT and createDocument allocate a new document instead of replacing an existing file.
        return object : DownloadTarget {
            override val documentUri = uri
            override val where = folderText(subfolder, DownloadOptions(folderUri = tree.toString()))
            override fun open() = resolver.openOutputStream(uri, "w") ?: throw IOException("Could not write download")
            override fun finish() = Unit
            override fun discard() {
                runCatching { DocumentsContract.deleteDocument(resolver, uri) }
            }
        }
    }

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
                val updated = resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
                if (updated != 1) throw IOException("MediaStore did not publish download")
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
