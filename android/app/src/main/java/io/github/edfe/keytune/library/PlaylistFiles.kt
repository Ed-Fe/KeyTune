package io.github.edfe.keytune.library

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.util.Log
import io.github.edfe.keytune.core.PlaylistExport
import io.github.edfe.keytune.data.Playlist
import java.io.FileNotFoundException
import java.io.IOException

/**
 * Grava playlists do app como arquivos M3U8 numa pasta do aparelho escolhida pelo seletor
 * do sistema, com os caminhos relativos que o [PlaylistExport] monta.
 */
class PlaylistFiles(private val context: Context, private val library: LibraryRepository) {
    /** Grava [playlist] no arquivo [document] que o seletor "Salvar como" criou. */
    @Throws(IOException::class)
    fun exportTo(playlist: Playlist, document: Uri) {
        val folderId = parentId(documentId(document))
        write(document, PlaylistExport.document(playlist.name, playlist.entries, playlist.directives, folderId, libraryRootId()))
    }

    /**
     * Grava todas as [playlists] na pasta [tree], um arquivo cada. Um nome que já existe na
     * pasta ganha um número do próprio sistema, em vez de apagar o arquivo antigo.
     * Devolve quantas foram gravadas.
     */
    @Throws(IOException::class)
    fun exportAll(playlists: List<Playlist>, tree: Uri): Int {
        val resolver = context.contentResolver
        val folderId = try {
            DocumentsContract.getTreeDocumentId(tree)
        } catch (exc: IllegalArgumentException) {
            throw IOException(exc)
        }
        val folder = DocumentsContract.buildDocumentUriUsingTree(tree, folderId)
        val rootId = libraryRootId()
        val names = PlaylistExport.uniqueFileNames(playlists.map { it.name })
        var written = 0
        playlists.forEachIndexed { index, playlist ->
            try {
                // "application/octet-stream" para o sistema não pôr outra extensão no nome.
                val document = DocumentsContract.createDocument(resolver, folder, OCTET_STREAM, names[index])
                    ?: throw IOException("could not create ${names[index]}")
                write(document, PlaylistExport.document(playlist.name, playlist.entries, playlist.directives, folderId, rootId))
                written++
            } catch (exc: SecurityException) {
                throw IOException(exc)
            } catch (exc: IllegalArgumentException) {
                Log.w(TAG, "Could not export ${playlist.name}", exc)
            }
        }
        return written
    }

    private fun write(document: Uri, text: String) {
        try {
            val output = context.contentResolver.openOutputStream(document, "wt") ?: throw FileNotFoundException(document.toString())
            output.use { it.write(text.toByteArray(Charsets.UTF_8)) }
        } catch (exc: SecurityException) {
            throw IOException(exc)
        }
    }

    private fun libraryRootId(): String? = library.rootUri?.let {
        try {
            DocumentsContract.getTreeDocumentId(it)
        } catch (exc: IllegalArgumentException) {
            null
        }
    }

    private fun documentId(document: Uri): String? =
        try {
            DocumentsContract.getDocumentId(document)
        } catch (exc: IllegalArgumentException) {
            null
        }

    /** A pasta de um id como "primary:Música/Rock.m3u8" ("primary:Música"). */
    private fun parentId(documentId: String?): String? {
        val id = documentId ?: return null
        val colon = id.indexOf(':')
        if (colon <= 0) return null
        val path = id.substring(colon + 1)
        return id.substring(0, colon + 1) + path.substringBeforeLast('/', "")
    }

    companion object {
        private const val TAG = "KeyTunePlaylists"
        const val OCTET_STREAM = "application/octet-stream"
    }
}
