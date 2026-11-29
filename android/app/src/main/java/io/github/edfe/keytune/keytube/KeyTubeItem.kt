package io.github.edfe.keytune.keytube

/**
 * Uma linha das listas do KeyTube: uma música ou um vídeo, que tocam, ou um álbum, uma
 * playlist, um artista ou uma seção da página inicial, que se abrem.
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
    /** Para abrir: um link (busca sem conta) ou um browseId do YouTube Music (com a conta). */
    val openRef: String? = null,
    /** Os itens de uma seção da página inicial, que já vêm junto com ela. */
    val children: List<KeyTubeItem> = emptyList(),
    /** Uma transmissão ao vivo, que toca pela lista HLS. */
    val isLive: Boolean = false,
) {
    enum class Kind { SONG, VIDEO, ALBUM, PLAYLIST, ARTIST, SHELF }

    val isPlayable: Boolean get() = videoId != null
}

/** Uma página de resultados; [more] traz a próxima, quando há. Roda fora da thread principal. */
class KeyTubePage(val items: List<KeyTubeItem>, val more: (() -> KeyTubePage)? = null)
