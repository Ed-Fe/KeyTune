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
import java.util.concurrent.ConcurrentHashMap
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
    /**
     * O que baixar: um vídeo do YouTube ([videoId]) ou um endereço direto ([url]). [folder] é
     * a subpasta de um "Baixar tudo", com o nome da lista; sem ela, vai para a pasta de sempre.
     */
    data class Request(
        val title: String,
        val artist: String,
        val videoId: String? = null,
        val url: String? = null,
        val mime: String? = null,
        val folder: String? = null,
        /** De qual rodada da fila o pedido é; um "Cancelar" depois dele o tira da fila. */
        internal val generation: Long = 0,
        /** O número do pedido na fila, para cancelar só ele. */
        internal val id: Long = 0,
        /** O "Baixar tudo" de que o pedido faz parte (0: um pedido só). */
        internal val batch: Long = 0,
    ) {
        /** O que identifica a mídia: dois pedidos com a mesma chave baixam a mesma coisa. */
        val key: String? get() = videoId ?: url
    }

    /** Onde um pedido já está: baixando (com quanto já veio) ou esperando, com [ahead] pedidos antes dele. */
    sealed interface Position {
        data class Downloading(val title: String, val percent: Int?) : Position
        data class Waiting(val title: String, val ahead: Int) : Position
    }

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

    // O que está na fila, para não baixar a mesma coisa duas vezes e para cancelar um só.
    private val lock = Any()
    /** Os pedidos que esperam, na ordem. Só com [lock]. */
    private val pending = ArrayList<Request>()
    /** Os que esperam e foram cancelados um a um; saem quando chega a vez deles. Só com [lock]. */
    private val cancelledIds = HashSet<Long>()
    /** O que está baixando agora, e se foi cancelado sozinho. Só com [lock] para escrever. */
    @Volatile
    private var current: Request? = null
    @Volatile
    private var currentCancelled = false
    private val nextId = AtomicLong(0)

    /** Um "Baixar tudo": no fim, um aviso só com quantos deram certo, como no Windows. */
    private class Batch(total: Int, val where: String) {
        val done = AtomicInteger(0)
        val failed = AtomicInteger(0)
        val left = AtomicInteger(total)
        @Volatile var reason = ""
        @Volatile var cancelled = false
    }

    private val batches = ConcurrentHashMap<Long, Batch>()
    private val nextBatch = AtomicLong(0)

    private enum class Outcome { DONE, FAILED, CANCELLED, CANCELLED_ALL }

    private class Cancelled : IOException("cancelled")

    init {
        scope.launch {
            for (request in queue) {
                val generation = cancelGeneration.get()
                val cancelledAlone = synchronized(lock) {
                    pending.remove(request)
                    val alone = cancelledIds.remove(request.id)
                    current = if (request.generation == generation && !alone) request else null
                    currentCancelled = false
                    alone
                }
                when {
                    request.generation != generation -> finished(request, Outcome.CANCELLED_ALL)
                    cancelledAlone -> finished(request, Outcome.CANCELLED)
                    else -> finished(request, download(request, generation))
                }
                synchronized(lock) {
                    current = null
                    currentCancelled = false
                }
                if (waiting.decrementAndGet() == 0) publish(null)
            }
        }
    }

    fun enqueue(request: Request) {
        val ahead = waiting.get()
        add(request, batch = 0)
        DownloadService.start(context)
        say(
            if (ahead == 0) context.getString(R.string.download_started, request.title)
            else context.getString(R.string.download_queued, request.title, ahead),
        )
    }

    /**
     * O "Baixar tudo" de uma lista: põe na fila os pedidos que ainda não estão nela, na
     * subpasta com o nome da lista ([listName]), e fala uma vez quantos entraram. No fim, um
     * aviso só resume o lote. Devolve quantos entraram.
     */
    fun enqueueAll(requests: List<Request>, listName: String): Int {
        val folder = DownloadNames.folderName(listName)
        val distinct = requests.distinctBy { it.key }
        val fresh = distinct.filter { positionOf(it) == null }
        val skipped = distinct.size - fresh.size
        val where = folderText(folder)
        if (fresh.isNotEmpty()) {
            val batch = nextBatch.incrementAndGet()
            batches[batch] = Batch(fresh.size, where)
            fresh.forEach { add(it.copy(folder = folder), batch) }
            DownloadService.start(context)
        }
        val parts = buildList {
            if (fresh.isNotEmpty()) add(context.getString(R.string.download_all_started, fresh.size, where))
            if (skipped > 0) add(context.getString(R.string.download_all_skipped, skipped))
        }
        say(parts.joinToString(" "), AnnounceKind.PROGRESS)
        return fresh.size
    }

    private fun add(request: Request, batch: Long) {
        val queued = request.copy(generation = cancelGeneration.get(), id = nextId.incrementAndGet(), batch = batch)
        synchronized(lock) { pending += queued }
        waiting.incrementAndGet()
        queue.trySend(queued)
    }

    /** Onde os arquivos ficam, para falar no fim. */
    val folderText: String
        get() = folderText(null)

    /** A pasta de um pedido, com a subpasta de um "Baixar tudo" quando há. */
    fun folderText(folder: String?): String {
        val base = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) "${Environment.DIRECTORY_MUSIC}/$FOLDER" else appFolder().absolutePath
        return if (folder == null) base else "$base/$folder"
    }

    /**
     * Se a mesma mídia já está baixando ou esperando na fila: é o que o Windows faz quando se
     * pede o download de novo, diz o andamento e oferece cancelar. Null quando não está.
     */
    fun positionOf(request: Request): Position? {
        val key = request.key ?: return null
        val generation = cancelGeneration.get()
        synchronized(lock) {
            val now = current
            val busy = now != null && !currentCancelled && now.generation == generation
            if (busy && now != null && now.key == key) return Position.Downloading(now.title, percent(now.title))
            val live = pending.filter { it.generation == generation && it.id !in cancelledIds }
            val index = live.indexOfFirst { it.key == key }
            if (index >= 0) return Position.Waiting(live[index].title, index + (if (busy) 1 else 0))
        }
        return null
    }

    /** Cancela só esta mídia, baixando ou na fila; os outros downloads seguem. */
    fun cancel(request: Request) {
        val key = request.key ?: return
        val generation = cancelGeneration.get()
        val title = synchronized(lock) {
            val now = current
            if (now != null && !currentCancelled && now.generation == generation && now.key == key) {
                currentCancelled = true
                now.title
            } else {
                pending.firstOrNull { it.generation == generation && it.id !in cancelledIds && it.key == key }?.let {
                    cancelledIds += it.id
                    it.title
                }
            }
        } ?: return
        say(context.getString(R.string.download_cancelled_one, title), AnnounceKind.CONFIRMATIONS)
    }

    /** Quanto do download de agora já veio; null sem saber o tamanho ou antes de ele começar. */
    private fun percent(title: String): Int? {
        val now = status?.takeIf { it.title == title } ?: return null
        val total = now.totalBytes?.takeIf { it > 0 } ?: return null
        return ((now.doneBytes * 100) / total).toInt().coerceIn(0, 100)
    }

    /** Quantos esperam atrás do de agora, sem os cancelados. */
    private fun liveWaiting(): Int {
        val generation = cancelGeneration.get()
        return synchronized(lock) { pending.count { it.generation == generation && it.id !in cancelledIds } }
    }

    private fun isCancelled(generation: Long): Boolean = cancelGeneration.get() != generation || currentCancelled

    /** Conta o fim de um pedido no lote dele; o último fala o resumo, como no Windows. */
    private fun finished(request: Request, outcome: Outcome) {
        val batch = batches[request.batch] ?: return
        when (outcome) {
            Outcome.DONE -> batch.done.incrementAndGet()
            Outcome.FAILED -> batch.failed.incrementAndGet()
            Outcome.CANCELLED_ALL -> batch.cancelled = true
            Outcome.CANCELLED -> Unit
        }
        if (batch.left.decrementAndGet() > 0) return
        batches.remove(request.batch)
        if (batch.cancelled) return
        val done = batch.done.get()
        val failed = batch.failed.get()
        when {
            done == 0 && failed > 0 -> say(context.getString(R.string.download_batch_failed, failed, batch.reason), AnnounceKind.ERRORS)
            failed > 0 -> {
                Cues.play(context, Cue.DOWNLOAD_DONE)
                say(context.getString(R.string.download_batch_partial, done, done + failed, batch.where, failed), AnnounceKind.DOWNLOAD)
            }
            done > 0 -> {
                Cues.play(context, Cue.DOWNLOAD_DONE)
                say(context.getString(R.string.download_batch_done, done, batch.where), AnnounceKind.DOWNLOAD)
            }
        }
    }

    /** Cancela o download em andamento e os que esperam na fila, como o Cancelar do Windows. */
    fun cancelAll() {
        if (waiting.get() == 0) return
        cancelGeneration.incrementAndGet()
        say(context.getString(R.string.download_cancelled_all), AnnounceKind.DOWNLOAD)
    }

    /** Baixa um pedido. Num lote, quem fala é o resumo do fim ([finished]); sozinho, fala aqui. */
    private fun download(request: Request, generation: Long): Outcome {
        var target: Target? = null
        val progress = Progress(request.title, generation)
        val alone = request.batch == 0L
        progress.report(0, null)
        return try {
            val source = source(request)
            // Cancelado enquanto o endereço era buscado: nem cria o arquivo.
            if (isCancelled(generation)) throw Cancelled()
            val extension = DownloadNames.extensionFor(source.mime, source.url)
            val name = DownloadNames.fileName(request.artist, request.title, extension)
            target = createTarget(name, DownloadNames.mimeFor(extension), request.folder)
            target.open().use { output -> copy(source, output, progress) }
            target.finish()
            if (alone) {
                Cues.play(context, Cue.DOWNLOAD_DONE)
                say(context.getString(R.string.download_done, request.title, target.where), AnnounceKind.DOWNLOAD)
            }
            Outcome.DONE
        } catch (_: Cancelled) {
            target?.discard()
            if (cancelGeneration.get() != generation) Outcome.CANCELLED_ALL else Outcome.CANCELLED
        } catch (exc: Exception) {
            Log.w(TAG, "Download failed", exc)
            target?.discard()
            val reason = when {
                KeyTubeException.reasonOf(exc) != null -> KeyTubeException.message(context, exc)
                exc is IOException -> context.getString(R.string.download_error_network)
                else -> context.getString(R.string.download_error_storage)
            }
            if (alone) say(context.getString(R.string.download_failed, request.title, reason), AnnounceKind.ERRORS)
            else batches[request.batch]?.reason = reason
            Outcome.FAILED
        }
    }

    /** Conta o que chegou e avisa o serviço, no máximo algumas vezes por segundo; para se cancelarem. */
    private inner class Progress(val title: String, val generation: Long) {
        var done = 0L
        var total: Long? = null

        fun add(bytes: Int) {
            done += bytes
            if (isCancelled(generation)) throw Cancelled()
            val now = System.currentTimeMillis()
            if (now - lastProgressAt >= PROGRESS_INTERVAL_MS) report(done, total)
        }

        fun report(done: Long, total: Long?) {
            lastProgressAt = System.currentTimeMillis()
            publish(Status(title, liveWaiting(), done, total))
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

    private fun createTarget(name: String, mime: String, subfolder: String?): Target =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) mediaStoreTarget(name, mime, subfolder) else fileTarget(name, subfolder)

    /**
     * Android 10 em diante: a pasta Music/KeyTune, pelo MediaStore, sem pedir permissão; um
     * "Baixar tudo" vai numa subpasta dela com o nome da lista.
     */
    @RequiresApi(Build.VERSION_CODES.Q)
    private fun mediaStoreTarget(name: String, mime: String, subfolder: String?): Target {
        val resolver = context.contentResolver
        val audio = mime.startsWith("audio/")
        val folder = "${if (audio) Environment.DIRECTORY_MUSIC else Environment.DIRECTORY_DOWNLOADS}/$FOLDER" +
            (subfolder?.let { "/$it" } ?: "")
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, folder)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val collection = if (audio) {
            MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        }
        val uri: Uri = resolver.insert(collection, values) ?: throw IllegalStateException("MediaStore refused $name")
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
    private fun fileTarget(name: String, subfolder: String?): Target {
        val folder = (if (subfolder == null) appFolder() else File(appFolder(), subfolder)).apply { mkdirs() }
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
