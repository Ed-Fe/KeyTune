package io.github.edfe.keytune.core

import java.net.URLDecoder

/**
 * Acha, entre os arquivos da biblioteca, o que cada linha de uma playlist aponta.
 *
 * No celular a biblioteca é uma pasta escolhida pelo usuário, e cada arquivo é
 * conhecido pelo caminho relativo a ela ("Rock/Album/01.mp3"). Uma playlist pode
 * trazer caminhos relativos à própria pasta (o que o KeyTune do Windows grava) ou
 * caminhos absolutos de outro computador ("C:\Users\Eu\Músicas\Rock\Album\01.mp3").
 * Os relativos são resolvidos a partir da pasta da playlist; os absolutos, pelo
 * maior final de caminho que bate com um arquivo só da biblioteca.
 */
class LibraryPathIndex<T>(files: Map<String, T>) {
    private val byPath = HashMap<String, T>()
    private val byName = HashMap<String, MutableList<Pair<List<String>, T>>>()

    init {
        for ((path, value) in files) {
            val segments = splitSegments(path)
            if (segments.isEmpty()) continue
            byPath[key(segments)] = value
            byName.getOrPut(segments.last().lowercase()) { mutableListOf() } += segments to value
        }
    }

    /**
     * O arquivo de [location], numa playlist que está em [playlistDirectory] (caminho
     * relativo à biblioteca, "" para a raiz). `null` quando não há um arquivo certo.
     */
    fun resolve(playlistDirectory: String, location: String): T? {
        var entry = location.trim()
        if (entry.isEmpty() || MediaTypes.isRemote(entry)) return null
        if (entry.startsWith("file:", ignoreCase = true)) {
            entry = decodeFileUrl(entry) ?: return null
        }
        if (!isAbsolute(entry)) {
            val joined = normalize(splitSegments(playlistDirectory) + splitSegments(entry))
            if (joined != null) byPath[key(joined)]?.let { return it }
        }
        return bySuffix(normalize(splitSegments(stripRoot(entry))) ?: splitSegments(entry))
    }

    private fun bySuffix(segments: List<String>): T? {
        if (segments.isEmpty()) return null
        val candidates = byName[segments.last().lowercase()] ?: return null
        var best: T? = null
        var bestScore = 0
        var tie = false
        for ((candidateSegments, value) in candidates) {
            val score = commonSuffix(candidateSegments, segments)
            when {
                score > bestScore -> {
                    best = value
                    bestScore = score
                    tie = false
                }
                score == bestScore -> tie = true
            }
        }
        return if (tie || bestScore == 0) null else best
    }

    companion object {
        private val DRIVE = Regex("^[A-Za-z]:[\\\\/]")

        fun isAbsolute(entry: String): Boolean =
            DRIVE.containsMatchIn(entry) || entry.startsWith("/") || entry.startsWith("\\")

        fun splitSegments(path: String): List<String> =
            path.replace('\\', '/').split('/').filter { it.isNotEmpty() && it != "." }

        /** Aplica os "..". `null` quando o caminho sobe acima da raiz. */
        fun normalize(segments: List<String>): List<String>? {
            val result = ArrayList<String>(segments.size)
            for (segment in segments) {
                if (segment == "..") {
                    if (result.isEmpty()) return null
                    result.removeAt(result.size - 1)
                } else {
                    result += segment
                }
            }
            return result
        }

        private fun stripRoot(entry: String): String = DRIVE.find(entry)?.let { entry.substring(it.range.last + 1) } ?: entry

        private fun key(segments: List<String>): String = segments.joinToString("/") { it.lowercase() }

        private fun commonSuffix(first: List<String>, second: List<String>): Int {
            var count = 0
            while (count < first.size && count < second.size &&
                first[first.size - 1 - count].equals(second[second.size - 1 - count], ignoreCase = true)
            ) {
                count++
            }
            return count
        }

        private fun decodeFileUrl(url: String): String? =
            try {
                var path = url.substring("file:".length)
                while (path.startsWith("//")) path = path.substring(1)
                // file:///C:/... vira /C:/...; tira a barra antes da letra da unidade.
                if (Regex("^/[A-Za-z]:/").containsMatchIn(path)) path = path.substring(1)
                URLDecoder.decode(path.replace("+", "%2B"), "UTF-8")
            } catch (_: IllegalArgumentException) {
                null
            }
    }
}
