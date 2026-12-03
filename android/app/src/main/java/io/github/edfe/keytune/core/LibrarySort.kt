package io.github.edfe.keytune.core

/**
 * A classificação das pastas da biblioteca, como **Classificar por** e **Ordem** no
 * explorador do KeyTune para Windows (`folder_sort.py` e `sort_folder_entries`): as
 * pastas vêm antes dos arquivos, e cada grupo segue o critério escolhido, com o nome
 * desempatando. Os valores guardados são os mesmos do Windows. A data de criação do
 * Windows fica de fora: o Android não informa quando um arquivo da pasta foi criado.
 */
object LibrarySort {
    const val NAME = "name"
    const val MODIFIED = "modified"
    const val TYPE = "type"
    const val SIZE = "size"

    /** Na ordem dos menus do Windows. */
    val OPTIONS = listOf(NAME, MODIFIED, TYPE, SIZE)

    fun normalize(value: String?): String = value?.takeIf { it in OPTIONS } ?: NAME

    /** O que a classificação precisa saber de cada item. */
    data class Key(val isFolder: Boolean, val name: String, val modifiedMs: Long, val size: Long)

    fun <T> sorted(items: List<T>, sortBy: String, descending: Boolean, key: (T) -> Key): List<T> {
        val criterion = normalize(sortBy)
        val byCriterion = comparator(criterion)
        val ordered = if (descending) byCriterion.reversed() else byCriterion
        val keyed = items.map { it to key(it) }
        val folders = keyed.filter { it.second.isFolder }.sortedWith { a, b -> ordered.compare(a.second, b.second) }
        val files = keyed.filterNot { it.second.isFolder }.sortedWith { a, b -> ordered.compare(a.second, b.second) }
        return (folders + files).map { it.first }
    }

    private fun comparator(criterion: String): Comparator<Key> {
        val byName = Comparator<Key> { a, b -> NaturalOrder.compare(a.name, b.name) }
        val first: Comparator<Key>? = when (criterion) {
            MODIFIED -> compareBy<Key> { it.modifiedMs }
            TYPE -> compareBy<Key> { extension(it) }
            SIZE -> compareBy<Key> { if (it.isFolder) 0L else it.size }
            else -> null
        }
        return first?.then(byName) ?: byName
    }

    private fun extension(key: Key): String =
        if (key.isFolder) "" else key.name.substringAfterLast('.', "").lowercase()
}
