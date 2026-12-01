package io.github.edfe.keytune.core

import java.io.ByteArrayOutputStream

/**
 * Como uma playlist do app vira um arquivo M3U8 numa pasta do aparelho, igual ao "Salvar
 * playlist" do Windows: os arquivos vão com o caminho relativo à pasta da playlist
 * ("../Rock/faixa.mp3"), com "/", e os links ficam como estão. Assim a playlist abre no
 * KeyTune do Windows (copiada com as músicas) e em outros players.
 *
 * Os arquivos da biblioteca são endereços `content://` do Android, que só valem neste
 * aparelho. O caminho sai do id do documento ("primary:Música/Rock/faixa.mp3"); quando a
 * pasta da playlist é de outro lugar, vai o caminho dentro da biblioteca ("Rock/faixa.mp3"),
 * que o KeyTune procura pelo fim do caminho ao abrir. Um arquivo cujo id não é um caminho
 * (da pasta Downloads, por exemplo) fica com o endereço, que só abre neste aparelho.
 */
object PlaylistExport {
    const val EXTENSION = "m3u8"
    private val FORBIDDEN = Regex("""[\\/:*?"<>|\u0000-\u001F]""")

    /** O id do documento de um endereço `content://.../document/<id>`, ou `null`. */
    fun documentIdOf(location: String): String? {
        if (!location.startsWith("content://")) return null
        val path = location.substringBefore('?').substringBefore('#')
        val marker = path.lastIndexOf("/document/")
        if (marker < 0) return null
        val encoded = path.substring(marker + "/document/".length).substringBefore('/')
        return percentDecode(encoded).takeIf { it.isNotEmpty() }
    }

    /** O volume e o caminho de um id como "primary:Música/Rock"; `null` se o id não é assim. */
    private fun split(documentId: String): Pair<String, List<String>>? {
        val colon = documentId.indexOf(':')
        if (colon <= 0) return null
        val volume = documentId.substring(0, colon)
        val path = documentId.substring(colon + 1).split('/').filter { it.isNotEmpty() }
        // Ids só de números ("msf:123", da pasta Downloads) não são caminhos.
        if (path.size == 1 && path[0].all { it.isDigit() }) return null
        return volume to path
    }

    /**
     * Como [location] vai escrito numa playlist salva na pasta [folderId] (o id do documento
     * da pasta, ou `null` se não se sabe). [libraryRootId] é o id da pasta da biblioteca.
     */
    fun relativeLocation(location: String, folderId: String?, libraryRootId: String?): String {
        val fileId = documentIdOf(location) ?: return location
        val file = split(fileId)
        if (file != null) {
            val folder = folderId?.let(::split)
            if (folder != null && folder.first == file.first) {
                return relativePath(folder.second, file.second)
            }
            val root = libraryRootId?.let(::split)
            if (root != null && root.first == file.first && file.second.take(root.second.size) == root.second) {
                return file.second.drop(root.second.size).joinToString("/")
            }
            file.second.lastOrNull()?.let { return it }
        }
        // Um id que não é caminho: fica o endereço, que ainda abre neste aparelho.
        return location
    }

    /** O caminho de [target] visto de dentro de [from], como o `relpath` do Python. */
    fun relativePath(from: List<String>, target: List<String>): String {
        var common = 0
        while (common < from.size && common < target.size - 1 && from[common] == target[common]) common++
        val up = List(from.size - common) { ".." }
        return (up + target.drop(common)).joinToString("/")
    }

    /** Um nome de arquivo que todo sistema aceita, com a extensão `.m3u8`. */
    fun fileName(playlistName: String): String {
        val clean = FORBIDDEN.replace(playlistName, " ").split(Regex("\\s+")).filter { it.isNotEmpty() }
            .joinToString(" ").trim('.', ' ').take(120)
        return "${clean.ifEmpty { "Playlist" }}.$EXTENSION"
    }

    /** Os nomes dos arquivos de várias playlists, sem repetir ("Rock.m3u8", "Rock (2).m3u8"). */
    fun uniqueFileNames(playlistNames: List<String>): List<String> {
        val used = mutableSetOf<String>()
        return playlistNames.map { name ->
            val base = fileName(name).removeSuffix(".$EXTENSION")
            var candidate = "$base.$EXTENSION"
            var number = 2
            while (!used.add(candidate.lowercase())) {
                candidate = "$base ($number).$EXTENSION"
                number++
            }
            candidate
        }
    }

    /** A playlist pronta para gravar, com os endereços trocados por caminhos. */
    fun document(name: String, entries: List<M3uEntry>, directives: List<String>, folderId: String?, libraryRootId: String?): String =
        M3u.write(
            M3uDocument(
                entries = entries.map { it.copy(location = relativeLocation(it.location, folderId, libraryRootId)) },
                keytuneDirectives = directives,
                name = name,
            ),
        )

    private fun percentDecode(text: String): String {
        if ('%' !in text) return text
        val bytes = ByteArrayOutputStream()
        var index = 0
        while (index < text.length) {
            val char = text[index]
            if (char == '%' && index + 2 < text.length) {
                val value = text.substring(index + 1, index + 3).toIntOrNull(16)
                if (value != null) {
                    bytes.write(value)
                    index += 3
                    continue
                }
            }
            bytes.write(char.toString().toByteArray(Charsets.UTF_8))
            index++
        }
        return bytes.toString(Charsets.UTF_8.name())
    }
}
