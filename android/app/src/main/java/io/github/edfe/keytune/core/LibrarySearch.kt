package io.github.edfe.keytune.core

/** Consulta local: todos os termos devem aparecer, sem depender de acentos ou da ordem. */
object LibrarySearch {
    private val SEPARATOR = Regex("\\s+")

    enum class Scope { ALL, FAVORITES, RATED, HISTORY }

    fun terms(query: String): List<String> = ListFind.fold(query).split(SEPARATOR)
        .filter { it.isNotEmpty() }
        .distinct()

    /** Cada termo é texto literal, inclusive "%" e "_". */
    fun matches(relativePath: String, terms: List<String>): Boolean {
        if (terms.isEmpty()) return true
        val text = ListFind.fold(relativePath)
        return terms.all { it in text }
    }

    /**
     * Usa as mesmas chaves (URI exata) da reprodução e dos marcadores. Os resultados ainda
     * precisam estar na pasta escolhida; o conjunto por si só nunca promove uma URL à biblioteca.
     */
    fun markedLocations(scope: Scope, marks: LibraryMarks): Set<String> = when (scope) {
        Scope.ALL -> emptySet()
        Scope.FAVORITES -> marks.allRecords.asSequence().filter { it.favorite }.map { it.location }.toSet()
        Scope.RATED -> marks.allRecords.asSequence().filter { it.rating > 0 }.map { it.location }.toSet()
        Scope.HISTORY -> marks.allHistory.asSequence().map { it.location }.toSet()
    }
}
