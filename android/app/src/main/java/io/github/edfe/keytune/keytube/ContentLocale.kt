package io.github.edfe.keytune.keytube

import java.util.Locale

/**
 * O idioma e a região do conteúdo do YouTube, como `content_locale.py` no Windows. As
 * Preferências guardam a escolha; quem busca, lista ou toca só pergunta aqui. Vazio segue o
 * aparelho.
 */
object ContentLocale {
    /** Códigos que o YouTube aceita em `hl`, com o nome que cada idioma dá a si mesmo. */
    val LANGUAGES: List<Pair<String, String>> = listOf(
        "pt" to "Português (Brasil)",
        "pt-PT" to "Português (Portugal)",
        "en" to "English",
        "es" to "Español",
        "fr" to "Français",
        "de" to "Deutsch",
        "it" to "Italiano",
        "nl" to "Nederlands",
        "pl" to "Polski",
        "tr" to "Türkçe",
        "ru" to "Русский",
        "ar" to "العربية",
        "hi" to "हिन्दी",
        "ja" to "日本語",
        "ko" to "한국어",
        "zh-CN" to "中文 (简体)",
    )

    @Volatile
    private var language = ""

    @Volatile
    private var region = ""

    /** Muda a cada escolha nova, para quem guarda o idioma (o NewPipe) se refazer. */
    @Volatile
    var version = 0
        private set

    fun normalizeLanguage(value: String?): String {
        val wanted = value.orEmpty().trim().replace('_', '-')
        return LANGUAGES.firstOrNull { it.first.equals(wanted, ignoreCase = true) }?.first.orEmpty()
    }

    fun normalizeRegion(value: String?): String {
        val wanted = value.orEmpty().trim().uppercase(Locale.ROOT)
        return wanted.takeIf { it.length == 2 && it.all(Char::isLetter) }.orEmpty()
    }

    fun configure(language: String?, region: String?) {
        val newLanguage = normalizeLanguage(language)
        val newRegion = normalizeRegion(region)
        if (newLanguage == this.language && newRegion == this.region) return
        this.language = newLanguage
        this.region = newRegion
        version++
    }

    /** O `hl` dos pedidos: o escolhido, ou o idioma do aparelho. */
    fun hl(): String = language.ifEmpty { Locale.getDefault().language.ifEmpty { "en" } }

    /** O `gl` dos pedidos: o país escolhido, ou o do aparelho; nulo quando não há. */
    fun gl(): String? = region.ifEmpty { Locale.getDefault().country.takeIf { it.length == 2 } }

    /** O idioma e o país separados, como o NewPipe pede (pt-PT vira pt e PT). */
    fun languageAndCountry(): Pair<String, String?> {
        val code = hl()
        val parts = code.split('-')
        return parts[0] to (gl() ?: parts.getOrNull(1))
    }
}
