package io.github.edfe.keytune.ui

import android.os.Bundle

/**
 * O caminho das pastas de uma tela de lista, como o explorador da biblioteca: a pasta de
 * cada nível, da primeira até a aberta, e a linha de cada uma de onde se entrou na de
 * dentro, para o foco voltar a ela ao subir. A biblioteca, as rádios, os podcasts e o
 * KeyTube navegam assim, com a linha "Pasta acima" no topo ([ListScreen.upRow]), o caminho
 * no nome da lista ([path]), o som de pasta aberta ao entrar e o de volta ao subir.
 */
class FolderTrail<T : Any>(root: T) {
    private class Level<T>(val folder: T) {
        /** A linha desta pasta de onde se entrou na pasta de dentro. */
        var leftFrom: String? = null
    }

    private val levels = mutableListOf(Level(root))

    /** A pasta aberta. */
    val current: T get() = levels.last().folder

    /** A pasta de cima, ou null na primeira. */
    val parent: T? get() = levels.getOrNull(levels.size - 2)?.folder

    /** Se há uma pasta acima para onde voltar. */
    val canGoUp: Boolean get() = levels.size > 1

    /** As pastas do caminho, da primeira até a aberta. */
    val folders: List<T> get() = levels.map { it.folder }

    /**
     * A linha da pasta aberta de onde se entrou na pasta de dentro: depois de [goUp], é
     * nela que o foco volta. Null quando não se sabe (o foco vai para o topo).
     */
    val returnRowId: String? get() = levels.last().leftFrom

    /** Entra em [folder]; [fromRowId] é a linha da pasta aberta que a abriu. */
    fun enter(folder: T, fromRowId: String?) {
        levels.last().leftFrom = fromRowId
        levels += Level(folder)
    }

    /** Troca a pasta aberta por [folder] no mesmo nível (uma busca depois de outra). */
    fun replace(folder: T) {
        levels[levels.lastIndex] = Level(folder)
    }

    /** Sobe um nível; false quando já se está na primeira pasta. */
    fun goUp(): Boolean {
        if (!canGoUp) return false
        levels.removeAt(levels.lastIndex)
        return true
    }

    /** Volta ao começo, só com [root]. */
    fun reset(root: T) {
        levels.clear()
        levels += Level(root)
    }

    /** O caminho para o nome da lista, como "Início / Países / Rádios de Brasil". */
    fun path(name: (T) -> String): String = folders.map(name).filter { it.isNotEmpty() }.joinToString(" / ")
}

/**
 * A lista de baixo de uma lista aberta por cima dela como uma pasta (um álbum do KeyTube,
 * os episódios de um podcast): [name] vai na Pasta acima, e [path], o caminho até ela, no
 * nome da lista de cima.
 */
data class ParentList(val name: String, val path: String) {
    /** Guarda a lista de baixo em [args], os argumentos da tela de cima. */
    fun putInto(args: Bundle): Bundle = args.apply {
        putString(ARG_NAME, name)
        putString(ARG_PATH, path)
    }

    companion object {
        private const val ARG_NAME = "parent_list_name"
        private const val ARG_PATH = "parent_list_path"

        /** A lista de baixo guardada em [args], ou null numa tela que não foi aberta como pasta. */
        fun from(args: Bundle?): ParentList? {
            if (args == null) return null
            val name = args.getString(ARG_NAME) ?: return null
            return ParentList(name, args.getString(ARG_PATH).orEmpty().ifEmpty { name })
        }
    }
}
