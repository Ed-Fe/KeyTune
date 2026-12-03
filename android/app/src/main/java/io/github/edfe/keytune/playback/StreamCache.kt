package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.io.File

/**
 * As músicas do KeyTube guardadas no aparelho por um tempo, para cada uma ser baixada uma vez
 * só. No crossfade, a faixa que entra é lida pelos dois players: o que toca a carrega antes da
 * hora (para a troca sem crossfade não esperar) e o outro a toca. O primeiro a pedir um pedaço
 * o baixa; o outro o lê daqui. As mais antigas saem quando o espaço enche.
 *
 * Fica de fora o que não se repete: as lives (a lista delas muda o tempo todo) e os vídeos
 * mostrados com a imagem (grandes, e fora do crossfade). Os arquivos do aparelho já são lidos
 * do disco, e as rádios e os outros links tocam direto.
 */
@OptIn(UnstableApi::class)
internal object StreamCache {
    private const val MAX_BYTES = 128L * 1024 * 1024
    private const val FOLDER = "keytube-audio"
    private const val KEY_PREFIX = "keytube-audio:"

    @Volatile
    private var cache: SimpleCache? = null

    /** Um só por pasta e por processo, como o Media3 exige; fica aberto enquanto o app vive. */
    private fun cacheFor(context: Context): SimpleCache =
        cache ?: synchronized(this) {
            cache ?: SimpleCache(
                File(context.cacheDir, FOLDER),
                LeastRecentlyUsedCacheEvictor(MAX_BYTES),
                StandaloneDatabaseProvider(context.applicationContext),
            ).also { cache = it }
        }

    /**
     * A chave de uma música do KeyTube no cache, ou null se ela não passa por ele. Roda na
     * thread de carregamento: busca o endereço antes de abrir (o mesmo que o player usaria, e
     * que fica guardado), para saber se é uma live antes de decidir.
     */
    private fun keyFor(uri: Uri): String? {
        val videoId = YouTubeLinks.videoId(uri.toString()) ?: return null
        if (KeyTubeStreams.wantsVideo(videoId)) return null
        val audio = KeyTubeStreams.resolve(videoId)
        if (audio.isLive) return null
        // O formato entra na chave: um endereço novo (o antigo venceu, ou veio pelo outro
        // caminho) pode ser de outro arquivo, e os pedaços de um não servem no outro.
        val stream = Uri.parse(audio.url)
        val format = stream.getQueryParameter("itag") ?: return null
        val length = stream.getQueryParameter("clen").orEmpty()
        return "$KEY_PREFIX$videoId:$format:$length"
    }

    /** As fontes dos players: as músicas do KeyTube passam pelo cache; o resto vai direto a [upstream]. */
    fun factory(context: Context, upstream: DataSource.Factory): DataSource.Factory {
        val cached = CacheDataSource.Factory()
            .setCache(cacheFor(context))
            .setUpstreamDataSourceFactory(upstream)
            .setCacheKeyFactory { dataSpec -> keyFor(dataSpec.uri) ?: dataSpec.key ?: dataSpec.uri.toString() }
            // Um problema no cache (o disco cheio) não impede a música de tocar: ela vem da rede.
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        return DataSource.Factory { Routing(cached.createDataSource(), upstream.createDataSource()) }
    }

    /** Abre cada pedido pelo cache ou direto, conforme o endereço. */
    private class Routing(private val cached: DataSource, private val direct: DataSource) : DataSource {
        private var current: DataSource? = null

        override fun addTransferListener(transferListener: TransferListener) {
            cached.addTransferListener(transferListener)
            direct.addTransferListener(transferListener)
        }

        override fun open(dataSpec: DataSpec): Long {
            val source = if (keyFor(dataSpec.uri) != null) cached else direct
            current = source
            return source.open(dataSpec)
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            checkNotNull(current) { "read before open" }.read(buffer, offset, length)

        override fun getUri(): Uri? = current?.uri

        override fun getResponseHeaders(): Map<String, List<String>> = current?.responseHeaders ?: emptyMap()

        override fun close() {
            val source = current ?: return
            current = null
            source.close()
        }
    }
}
