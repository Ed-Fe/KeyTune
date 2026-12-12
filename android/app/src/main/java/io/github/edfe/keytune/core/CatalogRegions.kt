package io.github.edfe.keytune.core

import java.util.Locale

/** Países dos catálogos, sem gravar uma escolha quando se usa o padrão. */
object CatalogRegions {
    private fun code(value: String?): String? =
        value?.trim()?.uppercase(Locale.ROOT)?.takeIf { it.length == 2 && it.all { letter -> letter in 'A'..'Z' } }

    fun radio(savedRadio: String?, deviceCountry: String): String =
        code(savedRadio) ?: code(deviceCountry).orEmpty()

    fun podcasts(savedPodcasts: String?, effectiveRadio: String): String =
        code(savedPodcasts) ?: effectiveRadio
}
