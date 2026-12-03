package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.cache.CacheDataSink
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.io.File

/**
 * As músicas do KeyTube guardadas no aparelho por um tempo, para cada uma ser baixada uma vez
 * só. Perto do fim de uma faixa, o player que toca já começa a baixar a próxima (para a troca
 * sem crossfade não esperar); no crossfade, é o outro player que a toca, e ele lê daqui o que
 * o primeiro já baixou. O que fica guardado aparece em pedaços pequenos ([FRAGMENT_BYTES]), e
 * a rede é lida em partes ([Chunked]): quando o player que toca para de baixar, fica no ar no
 * máximo uma parte, que não chega a ser jogada fora inteira. As mais antigas saem quando o
 * espaço enche.
 *
 * Fica de fora o que não se repete: as lives (a lista delas muda o tempo todo) e os vídeos
 * mostrados com a imagem (grandes, e fora do crossfade). Os arquivos do aparelho já são lidos
 * do disco, e as rádios e os outros links tocam direto.
 */
@OptIn(UnstableApi::class)
internal object StreamCache {
    private const val MAX_BYTES = 128L * 1024 * 1024
    private const val FRAGMENT_BYTES = 256L * 1024
    /** O tamanho de cada pedido à rede, como os outros programas fazem com o YouTube. */
    private const val CHUNK_BYTES = 512L * 1024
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
     * As fontes dos players: as músicas do KeyTube passam pelo cache; o resto vai pelo
     * [KeyTubeStreams.resolver], direto da rede ou do disco ([network]).
     */
    fun factory(context: Context, network: DataSource.Factory): DataSource.Factory {
        val cache = cacheFor(context)
        val cached = CacheDataSource.Factory()
            .setCache(cache)
            .setUpstreamDataSourceFactory { Chunked(network.createDataSource()) }
            .setCacheWriteDataSinkFactory(CacheDataSink.Factory().setCache(cache).setFragmentSize(FRAGMENT_BYTES))
            // Um problema no cache (o disco cheio) não impede a música de tocar: ela vem da rede.
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        val direct = ResolvingDataSource.Factory(network, KeyTubeStreams.resolver)
        return DataSource.Factory { Routing(cached.createDataSource(), direct.createDataSource()) }
    }

    /**
     * O pedido de uma música do KeyTube já com o endereço do áudio e a chave dela no cache, ou
     * null se ela não passa por ele. O endereço é buscado uma vez só (e fica guardado em
     * [KeyTubeStreams]), e a mesma resposta dá a chave e os bytes: eles não podem vir de
     * arquivos diferentes.
     */
    private fun cachedSpec(dataSpec: DataSpec): DataSpec? {
        val videoId = YouTubeLinks.videoId(dataSpec.uri.toString()) ?: return null
        if (KeyTubeStreams.wantsVideo(videoId)) return null
        val audio = KeyTubeStreams.resolve(videoId)
        if (audio.isLive) return null
        // O formato entra na chave: um endereço novo (o antigo venceu, ou veio pelo outro
        // caminho) pode ser de outro arquivo, e os pedaços de um não servem no outro.
        val stream = Uri.parse(audio.url)
        // Sem o tamanho, duas versões do mesmo formato (outra dublagem) teriam a mesma chave.
        val format = stream.getQueryParameter("itag") ?: return null
        val length = stream.getQueryParameter("clen")?.toLongOrNull() ?: return null
        return dataSpec.buildUpon()
            .setUri(stream)
            .setHttpRequestHeaders(dataSpec.httpRequestHeaders + audio.headers)
            .setKey("$KEY_PREFIX$videoId:$format:$length")
            .build()
    }

    /**
     * Lê o arquivo do YouTube em partes de [CHUNK_BYTES], cada uma com o seu pedido. Um player
     * que para de baixar (o buffer encheu) deixa no ar só o resto da parte, e não tudo o que o
     * servidor mandaria até encher a conexão; e o servidor não segura a velocidade.
     */
    private class Chunked(private val upstream: DataSource) : DataSource {
        private var spec: DataSpec? = null
        private var position = 0L
        private var end = 0L
        private var chunkLeft = 0L

        override fun addTransferListener(transferListener: TransferListener) = upstream.addTransferListener(transferListener)

        override fun open(dataSpec: DataSpec): Long {
            val total = dataSpec.uri.getQueryParameter("clen")?.toLongOrNull()
            if (total == null) {
                spec = null
                return upstream.open(dataSpec)
            }
            spec = dataSpec
            position = dataSpec.position
            end = if (dataSpec.length != C.LENGTH_UNSET.toLong()) position + dataSpec.length else total
            chunkLeft = 0L
            if (position < end) openChunk(dataSpec)
            return end - position
        }

        private fun openChunk(dataSpec: DataSpec) {
            val length = minOf(CHUNK_BYTES, end - position)
            upstream.open(dataSpec.subrange(position - dataSpec.position, length))
            chunkLeft = length
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
            val dataSpec = spec ?: return upstream.read(buffer, offset, length)
            if (length == 0) return 0
            if (position >= end) return C.RESULT_END_OF_INPUT
            var read = C.RESULT_END_OF_INPUT
            // Uma parte acabou (ou o servidor a mandou menor): a próxima começa onde esta parou.
            for (attempt in 0..1) {
                if (chunkLeft == 0L || attempt == 1) {
                    upstream.close()
                    openChunk(dataSpec)
                }
                read = upstream.read(buffer, offset, minOf(length.toLong(), chunkLeft).toInt())
                if (read != C.RESULT_END_OF_INPUT) break
            }
            if (read == C.RESULT_END_OF_INPUT) return read
            position += read
            chunkLeft -= read
            return read
        }

        override fun getUri(): Uri? = upstream.uri

        override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

        override fun close() {
            spec = null
            upstream.close()
        }
    }

    /** Abre cada pedido pelo cache ou direto, conforme o endereço. */
    private class Routing(private val cached: DataSource, private val direct: DataSource) : DataSource {
        private var current: DataSource? = null

        override fun addTransferListener(transferListener: TransferListener) {
            cached.addTransferListener(transferListener)
            direct.addTransferListener(transferListener)
        }

        override fun open(dataSpec: DataSpec): Long {
            val spec = cachedSpec(dataSpec)
            val source = if (spec != null) cached else direct
            current = source
            return source.open(spec ?: dataSpec)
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
