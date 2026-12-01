package io.github.edfe.keytune.download

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Log
import android.widget.Toast
import androidx.annotation.RequiresApi
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeExtractor
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.net.Http
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * Baixar a mídia, como o `Ctrl+Shift+B` do Windows: músicas e vídeos do KeyTube (só o
 * áudio) e episódios de podcast. Um de cada vez, na ordem em que foram pedidos, para a
 * pasta Music/KeyTune do aparelho, onde qualquer app de música e a Biblioteca do KeyTune
 * os encontram. No Android 8 e 9 vão para a pasta do app, que não pede permissão.
 *
 * O começo, o fim e os erros são falados pela tela aberta ([announcer]); sem tela, num aviso.
 * Enquanto a fila anda, o [DownloadService] fica em primeiro plano, para o download seguir
 * com o app fechado, e mostra o progresso numa notificação com o botão de cancelar.
 */
class MediaDownloads(private val context: Context, private val session: () -> String?) {
    /** O que baixar: um vídeo do YouTube ([videoId]) ou um endereço direto ([url]). */
    data class Request(
        val title: String,
        val artist: String,
        val videoId: String? = null,
        val url: String? = null,
        val mime: String? = null,
        /** De qual rodada da fila o pedido é; um "Cancelar" depois dele o tira da fila. */
        internal val generation: Long = 0,
    )

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val queue = Channel<Request>(Channel.UNLIMITED)
    private val waiting = AtomicInteger(0)
    private val mainHandler = Handler(Looper.getMainLooper())

    /** Quem fala na tela aberta; a tela põe ao aparecer e tira ao sair. Só na linha principal. */
    var announcer: ((String, AnnounceKind) -> Unit)? = null

    /** O que está baixando agora: o título, quantos esperam atrás dele e quanto já veio. */
    data class Status(val title: String, val waiting: Int, val doneBytes: Long, val totalBytes: Long?)

    /** O download de agora, ou null com a fila vazia. */
    @Volatile
    var status: Status? = null
        private set

    /** Quem mostra o progresso (o [DownloadService]); chamado na linha principal, com null quando a fila esvazia. */
    var listener: ((Status?) -> Unit)? = null

    /** Muda a cada "Cancelar": o download em andamento e os que esperavam param. */
    private val cancelGeneration = AtomicLong(0)
    private var lastProgressAt = 0L

    private class Cancelled : IOException("cancelled")

    init {
        scope.launch {
            for (request in queue) {
                val generation = cancelGeneration.get()
                if (request.generation == generation) download(request, generation)
                if (waiting.decrementAndGet() == 0) publish(null)
            }
        }
    }

    fun enqueue(request: Request) {
        val ahead = waiting.getAndIncrement()
        queue.trySend(request.copy(generation = cancelGeneration.get()))
        DownloadService.start(context)
        say(
            if (ahead == 0) context.getString(R.string.download_started, request.title)
            else context.getString(R.string.download_queued, request.title, ahead),
        )
    }

    /** Onde os arquivos ficam, para falar no fim. */
    val folderText: String
        get() = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) "${Environment.DIRECTORY_MUSIC}/$FOLDER" else appFolder().absolutePath

    /** Cancela o download em andamento e os que esperam na fila, como o Cancelar do Windows. */
    fun cancelAll() {
        if (waiting.get() == 0) return
        cancelGeneration.incrementAndGet()
        say(context.getString(R.string.download_cancelled_all), AnnounceKind.DOWNLOAD)
    }

    private fun download(request: Request, generation: Long) {
        var target: Target? = null
        val progress = Progress(request.title, generation)
        progress.report(0, null)
        try {
            val source = source(request)
            val extension = DownloadNames.extensionFor(source.mime, source.url)
            val name = DownloadNames.fileName(request.artist, request.title, extension)
            target = createTarget(name, DownloadNames.mimeFor(extension))
            target.open().use { output -> copy(source, output, progress) }
            target.finish()
            Cues.play(context, Cue.DOWNLOAD_DONE)
            say(context.getString(R.string.download_done, request.title, target.where), AnnounceKind.DOWNLOAD)
        } catch (_: Cancelled) {
            target?.discard()
        } catch (exc: Exception) {
            Log.w(TAG, "Download failed", exc)
            target?.discard()
            val reason = when {
                KeyTubeException.reasonOf(exc) != null -> KeyTubeException.message(context, exc)
                exc is IOException -> context.getString(R.string.download_error_network)
                else -> context.getString(R.string.download_error_storage)
            }
            say(context.getString(R.string.download_failed, request.title, reason), AnnounceKind.ERRORS)
        }
    }

    /** Conta o que chegou e avisa o serviço, no máximo algumas vezes por segundo; para se cancelarem. */
    private inner class Progress(val title: String, val generation: Long) {
        var done = 0L
        var total: Long? = null

        fun add(bytes: Int) {
            done += bytes
            if (cancelGeneration.get() != generation) throw Cancelled()
            val now = System.currentTimeMillis()
            if (now - lastProgressAt >= PROGRESS_INTERVAL_MS) report(done, total)
        }

        fun report(done: Long, total: Long?) {
            lastProgressAt = System.currentTimeMillis()
            publish(Status(title, (waiting.get() - 1).coerceAtLeast(0), done, total))
        }
    }

    /** Se ainda há algo baixando ou na fila. */
    val isBusy: Boolean
        get() = waiting.get() > 0

    private fun publish(next: Status?) {
        status = next
        mainHandler.post {
            val current = status
            // Um pedido novo entrou logo depois de a fila esvaziar: o serviço continua.
            if (current == null && isBusy) return@post
            listener?.invoke(current)
        }
    }

    /** Copia com a contagem e a checagem do cancelar a cada bloco. */
    private fun pump(input: InputStream, output: OutputStream, progress: Progress): Long {
        val buffer = ByteArray(BUFFER)
        var copied = 0L
        while (true) {
            val read = input.read(buffer)
            if (read < 0) return copied
            output.write(buffer, 0, read)
            copied += read
            progress.add(read)
        }
    }

    private class Source(val url: String, val headers: Map<String, String>, val mime: String?, val inPieces: Boolean)

    private fun source(request: Request): Source {
        val videoId = request.videoId
        if (videoId != null) {
            val audio = KeyTubeExtractor.resolveAudio(videoId, session())
            if (audio.isLive) throw KeyTubeException(KeyTubeException.Reason.LIVE)
            return Source(audio.url, audio.headers, DownloadNames.youTubeMime(audio.url), inPieces = true)
        }
        val url = request.url ?: throw IOException("nothing to download")
        return Source(url, mapOf("User-Agent" to Http.USER_AGENT), request.mime, inPieces = false)
    }

    /**
     * Copia o áudio. O do YouTube vem em pedaços (`Range`), como o player pede: um pedido
     * só costuma ser freado. O resto vem de uma vez.
     */
    private fun copy(source: Source, output: OutputStream, progress: Progress) {
        if (!source.inPieces) {
            request(source, null).use { (connection, input) ->
                if (connection.responseCode !in 200..299) throw IOException("HTTP ${connection.responseCode}")
                progress.total = connection.contentLengthLong.takeIf { it > 0 }
                pump(input, output, progress)
            }
            return
        }
        var start = 0L
        var total: Long? = null
        while (total == null || start < total) {
            val end = start + PIECE - 1
            request(source, "bytes=$start-$end").use { (connection, input) ->
                when (connection.responseCode) {
                    206 -> {
                        total = DownloadNames.totalFromContentRange(connection.getHeaderField("Content-Range"))
                            ?: throw IOException("missing Content-Range")
                        progress.total = total
                        val copied = pump(input, output, progress)
                        if (copied <= 0) throw IOException("empty piece")
                        start += copied
                    }
                    in 200..299 -> {
                        // O servidor mandou tudo de uma vez.
                        progress.total = connection.contentLengthLong.takeIf { it > 0 }
                        pump(input, output, progress)
                        return
                    }
                    416 -> return
                    else -> throw IOException("HTTP ${connection.responseCode}")
                }
            }
        }
    }

    private class Open(val connection: HttpURLConnection, val input: InputStream) : AutoCloseable {
        operator fun component1() = connection
        operator fun component2() = input
        override fun close() {
            runCatching { input.close() }
            connection.disconnect()
        }
    }

    private fun request(source: Source, range: String?): Open {
        val connection = URL(source.url).openConnection() as HttpURLConnection
        connection.connectTimeout = TIMEOUT_MS
        connection.readTimeout = TIMEOUT_MS
        source.headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
        if (range != null) connection.setRequestProperty("Range", range)
        val code = connection.responseCode
        val input = (if (code >= 400) connection.errorStream else connection.inputStream) ?: java.io.ByteArrayInputStream(ByteArray(0))
        return Open(connection, input)
    }

    // --- Onde gravar -------------------------------------------------------------

    private interface Target {
        val where: String
        fun open(): OutputStream
        fun finish()
        fun discard()
    }

    private fun createTarget(name: String, mime: String): Target =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) mediaStoreTarget(name, mime) else fileTarget(name)

    /** Android 10 em diante: a pasta Music/KeyTune, pelo MediaStore, sem pedir permissão. */
    @RequiresApi(Build.VERSION_CODES.Q)
    private fun mediaStoreTarget(name: String, mime: String): Target {
        val resolver = context.contentResolver
        val audio = mime.startsWith("audio/")
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, "${if (audio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_DOWNLOADS}/$FOLDER")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val collection = if (audio) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        }
        val uri: Uri = resolver.insert(collection, values) ?: throw IllegalStateException("MediaStore refused $name")
        val folder = "${if (audio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_DOWNLOADS}/$FOLDER"
        return object : Target {
            override val where = folder
            override fun open(): OutputStream = resolver.openOutputStream(uri) ?: throw IllegalStateException("no stream for $uri")
            override fun finish() {
                resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            }
            override fun discard() {
                runCatching { resolver.delete(uri, null, null) }
            }
        }
    }

    private fun appFolder(): File =
        File(context.getExternalFilesDir(Environment.DIRECTORY_MUSIC) ?: context.filesDir, FOLDER)

    /** Android 8 e 9: a pasta do app, que não pede a permissão de gravar em todo o aparelho. */
    private fun fileTarget(name: String): Target {
        val folder = appFolder().apply { mkdirs() }
        var file = File(folder, name)
        var copy = 2
        while (file.exists()) {
            file = File(folder, "${name.substringBeforeLast('.')} ($copy).${name.substringAfterLast('.')}")
            copy++
        }
        val chosen = file
        return object : Target {
            override val where = folder.absolutePath
            override fun open(): OutputStream = FileOutputStream(chosen)
            override fun finish() {}
            override fun discard() {
                chosen.delete()
            }
        }
    }

    private fun say(text: String, kind: AnnounceKind = AnnounceKind.GENERAL) {
        mainHandler.post {
            val speaker = announcer
            if (speaker != null) speaker(text, kind) else Toast.makeText(context, text, Toast.LENGTH_LONG).show()
        }
    }

    companion object {
        private const val TAG = "KeyTuneDownloads"
        private const val FOLDER = "KeyTune"
        private const val PIECE = 4L * 1024 * 1024
        private const val BUFFER = 64 * 1024
        private const val TIMEOUT_MS = 30_000
        private const val PROGRESS_INTERVAL_MS = 1_000L

        /** O pedido de um item do player, quando dá para baixar; null para o resto. */
        fun requestOf(item: MediaItem): Request? {
            val metadata = item.mediaMetadata
            val title = MediaItems.label(metadata).ifEmpty { return null }
            val artist = metadata.artist?.toString().orEmpty()
            val location = item.requestMetadata.mediaUri?.toString() ?: item.mediaId
            YouTubeLinks.videoId(location)?.let { return Request(title, artist, videoId = it) }
            if (metadata.mediaType == MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE &&
                (location.startsWith("https://") || location.startsWith("http://"))
            ) {
                return Request(title, artist, url = location, mime = item.localConfiguration?.mimeType)
            }
            return null
        }
    }
}
