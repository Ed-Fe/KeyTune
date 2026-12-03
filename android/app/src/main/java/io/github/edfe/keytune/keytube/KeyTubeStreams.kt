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

    /**
     * Se o vídeo deve tocar com a imagem ("Mostrar o vídeo" ligado e um vídeo, não uma música);
     * o player troca ao abrir. Roda na thread de carregamento.
     */
    @Volatile
    var wantsVideo: (String) -> Boolean = { false }

    /** As entradas com imagem ficam no mesmo [cache], com este começo na chave. */
    private const val VIDEO_KEY = "video:"

    /** O do player principal: com "Mostrar o vídeo", os vídeos vêm com a imagem. Roda na thread de carregamento. */
    val resolver: ResolvingDataSource.Resolver = resolverFor(allowVideo = true)

    /**
     * O dos players do crossfade, que tocam só o som da faixa (uma faixa mostrada com a imagem
     * fica fora do crossfade): sempre o áudio, sem baixar o arquivo com imagem.
     */
    val audioResolver: ResolvingDataSource.Resolver = resolverFor(allowVideo = false)

    /** Roda na thread de carregamento do player, que pode esperar a rede. */
    private fun resolverFor(allowVideo: Boolean) = ResolvingDataSource.Resolver { dataSpec: DataSpec ->
        val videoId = YouTubeLinks.videoId(dataSpec.uri.toString())
        if (videoId == null) {
            // Os pedaços e as listas de uma live vêm do servidor de vídeo, que confere o app
            // que pediu o link, como no áudio comum.
            if (!StreamHeaders.isVideoServer(dataSpec.uri.host)) return@Resolver dataSpec
            return@Resolver dataSpec.withAdditionalHeaders(StreamHeaders.forUrl(dataSpec.uri.toString()))
        }
        val audio = if (allowVideo && wantsVideo(videoId)) resolveVideo(videoId) else resolve(videoId)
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

    /**
     * O arquivo com imagem e som de um vídeo, para mostrar no player. Ao vivo é a mesma lista
     * HLS do áudio, que já tem a imagem; sem arquivo com imagem, vem só o áudio.
     */
    fun resolveVideo(videoId: String): KeyTubeExtractor.ResolvedAudio {
        val key = VIDEO_KEY + videoId
        cached(key)?.let { return it }
        cached(videoId)?.takeIf { it.isLive }?.let { return it }
        val lock = locks.computeIfAbsent(key) { Any() }
        try {
            synchronized(lock) {
                cached(key)?.let { return it }
                val started = SystemClock.elapsedRealtime()
                val video = KeyTubeExtractor.resolveVideo(videoId, session())
                Log.i(TAG, "resolved video of $videoId by NewPipe in ${SystemClock.elapsedRealtime() - started} ms")
                cache[key] = video
                if (video.isLive) cache[videoId] = video
                return video
            }
        } finally {
            locks.remove(key, lock)
        }
    }

    private fun cached(key: String): KeyTubeExtractor.ResolvedAudio? =
        cache[key]?.takeIf { it.expiresAtMs - MARGIN_MS > System.currentTimeMillis() }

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
        cache.remove(VIDEO_KEY + videoId)
        if (fromFast.remove(videoId)) {
            if (slowOnly.size >= MAX_SLOW_ONLY) slowOnly.clear()
            slowOnly += videoId
        }
    }
}
