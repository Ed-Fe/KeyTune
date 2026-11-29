package io.github.edfe.keytune.keytube

import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.ResolvingDataSource
import java.util.concurrent.ConcurrentHashMap

/**
 * Liga os links do YouTube ao player. A fila guarda o link `watch?v=`; só na hora de
 * tocar ele vira o endereço do áudio, que vale algumas horas e fica guardado aqui até lá.
 * Assim uma fila grande não espera o YouTube responder por todas as faixas de uma vez.
 */
@OptIn(UnstableApi::class)
object KeyTubeStreams {
    private const val MARGIN_MS = 10 * 60 * 1000L
    private val cache = ConcurrentHashMap<String, KeyTubeExtractor.ResolvedAudio>()

    /** A sessão de quem entrou na conta, ou `null`; o app troca na abertura. */
    @Volatile
    var session: () -> String? = { null }

    /** Roda na thread de carregamento do player, que pode esperar a rede. */
    val resolver = ResolvingDataSource.Resolver { dataSpec: DataSpec ->
        val videoId = YouTubeLinks.videoId(dataSpec.uri.toString())
        if (videoId == null) {
            // Os pedaços e as listas de uma live vêm do servidor de vídeo, que confere o app
            // que pediu o link, como no áudio comum.
            if (!StreamHeaders.isVideoServer(dataSpec.uri.host)) return@Resolver dataSpec
            return@Resolver dataSpec.withAdditionalHeaders(StreamHeaders.forUrl(dataSpec.uri.toString()))
        }
        val audio = resolve(videoId)
        dataSpec.buildUpon()
            .setUri(Uri.parse(audio.url))
            .setHttpRequestHeaders(dataSpec.httpRequestHeaders + audio.headers)
            .build()
    }

    fun resolve(videoId: String): KeyTubeExtractor.ResolvedAudio {
        cache[videoId]?.takeIf { it.expiresAtMs - MARGIN_MS > System.currentTimeMillis() }?.let { return it }
        val audio = KeyTubeExtractor.resolveAudio(videoId, session())
        cache[videoId] = audio
        return audio
    }

    /** Se o vídeo, pelo que já se sabe dele, é uma transmissão ao vivo. */
    fun isLive(videoId: String): Boolean = cache[videoId]?.isLive == true

    /** Esquece o endereço de um vídeo; o próximo pedido busca um novo. */
    fun invalidate(videoId: String) {
        cache.remove(videoId)
    }
}
