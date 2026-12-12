package io.github.edfe.keytune.core

/**
 * O que abre quando o app começa, como "Abrir o KeyTube ao iniciar" no Windows, com as abas
 * do Android: uma das abas de baixo, o KeyTube (por cima da Biblioteca) ou a última
 * aba usada.
 */
object StartScreens {
    const val LIBRARY = "library"
    const val PLAYLISTS = "playlists"
    const val RADIOS = "radios"
    const val PODCASTS = "podcasts"
    const val PLUGINS = "plugins"
    const val KEYTUBE = "keytube"
    const val LAST = "last"

    /** Na ordem da escolha nas Preferências. */
    val CHOICES = listOf(LIBRARY, PLAYLISTS, RADIOS, PODCASTS, PLUGINS, KEYTUBE, LAST)

    /** As abas de baixo, as únicas que a "Última aba usada" guarda. */
    val TABS = listOf(LIBRARY, PLAYLISTS, RADIOS, PODCASTS, PLUGINS)

    /** A escolha guardada, ou a Biblioteca quando não há uma válida. */
    fun normalize(value: String?): String = value?.takeIf { it in CHOICES } ?: LIBRARY

    /**
     * O que abre de fato: a escolha, ou a aba [lastTab] para "Última aba usada" (a
     * Biblioteca, se nenhuma aba foi guardada).
     */
    fun resolve(choice: String?, lastTab: String?): String = when (val chosen = normalize(choice)) {
        LAST -> lastTab?.takeIf { it in TABS } ?: LIBRARY
        else -> chosen
    }
}
