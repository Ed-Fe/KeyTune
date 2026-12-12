package io.github.edfe.keytune.data

import io.github.edfe.keytune.core.LibraryMarks
import java.io.File

/**
 * Onde moram os favoritos, as avaliações e o histórico local de reprodução. O player e as
 * telas usam o mesmo objeto, sempre na linha principal; cada mudança grava o arquivo e
 * avisa quem está olhando (a lista das favoritas, o histórico).
 */
class LibraryMarksStore(directory: File) {
    private val file = JsonFile(directory, "library_marks.json")
    private var loaded: LibraryMarks? = null
    private val listeners = mutableListOf<() -> Unit>()

    val marks: LibraryMarks get() = loaded ?: load().also { loaded = it }

    fun addListener(listener: () -> Unit) {
        listeners += listener
    }

    fun removeListener(listener: () -> Unit) {
        listeners -= listener
    }

    /** Faz a mudança, grava e avisa. Devolve o que a mudança devolveu. */
    fun <T> change(block: (LibraryMarks) -> T): T {
        val result = block(marks)
        save()
        listeners.toList().forEach { it() }
        return result
    }

    private fun load(): LibraryMarks = LibraryMarksJson.decode(file.read())

    private fun save(): Boolean {
        val current = loaded ?: return false
        return file.write(LibraryMarksJson.encode(current))
    }
}
