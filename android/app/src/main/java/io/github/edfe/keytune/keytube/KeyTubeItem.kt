package io.github.edfe.keytune.keytube

/**
 * Uma linha das listas do KeyTube: uma música ou um vídeo, que tocam, ou um álbum, uma
 * playlist, um artista, um canal, uma seção ou uma pasta (um país do Em alta, uma
 * categoria de Moods e gêneros), que se abrem.
 */
data class KeyTubeItem(
    val kind: Kind,
    val title: String,
    /** Artista, álbum, número de faixas: o que a lista mostra embaixo do título. */
    val subtitle: String = "",
    /** O artista ou o canal, que vai para o player. */
    val artist: String = "",
    val videoId: String? = null,
    val durationSeconds: Long = -1,
    /**
     * Para abrir: um link (busca pela NewPipeExtractor), um browseId do YouTube Music, ou
     * [CHART_PREFIX] e [MOOD_PREFIX] seguidos do país ou da categoria.
     */
    val openRef: String? = null,
    /** Os itens de uma seção da página inicial, que já vêm junto com ela. */
    val children: List<KeyTubeItem> = emptyList(),
    /** Uma transmissão ao vivo, que toca pela lista HLS. */
    val isLive: Boolean = false,
    /** Um Short do YouTube. */
    val isShort: Boolean = false,
    /** O id da entrada numa playlist da conta, que a remoção da faixa pede. */
    val setVideoId: String? = null,
) {
    enum class Kind { SONG, VIDEO, ALBUM, PLAYLIST, ARTIST, CHANNEL, SHELF, CATEGORY }

    val isPlayable: Boolean get() = videoId != null

    companion object {
        /** `chart:BR`: as playlists do Em alta de um país (`ZZ` é o Global). */
        const val CHART_PREFIX = "chart:"

        /** `mood:<params>`: as playlists de uma categoria de Moods e gêneros. */
        const val MOOD_PREFIX = "mood:"

        /** Uma busca dentro de um canal: o link do canal, uma quebra de linha e o que se buscou. */
        const val CHANNEL_SEARCH_PREFIX = "channel-search:"
    }
}

/** Uma página de resultados; [more] traz a próxima, quando há. Roda fora da thread principal. */
class KeyTubePage(val items: List<KeyTubeItem>, val more: (() -> KeyTubePage)? = null)
