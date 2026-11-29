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

    /** Roda na thread de carregamento do player, que pode esperar a rede. */
    val resolver = ResolvingDataSource.Resolver { dataSpec: DataSpec ->
        val videoId = YouTubeLinks.videoId(dataSpec.uri.toString()) ?: return@Resolver dataSpec
        val audio = resolve(videoId)
        dataSpec.buildUpon()
            .setUri(Uri.parse(audio.url))
            .setHttpRequestHeaders(dataSpec.httpRequestHeaders + audio.headers)
            .build()
    }

    fun resolve(videoId: String): KeyTubeExtractor.ResolvedAudio {
        cache[videoId]?.takeIf { it.expiresAtMs - MARGIN_MS > System.currentTimeMillis() }?.let { return it }
        val audio = KeyTubeExtractor.resolveAudio(videoId)
        cache[videoId] = audio
        return audio
    }

    /** Esquece o endereço de um vídeo; o próximo pedido busca um novo. */
    fun invalidate(videoId: String) {
        cache.remove(videoId)
    }
}
