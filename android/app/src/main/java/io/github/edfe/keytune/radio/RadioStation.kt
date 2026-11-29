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
