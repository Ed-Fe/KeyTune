package io.github.edfe.keytune.data

import android.util.Log
import io.github.edfe.keytune.core.M3u
import io.github.edfe.keytune.core.M3uDocument
import io.github.edfe.keytune.core.M3uEntry
import io.github.edfe.keytune.core.NaturalOrder
import java.io.File
import java.io.IOException
import java.util.UUID

/** Uma playlist do app: o nome e as mídias (endereços `content://` da biblioteca ou links). */
data class Playlist(val id: String, val name: String, val entries: List<M3uEntry>, val directives: List<String> = emptyList())

/**
 * As playlists do app, uma por arquivo M3U8 na pasta de dados, no formato do KeyTune
 * do Windows. O nome vai na linha `#PLAYLIST:`; as linhas `#KEYTUNE-` (como as do
 * AutoDJ) de uma playlist importada ficam como estavam.
 */
class PlaylistStore(directory: File) {
    private val folder = File(directory, "playlists")

    fun all(): List<Playlist> =
        (folder.listFiles { file -> file.extension.equals("m3u8", ignoreCase = true) } ?: emptyArray())
            .mapNotNull { read(it) }
            .sortedWith { first, second -> NaturalOrder.compare(first.name, second.name) }

    fun get(id: String): Playlist? = read(fileFor(id))

    fun create(name: String, entries: List<M3uEntry> = emptyList(), directives: List<String> = emptyList()): Playlist? {
        val playlist = Playlist(UUID.randomUUID().toString(), name.trim(), entries, directives)
        return if (write(playlist)) playlist else null
    }

    fun save(playlist: Playlist): Boolean = write(playlist)

    fun delete(id: String): Boolean = fileFor(id).delete()

    private fun fileFor(id: String): File = File(folder, "${id.filter { it.isLetterOrDigit() || it == '-' }}.m3u8")

    private fun read(file: File): Playlist? {
        if (!file.isFile) return null
        return try {
            val document = M3u.parse(M3u.decode(file.readBytes()))
            Playlist(file.nameWithoutExtension, document.name ?: file.nameWithoutExtension, document.entries, document.keytuneDirectives)
        } catch (exc: IOException) {
            Log.e(TAG, "Could not read $file", exc)
            null
        }
    }

    private fun write(playlist: Playlist): Boolean {
        val file = fileFor(playlist.id)
        val temporary = File(folder, "${file.name}.tmp")
        return try {
            folder.mkdirs()
            temporary.writeText(M3u.write(M3uDocument(playlist.entries, playlist.directives, playlist.name)))
            if (!temporary.renameTo(file)) {
                file.delete()
                temporary.renameTo(file)
            } else {
                true
            }
        } catch (exc: IOException) {
            Log.e(TAG, "Could not write $file", exc)
            temporary.delete()
            false
        }
    }

    private companion object {
        const val TAG = "KeyTunePlaylists"
    }
}
