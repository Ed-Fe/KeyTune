package io.github.edfe.keytune.keytube

import org.json.JSONArray
import org.json.JSONException
import java.security.MessageDigest
import java.security.SecureRandom

/**
 * Os trechos que a comunidade SponsorBlock marcou nos vídeos do YouTube, como no KeyTune
 * para Windows: as categorias, as escolhas padrão, a leitura da resposta do servidor e a
 * regra de quando um trecho vale. Os pedidos ficam em [SponsorBlockClient].
 */
object SponsorBlockSegments {
    /** As categorias, na ordem das Preferências do Windows. */
    val CATEGORIES = listOf(
        "sponsor", "selfpromo", "interaction", "intro", "outro", "preview", "hook", "filler", "music_offtopic",
    )
    val DEFAULT_CATEGORIES = listOf("sponsor", "selfpromo", "interaction", "music_offtopic")

    /** Ao chegar num trecho: pular sozinho (e avisar) ou só avisar. */
    const val MODE_SKIP = "skip"
    const val MODE_NOTIFY = "notify"
    val MODES = listOf(MODE_SKIP, MODE_NOTIFY)

    /** Os tipos de ação que o player cumpre: pular e silenciar. Capítulos e destaques ficam de fora. */
    const val ACTION_SKIP = "skip"
    const val ACTION_MUTE = "mute"
    val ACTION_TYPES = listOf(ACTION_SKIP, ACTION_MUTE)

    /** Folga para não pular um trecho que já está terminando, nem voltar a pulá-lo logo após o fim. */
    const val END_MARGIN_MS = 500L
    /** Voltar para antes do início de um trecho já pulado faz ele valer de novo. */
    const val REARM_MARGIN_MS = 1_000L
    /** O menor trecho que dá para enviar. */
    const val MINIMUM_SUBMITTED_MS = 1_000L

    private const val HASH_PREFIX_LENGTH = 4

    data class Segment(
        val uuid: String,
        val category: String,
        val actionType: String,
        val startMs: Long,
        val endMs: Long,
    ) {
        /** O que identifica o trecho, mesmo sem UUID. */
        val key: String get() = uuid.ifEmpty { "$category:$startMs:$endMs" }
    }

    /** As categorias conhecidas de [value], sem repetir, na ordem de [CATEGORIES]. */
    fun normalize(value: Collection<String>): List<String> {
        val wanted = value.map { it.trim() }.toSet()
        return CATEGORIES.filter { it in wanted }
    }

    /** O começo do SHA-256 do id: o servidor responde por prefixo e não fica sabendo qual vídeo toca. */
    fun hashPrefix(videoId: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(videoId.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it.toInt() and 0xff) }.take(HASH_PREFIX_LENGTH)
    }

    /** Um id privado novo para enviar e votar; o SponsorBlock pede ao menos 30 caracteres. */
    fun newUserId(): String {
        val bytes = ByteArray(32)
        SecureRandom().nextBytes(bytes)
        return bytes.joinToString("") { "%02x".format(it.toInt() and 0xff) }
    }

    /** Os trechos de [videoId] na resposta da busca por prefixo, em ordem de início. */
    fun parse(text: String, videoId: String, categories: Collection<String> = CATEGORIES): List<Segment> {
        val allowed = categories.toSet()
        val videos = try {
            JSONArray(text)
        } catch (exc: JSONException) {
            return emptyList()
        }
        val segments = mutableListOf<Segment>()
        for (index in 0 until videos.length()) {
            val video = videos.optJSONObject(index) ?: continue
            if (video.optString("videoID") != videoId) continue
            val entries = video.optJSONArray("segments") ?: continue
            for (entryIndex in 0 until entries.length()) {
                val entry = entries.optJSONObject(entryIndex) ?: continue
                val category = entry.optString("category")
                val actionType = entry.optString("actionType").ifEmpty { ACTION_SKIP }
                if (category !in allowed || actionType !in ACTION_TYPES) continue
                val bounds = entry.optJSONArray("segment") ?: continue
                if (bounds.length() < 2) continue
                val start = bounds.optDouble(0, Double.NaN)
                val end = bounds.optDouble(1, Double.NaN)
                if (start.isNaN() || end.isNaN() || end <= start) continue
                segments += Segment(
                    uuid = entry.optString("UUID"),
                    category = category,
                    actionType = actionType,
                    startMs = (start * 1000).toLong(),
                    endMs = (end * 1000).toLong(),
                )
            }
        }
        return segments.sortedBy { it.startMs }
    }

    /**
     * Os trechos de um vídeo e quais já foram tratados, como o Windows: um trecho vale uma
     * vez ao entrar nele; voltar para antes do começo faz ele valer de novo. Desfazer um pulo
     * volta ao começo sem rearmar, para o trecho não ser pulado outra vez.
     */
    class Tracker(val segments: List<Segment>) {
        private val handled = mutableSetOf<String>()

        /** O trecho em que [positionMs] acabou de entrar, ou `null`. */
        fun enter(positionMs: Long): Segment? {
            for (segment in segments) {
                if (positionMs < segment.startMs - REARM_MARGIN_MS) {
                    handled.remove(segment.key)
                    continue
                }
                if (segment.key in handled) continue
                if (positionMs >= segment.startMs && positionMs < segment.endMs - END_MARGIN_MS) {
                    handled += segment.key
                    return segment
                }
            }
            return null
        }
    }
}
