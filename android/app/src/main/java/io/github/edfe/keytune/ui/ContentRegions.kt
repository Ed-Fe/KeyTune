package io.github.edfe.keytune.ui

import java.text.Collator
import java.util.IllformedLocaleException
import java.util.Locale

/**
 * A lista curta de países do Windows (`CONTENT_REGIONS`, os países do Em alta do YouTube), a
 * mesma da região do KeyTube, do "Meu país" das rádios e do catálogo dos podcasts.
 */
object ContentRegions {
    /** Os códigos dos países, em ordem alfabética pelo nome no idioma do aparelho. */
    fun sortedCodes(): List<String> {
        val collator = Collator.getInstance()
        return KeyTubeFragment.CHART_CONTINENTS.flatMap { it.second }.distinct()
            .sortedWith { a, b -> collator.compare(name(a), name(b)) }
    }

    /** O nome do país no idioma do aparelho, ou o próprio código quando não há nome. */
    fun name(code: String): String = try {
        Locale.Builder().setRegion(code).build().displayCountry.ifEmpty { code }
    } catch (exc: IllformedLocaleException) {
        code
    }
}
