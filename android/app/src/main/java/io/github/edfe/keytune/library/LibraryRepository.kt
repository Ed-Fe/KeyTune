package io.github.edfe.keytune.library

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.util.Log
import io.github.edfe.keytune.core.LibraryPathIndex
import io.github.edfe.keytune.core.LibrarySort
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.NaturalOrder
import io.github.edfe.keytune.data.Settings
import java.io.IOException
import java.util.concurrent.atomic.AtomicInteger

/** Um item de uma pasta da biblioteca: subpasta, mídia ou playlist. */
data class LibraryEntry(
    val uri: Uri,
    val documentId: String,
    val name: String,
    val mimeType: String,
    val isFolder: Boolean,
    /** Caminho relativo à pasta da biblioteca, com "/" ("Rock/Album/01.mp3"). */
    val relativePath: String,
    /** Quando mudou, em milissegundos (0 se o provedor não informa), e o tamanho em bytes. */
    val lastModified: Long = 0L,
    val size: Long = 0L,
) {
    /** O que a classificação da biblioteca (LibrarySort) usa deste item. */
    val sortKey: LibrarySort.Key get() = LibrarySort.Key(isFolder, name, lastModified, size)

    val isPlaylist: Boolean get() = !isFolder && MediaTypes.isPlaylistName(name, mimeType)
    val isPlayable: Boolean get() = !isFolder && !isPlaylist && MediaTypes.isPlayableName(name, mimeType)
}

/** Tudo o que há dentro da biblioteca, por caminho relativo; montado ao buscar ou abrir playlists. */
class LibraryIndex(val files: List<LibraryEntry>) {
    val paths: LibraryPathIndex<LibraryEntry> = LibraryPathIndex(files.associateBy { it.relativePath })
}

/**
 * A biblioteca local: uma pasta escolhida pelo usuário pelo seletor do sistema
 * (armazenamento com escopo). O app guarda a permissão de leitura dessa pasta e
 * lê só o que está dentro dela; não pede acesso a todos os arquivos do aparelho.
 */
class LibraryRepository(private val context: Context, private val settings: Settings) {
    private val resolver: ContentResolver get() = context.contentResolver
    private data class CachedIndex(val tree: Uri, val generation: Int, val index: LibraryIndex)
    private val indexGeneration = AtomicInteger()
    @Volatile private var cachedIndex: CachedIndex? = null

    val rootUri: Uri? get() = settings.libraryRoot?.let(Uri::parse)

    fun hasAccess(): Boolean {
        val root = rootUri ?: return false
        return resolver.persistedUriPermissions.any { it.uri == root && it.isReadPermission }
    }

    /** Se o app pode gravar na pasta da biblioteca (para editar as tags dos arquivos). */
    fun hasWriteAccess(): Boolean {
        val root = rootUri ?: return false
        return resolver.persistedUriPermissions.any { it.uri == root && it.isWritePermission }
    }

    /**
     * Guarda a pasta escolhida e solta a anterior. O seletor do sistema libera ler e gravar;
     * o app guarda as duas, e só a leitura se o sistema não deixar gravar.
     */
    fun setRoot(tree: Uri) {
        val readWrite = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        try {
            resolver.takePersistableUriPermission(tree, readWrite)
        } catch (exc: SecurityException) {
            Log.d(TAG, "Folder is read only", exc)
            resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        val previous = rootUri
        if (previous != null && previous != tree) {
            for (flags in listOf(readWrite, Intent.FLAG_GRANT_READ_URI_PERMISSION)) {
                try {
                    resolver.releasePersistableUriPermission(previous, flags)
                    break
                } catch (exc: SecurityException) {
                    Log.d(TAG, "Previous folder had no such permission", exc)
                }
            }
        }
        settings.libraryRoot = tree.toString()
        invalidate()
    }

    /** Se [uri] é um arquivo de dentro da pasta da biblioteca, pela mesma permissão dela. */
    fun contains(uri: Uri): Boolean {
        val root = rootUri ?: return false
        if (uri.authority != root.authority) return false
        return try {
            DocumentsContract.getTreeDocumentId(uri) == DocumentsContract.getTreeDocumentId(root)
        } catch (exc: IllegalArgumentException) {
            false
        }
    }

    fun rootEntry(): LibraryEntry? = rootUri?.let(::rootEntry)

    private fun rootEntry(tree: Uri): LibraryEntry {
        val documentId = DocumentsContract.getTreeDocumentId(tree)
        val uri = DocumentsContract.buildDocumentUriUsingTree(tree, documentId)
        val name = queryName(uri) ?: documentId.substringAfterLast(':').substringAfterLast('/').ifEmpty { documentId }
        return LibraryEntry(uri, documentId, name, DocumentsContract.Document.MIME_TYPE_DIR, true, "")
    }

    /** O que há dentro de [folder]: pastas primeiro, depois mídias e playlists, em ordem natural. */
    @Throws(IOException::class)
    fun children(folder: LibraryEntry): List<LibraryEntry> {
        // Cada pasta carrega sua própria árvore. Uma troca de raiz no meio de uma leitura
        // não pode combinar a árvore nova com IDs de documentos da anterior.
        val tree = folder.uri
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder.documentId)
        val result = mutableListOf<LibraryEntry>()
        try {
            resolver.query(childrenUri, PROJECTION, null, null, null)?.use { cursor ->
                while (cursor.moveToNext()) {
                    val documentId = cursor.getString(0) ?: continue
                    val name = cursor.getString(1) ?: continue
                    if (name.startsWith(".")) continue
                    val mime = cursor.getString(2).orEmpty()
                    val isFolder = mime == DocumentsContract.Document.MIME_TYPE_DIR
                    val modified = if (cursor.isNull(3)) 0L else cursor.getLong(3)
                    val size = if (cursor.isNull(4)) 0L else cursor.getLong(4)
                    val entry = LibraryEntry(
                        uri = DocumentsContract.buildDocumentUriUsingTree(tree, documentId),
                        documentId = documentId,
                        name = name,
                        mimeType = mime,
                        isFolder = isFolder,
                        relativePath = if (folder.relativePath.isEmpty()) name else "${folder.relativePath}/$name",
                        lastModified = modified,
                        size = size,
                    )
                    if (entry.isFolder || entry.isPlayable || entry.isPlaylist) result += entry
                }
            } ?: throw IOException("folder unavailable")
        } catch (exc: SecurityException) {
            throw IOException(exc)
        } catch (exc: IllegalArgumentException) {
            throw IOException(exc)
        }
        return result.sortedWith(compareBy<LibraryEntry> { !it.isFolder }.thenComparator { a, b -> NaturalOrder.compare(a.name, b.name) })
    }

    /** As mídias de [folder] e de todas as subpastas, na ordem em que aparecem nas pastas. */
    @Throws(IOException::class)
    fun mediaRecursively(folder: LibraryEntry, limit: Int = MAX_FILES): List<LibraryEntry> {
        val result = mutableListOf<LibraryEntry>()
        walk(folder, 0, limit) { if (it.isPlayable) result += it }
        return result
    }

    /** Todos os arquivos da biblioteca; guardado até a pasta mudar ou [invalidate] ser chamado. */
    @Throws(IOException::class)
    fun index(): LibraryIndex {
        val tree = rootUri ?: return LibraryIndex(emptyList())
        val generation = indexGeneration.get()
        cachedIndex?.takeIf { it.tree == tree && it.generation == generation }?.let { return it.index }
        val root = rootEntry(tree)
        val files = mutableListOf<LibraryEntry>()
        walk(root, 0, MAX_FILES) { files += it }
        val index = LibraryIndex(files)
        if (rootUri == tree && indexGeneration.get() == generation) {
            cachedIndex = CachedIndex(tree, generation, index)
        }
        return index
    }

    fun invalidate() {
        indexGeneration.incrementAndGet()
        cachedIndex = null
    }

    private fun walk(folder: LibraryEntry, depth: Int, limit: Int, visit: (LibraryEntry) -> Unit): Int {
        var count = 0
        for (entry in children(folder)) {
            if (count >= limit) break
            if (entry.isFolder) {
                if (depth < MAX_DEPTH) count += walk(entry, depth + 1, limit - count, visit)
            } else {
                visit(entry)
                count++
            }
        }
        return count
    }

    /** Lê uma playlist da biblioteca como texto. */
    @Throws(IOException::class)
    fun readBytes(uri: Uri, maxBytes: Int = 8 * 1024 * 1024): ByteArray {
        try {
            val stream = resolver.openInputStream(uri) ?: throw IOException("unavailable")
            return stream.use { input ->
                // Lê aos pedaços e para no limite, para um arquivo enorme não ir todo para a memória.
                val output = java.io.ByteArrayOutputStream()
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    if (output.size() + read > maxBytes) throw IOException("file too large")
                    output.write(buffer, 0, read)
                }
                output.toByteArray()
            }
        } catch (exc: SecurityException) {
            throw IOException(exc)
        }
    }

    private fun queryName(uri: Uri): String? =
        try {
            resolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
        } catch (exc: Exception) {
            Log.d(TAG, "Could not read the folder name", exc)
            null
        }

    private companion object {
        const val TAG = "KeyTuneLibrary"
        const val MAX_DEPTH = 24
        const val MAX_FILES = 50_000
        val PROJECTION = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED,
            DocumentsContract.Document.COLUMN_SIZE,
        )
    }
}
