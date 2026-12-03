package io.github.edfe.keytune.core

/**
 * A escolha do áudio de um vídeo do YouTube entre os formatos que o InnerTube devolve, como no
 * Windows: só áudio, com link direto, a faixa que a preferência "Áudio dos vídeos dublados"
 * pede ([AudioLanguage]) e a maior taxa. O volume "estável" (DRC) só entra se não houver outro.
 */
object AudioFormats {
    data class Candidate(
        val itag: Int,
        val mimeType: String,
        val bitrate: Int,
        val url: String?,
        /** Se o formato é da faixa que o YouTube entrega; `null` quando o vídeo tem uma faixa só. */
        val isDefaultTrack: Boolean? = null,
        val isDrc: Boolean = false,
        val contentLength: Long? = null,
        /** O idioma da faixa (`en-US`), quando o vídeo tem mais de uma. */
        val language: String? = null,
        /** Se é o áudio original do vídeo (não uma dublagem); `null` quando não se sabe. */
        val isOriginal: Boolean? = null,
    )

    fun pick(formats: List<Candidate>, preference: String = AudioLanguage.DEFAULT): Candidate? {
        val audio = formats.filter { it.mimeType.startsWith("audio/") && !it.url.isNullOrEmpty() }
        if (audio.isEmpty()) return null
        val wanted = AudioLanguage.choose(audio, preference, { it.language }, { it.isOriginal })
        val main = wanted.ifEmpty {
            audio.filter { it.isDefaultTrack == true }.ifEmpty { audio.filter { it.isDefaultTrack != false } }
        }.ifEmpty { audio }
        val plain = main.filter { !it.isDrc }.ifEmpty { main }
        return plain.maxByOrNull { it.bitrate }
    }
}

/**
 * A preferência "Áudio dos vídeos dublados" do Windows: vazia, a faixa que o YouTube
 * entregar; "original", o áudio original do vídeo; ou o código de um idioma, a dublagem
 * nele (sem ela, o original). Vale para tudo o que toca do YouTube a partir do próximo
 * vídeo que for buscado.
 */
object AudioLanguage {
    const val DEFAULT = ""
    const val ORIGINAL = "original"

    /** Os idiomas oferecidos nas preferências, com o nome de cada um nele mesmo, como no Windows. */
    val LANGUAGES = listOf(
        "pt" to "Português",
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
        "zh" to "中文",
    )

    /** A preferência em uso; o app a acerta ao abrir e quando ela muda. */
    @Volatile
    var preference: String = DEFAULT

    fun normalize(value: String?): String {
        val clean = value.orEmpty().trim()
        return if (clean == ORIGINAL || LANGUAGES.any { it.first == clean }) clean else DEFAULT
    }

    /**
     * As faixas que [preference] pede entre [tracks]; vazio quando vale a que o YouTube
     * entregar (ou quando nada se sabe das faixas).
     */
    fun <T> choose(tracks: List<T>, preference: String, language: (T) -> String?, isOriginal: (T) -> Boolean?): List<T> {
        val original = tracks.filter { isOriginal(it) == true }
        return when (val wanted = normalize(preference)) {
            DEFAULT -> emptyList()
            ORIGINAL -> original
            else -> tracks.filter { matches(language(it), wanted) }.ifEmpty { original }
        }
    }

    /** Se o idioma [tag] (`pt-BR`, `pt`) é [language]. */
    fun matches(tag: String?, language: String): Boolean {
        val code = tag.orEmpty().lowercase().replace('_', '-')
        return code == language || code.startsWith("$language-")
    }

    /**
     * O idioma e se é o original, pelo `xtags` do link de um formato do YouTube
     * (`acont=original:lang=en-US`, já decodificado ou não). Sem `xtags`, ambos `null`.
     */
    fun fromXtags(url: String?): Pair<String?, Boolean?> {
        val raw = url?.substringAfter("xtags=", "")?.substringBefore('&').orEmpty()
        if (raw.isEmpty()) return null to null
        val tags = java.net.URLDecoder.decode(raw, "UTF-8")
        val parts = tags.split(':').mapNotNull { part ->
            val key = part.substringBefore('=', "")
            if (key.isEmpty()) null else key to part.substringAfter('=')
        }.toMap()
        val content = parts["acont"]
        return parts["lang"] to content?.let { it == "original" }
    }
}
