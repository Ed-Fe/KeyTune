package io.github.edfe.keytune.playback

import android.content.Context
import android.net.Uri
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaSource
import io.github.edfe.keytune.core.WebMediaLink
import io.github.edfe.keytune.net.YtDlpResolver
import io.github.edfe.keytune.keytube.YouTubeLinks
import java.io.IOException
import java.util.concurrent.CancellationException
import okhttp3.OkHttpClient

/** Translates only internally marked public pages, never normal radio, podcast or file requests. */
@OptIn(UnstableApi::class)
internal object WebMediaStreams {
    private const val SCHEME = "keytune-web"
    private const val TTL_MS = 5 * 60 * 1000L
    private const val MAX_ENTRIES = 32
    private data class Cached(val result: YtDlpResolver.Result, val untilMs: Long)
    private val cache = LinkedHashMap<String, Cached>()
    private val externalHttp by lazy {
        OkHttpDataSource.Factory(
            OkHttpClient.Builder()
                .followSslRedirects(false)
                // Called for every network request, including redirects that Media3 does not see.
                .addNetworkInterceptor { chain ->
                    val initial = chain.call().request().url
                    val request = chain.request()
                    val target = request.url
                    val sameOrigin = initial.scheme == target.scheme &&
                        initial.host == target.host && initial.port == target.port
                    chain.proceed(
                        if (sameOrigin) request else request.newBuilder()
                            .removeHeader("Origin")
                            .removeHeader("Referer")
                            .build(),
                    )
                }
                .build(),
        )
    }

    fun playbackUri(page: String): Uri = Uri.Builder().scheme(SCHEME).authority("play").appendQueryParameter("url", page).build()

    suspend fun prepare(context: Context, page: String): YtDlpResolver.Result =
        cached(page) ?: YtDlpResolver.resolve(context, page, YtDlpResolver.Mode.PLAYBACK).also { remember(page, it) }

    fun rewrite(context: Context, spec: DataSpec): DataSpec? {
        if (spec.uri.scheme != SCHEME) return null
        val page = spec.uri.getQueryParameter("url")?.takeIf {
            WebMediaLink.parse(it)?.let { link -> link.kind == WebMediaLink.Kind.PAGE && !WebMediaLink.isYouTube(link.host) } == true
        } ?: throw IOException("Invalid media page")
        return apply(spec, resolvePage(context, page).primary)
    }

    private fun resolvePage(context: Context, page: String): YtDlpResolver.Result =
        cached(page) ?: try {
            YtDlpResolver.resolveBlocking(context, page, YtDlpResolver.Mode.PLAYBACK).also { remember(page, it) }
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            throw IOException("Unable to open media page", error)
        }

    private fun apply(
        spec: DataSpec,
        stream: YtDlpResolver.Stream,
        headers: Map<String, String> = PlaybackStreamPolicy.safeHeaders(stream.headers),
    ): DataSpec =
        spec.buildUpon()
            .setUri(Uri.parse(stream.url))
            .setHttpRequestHeaders(spec.httpRequestHeaders + headers)
            .build()

    /** A manifest can reference many addresses. Keep headers scoped to its source and origin. */
    fun mediaSources(
        context: Context,
        base: MediaSource.Factory,
        resolveExternal: (String) -> YtDlpResolver.Result = { resolvePage(context, it) },
        youtubeDataSources: (Boolean) -> DataSource.Factory,
    ): MediaSource.Factory =
        object : MediaSource.Factory by base {
            override fun createMediaSource(mediaItem: MediaItem): MediaSource {
                val expectedHls = MediaItems.mimeTypeOf(mediaItem) == MimeTypes.APPLICATION_M3U8
                if (YouTubeLinks.videoId(mediaItem.mediaId) != null) {
                    return DefaultMediaSourceFactory(youtubeDataSources(expectedHls)).createMediaSource(mediaItem)
                }
                val url = MediaItems.externalWebUrl(mediaItem) ?: return base.createMediaSource(mediaItem)
                val page = url.takeIf { MediaItems.isExternalWebPage(mediaItem) }
                if (page == null && !expectedHls) return base.createMediaSource(mediaItem)
                val resolver = WebStreamResolver(resolveExternal, page, expectedHls)
                val network = if (page != null) externalHttp else DefaultHttpDataSource.Factory()
                return DefaultMediaSourceFactory(ResolvingDataSource.Factory(network, resolver)).createMediaSource(mediaItem)
            }
        }

    private class WebStreamResolver(
        private val resolveExternal: (String) -> YtDlpResolver.Result,
        private val page: String?,
        private val expectedHls: Boolean,
    ) : ResolvingDataSource.Resolver {
        @Volatile
        private var stream: YtDlpResolver.Stream? = null

        override fun resolveDataSpec(dataSpec: DataSpec): DataSpec {
            val uri = dataSpec.uri
            if (uri.scheme == SCHEME && page != null && uri.buildUpon().fragment(null).build() == playbackUri(page)) {
                val result = resolveExternal(page)
                val selected = result.primary
                PlaybackStreamPolicy.checkFormat(expectedHls, selected.isHls, result.isLive)
                stream = selected
                return apply(dataSpec, selected, PlaybackStreamPolicy.scopedWebHeaders(selected.headers))
            }
            if (WebMediaLink.parse(uri.toString()) == null) throw IOException("Invalid media stream")
            val known = stream ?: return dataSpec
            return if (WebMediaLink.sameOrigin(uri.toString(), known.url)) {
                dataSpec.withAdditionalHeaders(PlaybackStreamPolicy.scopedWebHeaders(known.headers))
            } else dataSpec
        }
    }

    @Synchronized
    fun invalidate(page: String) {
        cache.remove(page)
    }

    @Synchronized
    private fun cached(page: String): YtDlpResolver.Result? {
        val cached = cache[page] ?: return null
        if (cached.untilMs > SystemClock.elapsedRealtime()) return cached.result
        cache.remove(page)
        return null
    }

    @Synchronized
    private fun remember(page: String, result: YtDlpResolver.Result) {
        cache.remove(page)
        cache[page] = Cached(result, SystemClock.elapsedRealtime() + TTL_MS)
        while (cache.size > MAX_ENTRIES) cache.remove(cache.keys.first())
    }
}
