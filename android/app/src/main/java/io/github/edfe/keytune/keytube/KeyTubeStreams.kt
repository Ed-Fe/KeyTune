package io.github.edfe.keytune.keytube

import android.net.Uri
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.ResolvingDataSource
import java.util.concurrent.ConcurrentHashMap

/**
 * Liga os links do YouTube ao player. A fila guarda o link `watch?v=`; só na hora de
 * tocar ele vira o endereço do áudio, que vale algumas horas e fica guardado aqui até lá.
 * Assim uma fila grande não espera o YouTube responder por todas as faixas de uma vez.
 *
 * O link sai primeiro pelo caminho rápido ([InnerTubePlayer], um pedido só); se ele falhar,
 * ou se um link dele já falhou ao tocar, pela NewPipeExtractor.
 */
@OptIn(UnstableApi::class)
object KeyTubeStreams {
    private const val MARGIN_MS = 10 * 60 * 1000L
    private const val TAG = "KeyTubeStreams"
    private val cache = ConcurrentHashMap<String, KeyTubeExtractor.ResolvedAudio>()
    /** Um pedido por vídeo de cada vez: a fila, o pré-carregamento e o crossfade pedem juntos. */
    private val locks = ConcurrentHashMap<String, Any>()
    /** Os vídeos cujo link rápido não tocou: o próximo pedido vai direto à NewPipeExtractor. */
    private val slowOnly = ConcurrentHashMap.newKeySet<String>()
    /** Os vídeos cujo link guardado veio do caminho rápido. */
    private val fromFast = ConcurrentHashMap.newKeySet<String>()
    private const val MAX_SLOW_ONLY = 500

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
        cached(videoId)?.let { return it }
        val lock = locks.computeIfAbsent(videoId) { Any() }
        try {
            synchronized(lock) {
                cached(videoId)?.let { return it }
                val audio = fetch(videoId)
                cache[videoId] = audio
                return audio
            }
        } finally {
            locks.remove(videoId, lock)
        }
    }

    private fun cached(videoId: String): KeyTubeExtractor.ResolvedAudio? =
        cache[videoId]?.takeIf { it.expiresAtMs - MARGIN_MS > System.currentTimeMillis() }

    private fun fetch(videoId: String): KeyTubeExtractor.ResolvedAudio {
        val started = SystemClock.elapsedRealtime()
        if (videoId !in slowOnly) {
            val fast = try {
                InnerTubePlayer.resolve(videoId)
            } catch (error: Exception) {
                Log.w(TAG, "fast path failed for $videoId", error)
                null
            }
            if (fast != null) {
                fromFast += videoId
                Log.i(TAG, "resolved $videoId by InnerTube in ${SystemClock.elapsedRealtime() - started} ms")
                return fast
            }
        }
        val slowStarted = SystemClock.elapsedRealtime()
        val audio = KeyTubeExtractor.resolveAudio(videoId, session())
        fromFast -= videoId
        val now = SystemClock.elapsedRealtime()
        Log.i(TAG, "resolved $videoId by NewPipe in ${now - slowStarted} ms (total ${now - started} ms)")
        return audio
    }

    /** Se o vídeo, pelo que já se sabe dele, é uma transmissão ao vivo. */
    fun isLive(videoId: String): Boolean = cache[videoId]?.isLive == true

    /** Esquece o endereço de um vídeo; o próximo pedido busca um novo. */
    fun invalidate(videoId: String) {
        // Um link que não tocou: se veio do caminho rápido, o próximo vem da NewPipeExtractor.
        cache.remove(videoId)
        if (fromFast.remove(videoId)) {
            if (slowOnly.size >= MAX_SLOW_ONLY) slowOnly.clear()
            slowOnly += videoId
        }
    }
}
