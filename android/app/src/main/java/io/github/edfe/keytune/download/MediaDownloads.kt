package io.github.edfe.keytune.download

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.widget.Toast
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.convert.MediaConversion
import io.github.edfe.keytune.core.ConversionPlan
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import java.io.File
import java.io.FilterOutputStream
import java.io.IOException
import java.io.OutputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * Baixar a mídia, como o `Ctrl+Shift+B` do Windows: músicas e vídeos do KeyTube (só o
 * áudio ou vídeo) e episódios de podcast. Cada pedido leva suas opções e a pasta,
 * sem mudar o seletor da Biblioteca. A fila baixa um por vez.
 *
 * O começo, o fim e os erros são falados pela tela aberta ([announcer]); sem tela, num aviso.
 * Enquanto a fila anda, o [DownloadService] fica em primeiro plano, para o download seguir
 * com o app fechado, e mostra o progresso numa notificação com o botão de cancelar.
 */
class MediaDownloads(private val context: Context, session: () -> String?) {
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
        val options: DownloadOptions = DownloadOptions(),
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
    /** De onde vem cada arquivo e como ele é copiado. */
    private val transfer = DownloadTransfer(session)
    /** Onde cada arquivo é gravado. */
    private val targets = DownloadTargets(context)
    private val customHistory = CustomDownloadHistory(context)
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
        var fallbackAnnounced = false
    }

    private val batches = ConcurrentHashMap<Long, Batch>()
    private val nextBatch = AtomicLong(0)

    private enum class Outcome { DONE, FAILED, CANCELLED, CANCELLED_ALL }

    private class Cancelled : IOException("cancelled")
    private class StorageFailure(cause: Exception) : IOException(cause)
    private class ProcessingFailure(cause: Throwable) : IOException(cause)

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
    fun enqueueAll(requests: List<Request>, listName: String, options: DownloadOptions = DownloadOptions()): Int {
        val folder = DownloadNames.folderName(listName)
        val distinct = requests.distinctBy { it.key }
        val fresh = distinct.filter { positionOf(it) == null }
        val skipped = distinct.size - fresh.size
        val where = folderText(folder, options)
        if (fresh.isNotEmpty()) {
            val batch = nextBatch.incrementAndGet()
            batches[batch] = Batch(fresh.size, where)
            fresh.forEach { add(it.copy(folder = folder, options = options), batch) }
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
    fun folderText(folder: String?, options: DownloadOptions = DownloadOptions()): String =
        targets.folderText(folder, options)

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
            done == 0 && failed > 0 -> {
                // Nenhum deu certo: o som de falha, como no Windows.
                Cues.play(context, Cue.FAILURE)
                say(context.getString(R.string.download_batch_failed, failed, batch.reason), AnnounceKind.ERRORS)
            }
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
    private suspend fun download(request: Request, generation: Long): Outcome {
        var target: DownloadTarget? = null
        var work: File? = null
        val progress = Progress(request.title, generation)
        val alone = request.batch == 0L
        progress.report(0, null)
        return try {
            val plan = transfer.plan(request)
            if (isCancelled(generation)) throw Cancelled()
            if (plan.heightFallback) {
                val batch = batches[request.batch]
                if (alone || batch?.fallbackAnnounced == false) {
                    batch?.fallbackAnnounced = true
                    val message = plan.actualHeight?.let { context.getString(R.string.download_height_used, it) }
                        ?: context.getString(R.string.download_height_unavailable)
                    say(message, AnnounceKind.DOWNLOAD)
                }
            }

            val folder = try {
                File.createTempFile("job-", ".tmp", context.cacheDir).also {
                    if (!it.delete() || !it.mkdir()) throw IOException("Could not create download workspace")
                }
            } catch (exc: Exception) {
                throw StorageFailure(exc)
            }
            work = folder
            val primary = stage(plan.primary, folder, "primary", progress)
            val nativeExtension = plan.primary.extension?.lowercase()?.takeIf { it.matches(Regex("[a-z0-9]{1,8}")) }
            val output: File
            val extension: String
            val mime: String
            val audioSource = plan.companionAudio
            val options = request.options
            if (options.kind == DownloadKind.VIDEO && audioSource != null) {
                val audio = stage(audioSource, folder, "audio", Progress(request.title, generation))
                extension = if (nativeExtension == "mp4" && audioSource.extension == "m4a") "mp4" else "mkv"
                output = File(folder, "finished.$extension")
                process(request, generation) { report -> MediaConversion.mergeDownload(primary, audio, output, report) }
                mime = if (extension == "mkv") "video/x-matroska" else "video/mp4"
            } else if (options.kind == DownloadKind.VIDEO) {
                extension = nativeExtension ?: throw IOException("Unknown video container")
                output = primary
                mime = plan.primary.mime?.takeIf { it.startsWith("video/") } ?: when (extension) {
                    "webm" -> "video/webm"
                    "mkv" -> "video/x-matroska"
                    else -> "video/mp4"
                }
            } else {
                val requestedExtension = options.audioQuality.extension
                val actual = nativeExtension ?: try {
                    MediaConversion.detectAudioExtension(primary)
                } catch (exc: Exception) {
                    // Um arquivo com extensão pedida pode ser convertido pelo FFprobe mesmo sem sabermos
                    // o formato de origem. Em Original, nunca gravamos com uma extensão inventada.
                    if (requestedExtension == null) throw ProcessingFailure(exc)
                    null
                }
                if (requestedExtension != null && !(requestedExtension == "m4a" && actual == "m4a")) {
                    extension = requestedExtension
                    output = File(folder, "finished.$extension")
                    val conversion = ConversionPlan.Options(
                        ConversionPlan.Mode.AUDIO_TO_AUDIO, extension, options.audioQuality.bitrateKbps, options.effectiveSampleRate,
                    )
                    process(request, generation) { report -> MediaConversion.renderLocal(primary, output, conversion, report) }
                } else {
                    extension = actual ?: throw IOException("Unknown audio container")
                    output = primary
                }
                mime = DownloadNames.mimeFor(extension)
            }

            if (isCancelled(generation)) throw Cancelled()
            val name = DownloadNames.fileName(request.artist, request.title, extension)
            try {
                val destination = targets.create(name, mime, request.folder, options)
                target = destination
                output.inputStream().use { input ->
                    destination.open().use { sink ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            if (isCancelled(generation)) throw Cancelled()
                            val count = input.read(buffer)
                            if (count < 0) break
                            sink.write(buffer, 0, count)
                        }
                    }
                }
                if (isCancelled(generation)) throw Cancelled()
                destination.finish()
                destination.documentUri?.let { uri -> runCatching { customHistory.record(uri, destination.where) } }
            } catch (cancelled: Cancelled) {
                throw cancelled
            } catch (exc: Exception) {
                throw StorageFailure(exc)
            }
            if (alone) {
                Cues.play(context, Cue.DOWNLOAD_DONE)
                say(context.getString(R.string.download_done, request.title, target?.where.orEmpty()), AnnounceKind.DOWNLOAD)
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
                exc is StorageFailure -> context.getString(R.string.download_error_storage)
                exc is ProcessingFailure -> context.getString(R.string.download_error_processing)
                exc is IOException -> context.getString(R.string.download_error_network)
                else -> context.getString(R.string.download_error_storage)
            }
            if (alone) {
                Cues.play(context, Cue.FAILURE)
                say(context.getString(R.string.download_failed, request.title, reason), AnnounceKind.ERRORS)
            } else {
                batches[request.batch]?.reason = reason
            }
            Outcome.FAILED
        } finally {
            work?.deleteRecursively()
        }
    }

    private fun stage(source: DownloadTransfer.Source, folder: File, prefix: String, progress: Progress): File {
        val suffix = source.extension?.takeIf { it.matches(Regex("[a-zA-Z0-9]{1,8}")) } ?: "bin"
        val file = File(folder, "$prefix.$suffix")
        progress.report(0, null)
        val output = try { file.outputStream() } catch (exc: IOException) { throw StorageFailure(exc) }
        StorageOutput(output).use { transfer.copy(source, it, progress) }
        return file
    }

    private class StorageOutput(output: OutputStream) : FilterOutputStream(output) {
        override fun write(value: Int) = writing { out.write(value) }
        override fun write(bytes: ByteArray, offset: Int, length: Int) = writing { out.write(bytes, offset, length) }
        override fun close() = writing { super.close() }

        private inline fun writing(action: () -> Unit) {
            try { action() } catch (exc: IOException) { throw StorageFailure(exc) }
        }
    }

    private suspend fun process(request: Request, generation: Long, block: suspend ((Int?) -> Unit) -> Unit) {
        try {
            coroutineScope {
                val conversion = async { block { percent -> publish(Status(request.title, liveWaiting(), (percent ?: 0).toLong(), if (percent == null) null else 100)) } }
                publish(Status(request.title, liveWaiting(), 0, null))
                while (!conversion.isCompleted) {
                    if (isCancelled(generation)) {
                        conversion.cancelAndJoin()
                        throw Cancelled()
                    }
                    delay(125)
                }
                conversion.await()
            }
        } catch (cancelled: Cancelled) {
            throw cancelled
        } catch (cancelled: kotlinx.coroutines.CancellationException) {
            throw cancelled
        } catch (failure: LinkageError) {
            throw ProcessingFailure(failure)
        } catch (failure: Exception) {
            throw ProcessingFailure(failure)
        }
    }

    /** Conta o que chegou e avisa o serviço, no máximo algumas vezes por segundo; para se cancelarem. */
    private inner class Progress(val title: String, val generation: Long) : TransferProgress {
        var done = 0L
        override var total: Long? = null

        override fun add(bytes: Int) {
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

    private fun say(text: String, kind: AnnounceKind = AnnounceKind.GENERAL) {
        mainHandler.post {
            val speaker = announcer
            if (speaker != null) speaker(text, kind) else Toast.makeText(context, text, Toast.LENGTH_LONG).show()
        }
    }

    companion object {
        private const val TAG = "KeyTuneDownloads"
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
