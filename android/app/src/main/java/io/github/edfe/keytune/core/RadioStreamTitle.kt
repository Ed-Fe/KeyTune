package io.github.edfe.keytune.core

/**
 * O que a rádio diz que está tocando (o título ICY do stream), como o
 * `clean_radio_stream_title` do KeyTune para Windows.
 */
object RadioStreamTitle {
    /**
     * O título que o stream anuncia, ou vazio quando ele não diz nada de útil: sem título
     * próprio, muitos streams mandam um pedaço do endereço ou o próprio nome da estação, e
     * nada disso é "a música de agora".
     */
    fun clean(rawTitle: String?, streamUrl: String?, stationName: String?): String {
        val title = rawTitle.orEmpty().trim().trim('-', '–', '—').trim()
        if (title.isEmpty()) return ""
        val folded = title.lowercase()
        if (folded in streamUrl.orEmpty().trim().substringBefore('#').lowercase()) return ""
        if (folded == stationName.orEmpty().trim().lowercase()) return ""
        return title
    }
}
