package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes

/**
 * A legenda num arquivo ao lado do vídeo, com o mesmo nome (filme.mkv e filme.srt), como o
 * MPV acha no Windows. Só vale para vídeos de uma pasta da biblioteca, onde o KeyTune pode
 * olhar os vizinhos do arquivo.
 */
internal object SidecarSubtitles {
    private val TYPES = linkedMapOf(
        "srt" to MimeTypes.APPLICATION_SUBRIP,
        "vtt" to MimeTypes.TEXT_VTT,
        "ass" to MimeTypes.TEXT_SSA,
        "ssa" to MimeTypes.TEXT_SSA,
    )
    private val VIDEO = setOf("mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "ts", "mpg", "mpeg", "3gp")

    /** Quantos itens de uma vez são olhados, para tocar uma pasta grande não demorar. */
    const val MAX_ITEMS = 100

    /** O [item] com as legendas achadas ao lado; o mesmo item quando não há nenhuma. */
    fun attach(context: Context, item: MediaItem): MediaItem {
        val local = item.localConfiguration ?: return item
        if (local.subtitleConfigurations.isNotEmpty()) return item
        val uri = local.uri
        if (uri.scheme != "content") return item
        val documentId = runCatching { DocumentsContract.getDocumentId(uri) }.getOrNull() ?: return item
        val treeId = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull() ?: return item
        val slash = documentId.lastIndexOf('/')
        val dot = documentId.lastIndexOf('.')
        if (dot <= slash) return item
        if (documentId.substring(dot + 1).lowercase() !in VIDEO) return item
        val base = documentId.substring(0, dot)
        val tree = DocumentsContract.buildTreeDocumentUri(uri.authority, treeId)
        val found = TYPES.mapNotNull { (extension, mime) ->
            val candidate = DocumentsContract.buildDocumentUriUsingTree(tree, "$base.$extension")
            if (!exists(context, candidate)) return@mapNotNull null
            MediaItem.SubtitleConfiguration.Builder(candidate)
                .setMimeType(mime)
                .setSelectionFlags(C.SELECTION_FLAG_DEFAULT)
                .build()
        }
        if (found.isEmpty()) return item
        return item.buildUpon().setSubtitleConfigurations(found).build()
    }

    private fun exists(context: Context, uri: Uri): Boolean = try {
        context.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)
            ?.use { it.moveToFirst() } ?: false
    } catch (_: Exception) {
        false
    }
}
