package io.github.edfe.keytune.radio

import io.github.edfe.keytune.core.MediaTypes
import org.json.JSONObject

/** Uma estação do Radio Browser, ou um stream colado pelo usuário (sem [uuid]). */
data class RadioStation(
    val name: String,
    val streamUrl: String,
    val uuid: String = "",
    val country: String = "",
    val countryCode: String = "",
    val language: String = "",
    val tags: List<String> = emptyList(),
    val codec: String = "",
    val bitrate: Int = 0,
    val homepage: String = "",
    /** Quantas vezes foi ouvida nos últimos dias, pelo diretório; é o que ordena as mais ouvidas. */
    val clicks: Int = 0,
    val state: String = "",
) {
    val key: String get() = uuid.ifEmpty { streamUrl }

    fun toJson(): JSONObject = JSONObject()
        .put("name", name)
        .put("stream_url", streamUrl)
        .put("station_uuid", uuid)
        .put("country", country)
        .put("country_code", countryCode)
        .put("language", language)
        .put("tags", tags.joinToString(","))
        .put("codec", codec)
        .put("bitrate", bitrate)
        .put("homepage", homepage)

    companion object {
        /** Lê uma estação da resposta do Radio Browser; `null` quando não dá para tocá-la. */
        fun fromApi(payload: JSONObject?): RadioStation? {
            if (payload == null) return null
            // `url_resolved` já vem sem playlist nem redirecionamento no caminho.
            val stream = payload.optString("url_resolved").trim().ifEmpty { payload.optString("url").trim() }
            val name = payload.optString("name").trim()
            if (name.isEmpty() || !MediaTypes.isWebUrl(stream)) return null
            return RadioStation(
                name = name,
                streamUrl = stream,
                uuid = payload.optString("stationuuid").trim(),
                country = payload.optString("country").trim(),
                countryCode = payload.optString("countrycode").trim().uppercase(),
                language = payload.optString("language").trim(),
                tags = payload.optString("tags").split(',').map { it.trim() }.filter { it.isNotEmpty() },
                codec = payload.optString("codec").trim(),
                bitrate = payload.optInt("bitrate").coerceAtLeast(0),
                homepage = payload.optString("homepage").trim(),
                clicks = payload.optInt("clickcount").coerceAtLeast(0),
                state = payload.optString("state").trim(),
            )
        }

        fun fromJson(payload: JSONObject?): RadioStation? {
            if (payload == null) return null
            val name = payload.optString("name").trim()
            val stream = payload.optString("stream_url").trim()
            if (name.isEmpty() || !MediaTypes.isWebUrl(stream)) return null
            return RadioStation(
                name = name,
                streamUrl = stream,
                uuid = payload.optString("station_uuid").trim(),
                country = payload.optString("country").trim(),
                countryCode = payload.optString("country_code").trim(),
                language = payload.optString("language").trim(),
                tags = payload.optString("tags").split(',').map { it.trim() }.filter { it.isNotEmpty() },
                codec = payload.optString("codec").trim(),
                bitrate = payload.optInt("bitrate").coerceAtLeast(0),
                homepage = payload.optString("homepage").trim(),
            )
        }
    }
}

/** Uma página de rádios do diretório; [hasMore] diz se pode haver outra depois. */
data class RadioPage(val stations: List<RadioStation>, val hasMore: Boolean)

/** Um país, estado, gênero ou grafia de idioma do diretório, com quantas rádios tem. [code] é o do país ou do idioma. */
data class RadioGroup(val name: String, val stationCount: Int, val code: String = "")

/** O que vai para o diretório público ao cadastrar uma rádio, como no Windows. */
data class RadioSubmission(
    val name: String,
    val url: String,
    val countryCode: String = "",
    val languageCodes: String = "",
    val tags: String = "",
    val homepage: String = "",
    val favicon: String = "",
) {
    fun fields(): Map<String, String> = mapOf(
        "name" to name,
        "url" to url,
        "homepage" to homepage,
        "favicon" to favicon,
        "countrycode" to countryCode,
        "languagecodes" to languageCodes,
        "tags" to tags,
    ).mapValues { it.value.trim() }.filterValues { it.isNotEmpty() }

    companion object {
        const val NAME_LIMIT = 400

        /** Separa por vírgula e tira os vazios: "pt, en ," vira "pt,en". */
        fun commaList(text: String): String = text.split(',').map { it.trim() }.filter { it.isNotEmpty() }.joinToString(",")

        fun isHttpUrl(text: String): Boolean {
            val uri = runCatching { java.net.URI(text.trim()) }.getOrNull() ?: return false
            return (uri.scheme.equals("http", true) || uri.scheme.equals("https", true)) && !uri.host.isNullOrEmpty()
        }
    }
}
