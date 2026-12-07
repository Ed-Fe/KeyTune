package io.github.edfe.keytune.ui

import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.core.ConversionPlan
import io.github.edfe.keytune.core.MediaTypes
import java.io.File

/** Uma mídia do aparelho: nunca uma rádio, URL de rede, ou playlist. */
internal data class ConversionInput(val uri: Uri, val name: String, val kind: ConversionPlan.Kind, val parentId: String?) {
    companion object {
        const val EXTERNAL = "com.android.externalstorage.documents"

        fun addressOf(item: MediaItem): Uri? =
            (item.requestMetadata.mediaUri ?: item.localConfiguration?.uri ?: Uri.parse(item.mediaId))
                .takeIf { it.scheme == "file" || it.scheme == "content" }

        fun resolve(context: Context, uri: Uri, hintedName: String?, hintedMime: String?): ConversionInput? {
            val resolver = context.contentResolver
            val content = uri.scheme == "content"
            val name = hintedName?.takeIf { it.isNotBlank() } ?: if (content) {
                runCatching {
                    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                        ?.use { if (it.moveToFirst()) it.getString(0) else null }
                }.getOrNull()
            } else {
                uri.path?.let { File(it).name }
            }
            val displayName = name ?: uri.lastPathSegment?.substringAfterLast('/') ?: return null
            val mime = hintedMime ?: if (content) runCatching { resolver.getType(uri) }.getOrNull() else null
            if (MediaTypes.isPlaylistName(displayName, mime)) return null
            val kind = ConversionPlan.kind(displayName, mime) ?: return null
            return ConversionInput(uri, displayName, kind, externalParent(context, uri))
        }

        private fun externalParent(context: Context, uri: Uri): String? {
            if (uri.authority == EXTERNAL) {
                val id = runCatching { DocumentsContract.getDocumentId(uri) }.getOrNull() ?: return null
                if (':' !in id) return null
                val volume = id.substringBefore(':')
                val parent = id.substringAfter(':').substringBeforeLast('/', "")
                return "$volume:$parent"
            }
            if (uri.authority != MediaStore.AUTHORITY || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
            return runCatching {
                val volume = MediaStore.getVolumeName(uri)
                val root = when (volume) {
                    MediaStore.VOLUME_EXTERNAL_PRIMARY -> "primary"
                    MediaStore.VOLUME_EXTERNAL, MediaStore.VOLUME_INTERNAL -> return null
                    else -> volume
                }
                context.contentResolver.query(
                    uri, arrayOf(MediaStore.MediaColumns.RELATIVE_PATH), null, null, null,
                )?.use {
                    if (it.moveToFirst()) it.getString(0)?.trimEnd('/')?.let { path -> "$root:$path" } else null
                }
            }.getOrNull()
        }

        /** Só confia em um grant de gravação do seletor do Android que inclua essa pasta. */
        fun writableFolder(context: Context, id: String, grants: List<Uri>): Uri? {
            val tree = grants.firstOrNull { grant ->
                grant.authority == EXTERNAL && runCatching {
                    val root = DocumentsContract.getTreeDocumentId(grant)
                    id == root ||
                        id.startsWith(if (root.endsWith(':')) root else "$root/", ignoreCase = false)
                }.getOrDefault(false)
            } ?: return null
            val folder = DocumentsContract.buildDocumentUriUsingTree(tree, id)
            val canCreate = runCatching {
                context.contentResolver.query(
                    folder, arrayOf(DocumentsContract.Document.COLUMN_FLAGS), null, null, null,
                )?.use { it.moveToFirst() && it.getInt(0) and DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE != 0 }
            }.getOrNull() == true
            return folder.takeIf { canCreate }
        }
    }
}
