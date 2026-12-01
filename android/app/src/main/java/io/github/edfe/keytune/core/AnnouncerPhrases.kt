package io.github.edfe.keytune.core

import kotlin.math.pow

/** O que o locutor fala de uma faixa: o título e, quando se sabe, o artista. */
data class AnnouncedTrack(val title: String, val artist: String)

/**
 * As regras do modo locutor, como `announcer/phrases.py` e `split_artist_and_title` no
 * Windows. As frases ficam nas strings do app (com %1$s para o título e %2$s para o
 * artista); aqui só se escolhe qual delas e o que entra nela.
 */
object AnnouncerPhrases {
    const val RATE_MIN = -10
    const val RATE_MAX = 10
    const val DEFAULT_RATE = 0
    const val VOLUME_MIN = 10
    const val VOLUME_MAX = 100
    const val DEFAULT_VOLUME = 80

    /** A voz começa este tempo depois da faixa, como `START_DELAY_SECONDS` no Windows. */
    const val START_DELAY_MS = 1_200L

    private val SEPARATORS = listOf(" — ", " – ", " - ")

    /** `"Artista - Faixa"` vira título "Faixa" e artista "Artista"; outro nome fica só como título. */
    fun splitArtistAndTitle(label: String): AnnouncedTrack {
        val clean = label.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
        for (separator in SEPARATORS) {
            val at = clean.indexOf(separator)
            if (at < 0) continue
            val artist = clean.substring(0, at).trim()
            val title = clean.substring(at + separator.length).trim()
            if (artist.isNotEmpty() && title.isNotEmpty()) return AnnouncedTrack(title, artist)
        }
        return AnnouncedTrack(clean, "")
    }

    /**
     * O título e o artista da faixa. Sem artista nas informações, o título (ou o nome que a
     * lista mostra) no formato "Artista - Faixa" dá os dois, como num arquivo local.
     */
    fun trackOf(title: String?, artist: String?, label: String?): AnnouncedTrack? {
        val cleanTitle = title?.trim().orEmpty()
        val cleanArtist = artist?.trim().orEmpty()
        if (cleanTitle.isNotEmpty() && cleanArtist.isNotEmpty()) return AnnouncedTrack(cleanTitle, cleanArtist)
        val found = splitArtistAndTitle(cleanTitle.ifEmpty { label?.trim().orEmpty() })
        return found.takeIf { it.title.isNotEmpty() }
    }

    /**
     * A frase da faixa: [withArtist] ou [titleOnly] (os modelos, com %1$s e %2$s), a de
     * número [variant] na roda, para não repetir sempre a mesma.
     */
    fun text(track: AnnouncedTrack, variant: Int, withArtist: List<String>, titleOnly: List<String>): String {
        val pool = if (track.artist.isNotEmpty()) withArtist else titleOnly
        if (track.title.isEmpty() || pool.isEmpty()) return ""
        val template = pool[Math.floorMod(variant, pool.size)]
        return template.replace("%1\$s", track.title).replace("%2\$s", track.artist)
    }

    /** A velocidade da fala (-10 a 10, como no Windows) no multiplicador do Android: de 0,5 a 2. */
    fun speechRate(rate: Int): Float = 2.0.pow(rate.coerceIn(RATE_MIN, RATE_MAX) / 10.0).toFloat()

    /** O volume da fala (10 a 100) na fração que o Android usa. */
    fun speechVolume(volume: Int): Float = volume.coerceIn(VOLUME_MIN, VOLUME_MAX) / 100f
}
