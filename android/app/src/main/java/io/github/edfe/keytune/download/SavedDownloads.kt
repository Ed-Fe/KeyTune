package io.github.edfe.keytune.download

import android.content.ContentUris
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.annotation.RequiresApi
import io.github.edfe.keytune.core.MediaTypes
import java.io.IOException

/** Os arquivos concluídos do KeyTune, sem usar a pasta escolhida na Biblioteca. */
internal class SavedDownloads(private val context: Context) {
    data class Entry(val uri: Uri, val name: String, val folder: String, val modified: Long)

    fun entries(): List<Entry> = (
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) mediaStoreEntries() else privateEntries()
    ).plus(CustomDownloadHistory(context).entries()).distinctBy { it.uri }.sortedWith(compareByDescending<Entry> { it.modified }.thenBy(String.CASE_INSENSITIVE_ORDER) { it.name })

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun mediaStoreEntries(): List<Entry> {
        val volume = MediaStore.VOLUME_EXTERNAL_PRIMARY
        val roots = listOf(
            MediaStore.Audio.Media.getContentUri(volume) to Environment.DIRECTORY_MUSIC,
            MediaStore.Downloads.getContentUri(volume) to Environment.DIRECTORY_DOWNLOADS,
        )
        return roots.flatMap { (collection, base) ->
            val root = "$base/${DownloadTargets.FOLDER}"
            val columns = arrayOf(
                MediaStore.MediaColumns._ID,
                MediaStore.MediaColumns.DISPLAY_NAME,
                MediaStore.MediaColumns.RELATIVE_PATH,
                MediaStore.MediaColumns.MIME_TYPE,
                MediaStore.MediaColumns.DATE_MODIFIED,
            )
            val path = MediaStore.MediaColumns.RELATIVE_PATH
            val owner = MediaStore.MediaColumns.OWNER_PACKAGE_NAME
            val pending = MediaStore.MediaColumns.IS_PENDING
            context.contentResolver.query(
                collection,
                columns,
                "$owner = ? AND $pending = 0 AND ($path = ? OR $path LIKE ?)",
                arrayOf(context.packageName, root, "$root/%"),
                null,
            )?.use { cursor ->
                buildList {
                    while (cursor.moveToNext()) {
                        val name = cursor.getString(1) ?: continue
                        val folder = cursor.getString(2)?.trimEnd('/') ?: continue
                        if (folder != root && !folder.startsWith("$root/")) continue
                        if (!MediaTypes.isPlayableName(name, cursor.getString(3))) continue
                        add(Entry(ContentUris.withAppendedId(collection, cursor.getLong(0)), name, folder, cursor.getLong(4)))
                    }
                }
            } ?: throw IOException("Could not list downloads from $collection")
        }
    }

    /** Android 8 e 9: usa só a árvore privada que recebe os downloads do app. */
    private fun privateEntries(): List<Entry> {
        val root = DownloadTargets(context).appFolder().canonicalFile
        if (!root.exists()) return emptyList()
        return root.walkTopDown()
            // Não segue links, inclusive os que apontem de volta a uma pasta antecessora.
            .onEnter { it.canonicalFile == it }
            .onFail { _, error -> throw error }
            .filter { it.isFile && it.canonicalFile == it && MediaTypes.isPlayableName(it.name) }
            .map {
                val folder = it.parentFile?.relativeTo(root)?.invariantSeparatorsPath.orEmpty()
                val label = if (folder.isEmpty()) DownloadTargets.FOLDER else "${DownloadTargets.FOLDER}/$folder"
                Entry(Uri.fromFile(it), it.name, label, it.lastModified() / 1000)
            }.toList()
    }
}
