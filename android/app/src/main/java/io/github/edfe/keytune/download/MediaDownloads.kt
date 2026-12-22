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
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.net.YtDlpResolver
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch
import kotlinx.coroutines.supervisorScope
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
        /** Se o pedido já foi falado como começando agora, e não como esperando na fila. */
        internal val startSpoken: Boolean = false,
        /** true para links de páginas, em vez de um arquivo HTTP direto. */
        internal val resolvePage: Boolean = false,
        val videoAllowed: Boolean = videoId != null,
        val playlistPosition: DownloadFilename.PlaylistPosition? = null,
    ) {
        /** O que identifica a mídia: dois pedidos com a mesma chave baixam a mesma coisa. */
        val key: String? get() = videoId ?: url
    }

    /** Onde um pedido já está: baixando (com quanto já veio) ou esperando, com [ahead] pedidos antes dele. */
    sealed interface Position {
        /** [step] diz a etapa quando ela não é a de baixar (preparar, converter...). */
        data class Downloading(val title: String, val percent: Int?, val step: String? = null) : Position
        data class Waiting(val title: String, val ahead: Int) : Position
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    /** De onde vem cada arquivo e como ele é copiado. */
    private val transfer = DownloadTransfer(session)
    /** Onde cada arquivo é gravado. */
    private val targets = DownloadTargets(context)
    private val customHistory = CustomDownloadHistory(context)
    /** Os que falharam e ainda não foram baixados, para tentar de novo. */
    internal val failed = FailedDownloads(context.filesDir)
    private val list = DownloadList()
    /** Cada pedido desta rodada e a situação dele, para a tela de andamento. */
    internal val items: List<DownloadList.Item> get() = list.items
    /** As telas de andamento abertas; chamadas na linha principal quando algo muda. Só nela. */
    internal val itemsListeners = LinkedHashSet<() -> Unit>()
    private val itemsPosted = java.util.concurrent.atomic.AtomicBoolean(false)
    /** Por que o último falhou; só a fila lê e escreve. */
    private var lastReason = ""
    private val queue = Channel<Request>(Channel.UNLIMITED)
    private val waiting = AtomicInteger(0)
    private val mainHandler = Handler(Looper.getMainLooper())

    /** Quem fala na tela aberta; a tela põe ao aparecer e tira ao sair. Só na linha principal. */
    var announcer: ((String, AnnounceKind) -> Unit)? = null

    /** O que está baixando agora: o título, quantos esperam atrás dele, a etapa e quanto dela já foi (null sem saber). */
    data class Status(
        val title: String, val waiting: Int, val step: DownloadStep, val percent: Int? = null,
        /** O formato pedido numa conversão ("MP3"). */
        val format: String = "",
        /** Num "Baixar tudo", qual item é este e de quantos; 0 num download só. */
        val item: Int = 0, val items: Int = 0,
    )

    /** O download de agora, ou null com a fila vazia. */
    @Volatile
    var status: Status? = null
        private set

    /** Quem mostra o progresso (o [DownloadService]); chamado na linha principal, com null quando a fila esvazia. */
    var listener: ((Status?) -> Unit)? = null

    /** A barra de progresso da tela aberta; como [listener], na linha principal. */
    var screenListener: ((Status?) -> Unit)? = null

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
    private class Batch(val total: Int, val where: String) {
        val done = AtomicInteger(0)
        val failed = AtomicInteger(0)
        val left = AtomicInteger(total)
        @Volatile var reason = ""
        @Volatile var cancelled = false
        var fallbackAnnounced = false
        /** O item de agora, contando do 1. */
        val item: Int get() = (total - left.get() + 1).coerceIn(1, total)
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
                val outcome = when {
                    request.generation != generation -> Outcome.CANCELLED_ALL
                    cancelledAlone -> Outcome.CANCELLED
                    else -> {
                        mark(request, DownloadList.State.ACTIVE)
                        download(request, generation)
                    }
                }
                when (outcome) {
                    Outcome.DONE -> mark(request, DownloadList.State.DONE)
                    Outcome.FAILED -> mark(request, DownloadList.State.FAILED, lastReason)
                    Outcome.CANCELLED, Outcome.CANCELLED_ALL -> mark(request, DownloadList.State.CANCELLED)
                }
                finished(request, outcome)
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
        add(request.copy(startSpoken = ahead == 0), batch = 0)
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

    /**
     * Tenta de novo pedidos que falharam, cada um com a pasta, o número e as opções de antes.
     * Um só fala como um download avulso; vários, como um "Baixar tudo", com um resumo no fim.
     */
    fun retry(requests: List<Request>) {
        val fresh = requests.filter { positionOf(it) == null }.map { it.copy(startSpoken = false) }
        if (fresh.isEmpty()) return
        if (fresh.size == 1) {
            enqueue(fresh.single())
            return
        }
        val where = fresh.map { folderText(it.folder, it.options) }.distinct().joinToString(", ")
        val batch = nextBatch.incrementAndGet()
        batches[batch] = Batch(fresh.size, where)
        fresh.forEach { add(it, batch) }
        DownloadService.start(context)
        say(context.getString(R.string.download_all_started, fresh.size, where), AnnounceKind.PROGRESS)
    }

    private fun add(request: Request, batch: Long) {
        val queued = request.copy(generation = cancelGeneration.get(), id = nextId.incrementAndGet(), batch = batch)
        list.add(queued, idle = waiting.get() == 0)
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
            if (busy && now != null && now.key == key) {
                val shown = status?.takeIf { it.title == now.title }
                return if (shown == null || shown.step == DownloadStep.DOWNLOADING) Position.Downloading(now.title, shown?.percent)
                else Position.Downloading(now.title, null, shown.stepText(context))
            }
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
        list.items.firstOrNull { it.request.key == key }?.let { mark(it.request, DownloadList.State.CANCELLED) }
        say(context.getString(R.string.download_cancelled_one, title), AnnounceKind.CONFIRMATIONS)
    }

    private fun mark(request: Request, state: DownloadList.State, reason: String = "") {
        if (list.update(request.id, state, reason)) itemsChanged()
    }

    /** Mudanças seguidas viram uma atualização só: cancelar 500 itens não refaz a tela 500 vezes. */
    private fun itemsChanged() {
        if (itemsPosted.compareAndSet(false, true)) mainHandler.post {
            itemsPosted.set(false)
            itemsListeners.toList().forEach { it() }
        }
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
        list.cancelRest()
        itemsChanged()
        say(context.getString(R.string.download_cancelled_all), AnnounceKind.DOWNLOAD)
    }

    /** Baixa um pedido. Num lote, quem fala é o resumo do fim ([finished]); sozinho, fala aqui. */
    private suspend fun download(request: Request, generation: Long): Outcome {
        var target: DownloadTarget? = null
        var work: File? = null
        var triedResolver = false
        val alone = request.batch == 0L
        val progress = Progress(request.title, generation, DownloadMilestones(System.currentTimeMillis()))
        publish(Status(request.title, liveWaiting(), DownloadStep.PREPARING))
        sayStart(request)
        return try {
            ensureDownloading(generation)
            val folder = try {
                File.createTempFile("job-", ".tmp", context.cacheDir).also {
                    if (!it.delete() || !it.mkdir()) throw IOException("Could not create download workspace")
                }
            } catch (exc: Exception) {
                throw StorageFailure(exc)
            }
            work = folder
            fun stagePlan(plan: DownloadTransfer.Plan): StagedDownload {
                ensureDownloading(generation)
                val primary = stage(plan.primary, folder, "primary", progress)
                val audio = plan.companionAudio?.let {
                    sayStep(context.getString(R.string.download_step_audio))
                    stage(it, folder, "audio", Progress(request.title, generation, null, DownloadStep.DOWNLOADING_AUDIO))
                }
                return StagedDownload(plan, primary, audio)
            }
            suspend fun resolveAndStage(): StagedDownload {
                ensureDownloading(generation)
                triedResolver = true
                val plan = awaitDownload(generation) { transfer.resolvedPlan(context, request) }
                return stagePlan(plan)
            }
            // One attempt that falls to [next] on a failure [shouldRetryNativeDownload] allows,
            // first dropping whatever partial files it left behind (the next source may use a
            // different container).
            suspend fun stageOrFallBack(attempt: () -> DownloadTransfer.Plan, next: suspend () -> StagedDownload): StagedDownload = try {
                stagePlan(attempt())
            } catch (failure: Exception) {
                ensureDownloading(generation)
                if (request.videoId == null || failure is Cancelled || failure is StorageFailure ||
                    failure is CancellationException || failure.suppressed.any { it is StorageFailure } ||
                    !shouldRetryNativeDownload(failure)
                ) throw failure
                try {
                    val files = folder.listFiles() ?: throw IOException("Cannot list staging files")
                    if (files.any { !it.delete() }) throw IOException("Cannot remove a partial file")
                } catch (exc: Exception) {
                    throw StorageFailure(exc)
                }
                try {
                    next()
                } catch (last: IOException) {
                    // "Confirme que não é um robô" diz o que fazer; a falha seguinte, só que não deu.
                    val vague = last is YtDlpResolver.ResolverFailure && KeyTubeException.reasonOf(last) == null
                    throw if (vague && KeyTubeException.reasonOf(failure) == KeyTubeException.Reason.BOT_CHECK) failure else last
                }
            }
            val fastPlan = if (request.resolvePage) null else
                request.videoId?.let { transfer.fastPlan(it, request.options) }
            val (plan, primary, audio) = if (request.resolvePage) {
                resolveAndStage()
            } else if (fastPlan != null) {
                stageOrFallBack({ fastPlan }) { stageOrFallBack({ transfer.plan(request) }) { resolveAndStage() } }
            } else {
                stageOrFallBack({ transfer.plan(request) }) { resolveAndStage() }
            }
            if (plan.heightFallback) {
                val batch = batches[request.batch]
                if (alone || batch?.fallbackAnnounced == false) {
                    batch?.fallbackAnnounced = true
                    val message = plan.actualHeight?.let { context.getString(R.string.download_height_used, it) }
                        ?: context.getString(R.string.download_height_unavailable)
                    say(message, AnnounceKind.DOWNLOAD)
                }
            }
            val nativeExtension = plan.primary.extension?.lowercase()?.takeIf { it.matches(Regex("[a-z0-9]{1,8}")) }
            val output: File
            val extension: String
            val mime: String
            val audioSource = plan.companionAudio
            val options = request.options
            if (options.kind == DownloadKind.VIDEO && audioSource != null && audio != null) {
                extension = if (nativeExtension == "mp4" && audioSource.extension == "m4a") "mp4" else "mkv"
                output = File(folder, "finished.$extension")
                process(request, generation, DownloadStep.MERGING) { report -> MediaConversion.mergeDownload(primary, audio, output, report) }
                mime = if (extension == "mkv") "video/x-matroska" else "video/mp4"
            } else if (options.kind == DownloadKind.VIDEO) {
                extension = nativeExtension ?: throw IOException("Unknown video container")
                output = primary
                mime = plan.primary.mime?.takeIf { it.startsWith("video/") } ?: when (extension) {
                    "webm" -> "video/webm"
                    "mkv" -> "video/x-matroska"
                    "mov" -> "video/quicktime"
                    "ts" -> "video/mp2t"
                    "mp4", "m4v" -> "video/mp4"
                    else -> "application/octet-stream"
                }
            } else if (plan.primaryHasVideo) {
                // A progressive-only site can have one combined stream. Never save that as audio.
                val requestedExtension = options.audioQuality.extension
                // M4A de um áudio que já é AAC é só trocar de arquivo, sem recodificar.
                if (requestedExtension == null || (requestedExtension == "m4a" && MediaConversion.audioCodec(primary) == "aac")) {
                    output = process(request, generation, DownloadStep.EXTRACTING) { report -> MediaConversion.copyDownloadAudio(primary, folder, report) }
                    extension = output.extension
                } else {
                    extension = requestedExtension
                    output = File(folder, "finished.$extension")
                    val conversion = ConversionPlan.Options(
                        ConversionPlan.Mode.VIDEO_TO_AUDIO, extension, options.audioQuality.bitrateKbps, options.effectiveSampleRate,
                    )
                    process(request, generation, DownloadStep.CONVERTING, extension.uppercase()) { report -> MediaConversion.renderLocal(primary, output, conversion, report) }
                }
                mime = if (extension == "mka") "audio/x-matroska" else DownloadNames.mimeFor(extension)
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
                    process(request, generation, DownloadStep.CONVERTING, extension.uppercase()) { report -> MediaConversion.renderLocal(primary, output, conversion, report) }
                } else if (actual == "webm") {
                    // Android's media library refuses WebM as audio, under any name. The same
                    // track fits an Ogg/Opus file untouched, so only the container changes.
                    output = process(request, generation, DownloadStep.REPACKING) { report ->
                        MediaConversion.copyDownloadAudio(primary, folder, report)
                    }
                    extension = output.extension
                } else {
                    extension = actual ?: throw IOException("Unknown audio container")
                    output = primary
                }
                mime = plan.primary.mime?.substringBefore(';')?.trim()?.takeIf { output == primary && it.startsWith("audio/") }
                    ?: when (extension) {
                        "mka" -> "audio/x-matroska"
                        "m4b" -> "audio/mp4"
                        else -> DownloadNames.mimeFor(extension)
                    }
            }

            if (isCancelled(generation)) throw Cancelled()
            val title = plan.resolvedTitle ?: request.title
            val stem = DownloadFilename.stem(
                options.filenameTemplate, options.numberPlaylist, request.playlistPosition, request.artist, title,
            )
            val name = if (stem == null) DownloadNames.fileName(request.artist, title, extension) else "$stem.$extension"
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
            // Só diz que apagou o vídeo depois de apagar mesmo.
            val videoErased = plan.primaryHasVideo && options.kind == DownloadKind.AUDIO && folder.deleteRecursively()
            request.key?.let { failed.remove(setOf(it)) }
            if (alone) {
                Cues.play(context, Cue.DOWNLOAD_DONE)
                val done = context.getString(R.string.download_done, request.title, target?.where.orEmpty()) to AnnounceKind.DOWNLOAD
                val erased = context.getString(R.string.download_video_erased) to AnnounceKind.DOWNLOAD_STEPS
                sayTogether(if (videoErased) listOf(erased, done) else listOf(done))
            } else if (videoErased) {
                sayStep(context.getString(R.string.download_video_erased))
            }
            Outcome.DONE
        } catch (_: Cancelled) {
            target?.discard()
            if (cancelGeneration.get() != generation) Outcome.CANCELLED_ALL else Outcome.CANCELLED
        } catch (cancelled: CancellationException) {
            target?.discard()
            throw cancelled
        } catch (exc: Exception) {
            // Resolved media URLs may carry short-lived tokens; don't log those exception messages.
            if (triedResolver) Log.w(TAG, "Resolved download failed (${exc.javaClass.simpleName}: ${safeReason(exc)})")
            else Log.w(TAG, "Download failed", exc)
            target?.discard()
            val reason = when {
                KeyTubeException.reasonOf(exc) != null -> KeyTubeException.message(context, exc)
                exc is StorageFailure -> context.getString(R.string.download_error_storage)
                exc is UnsupportedDownloadStream -> context.getString(R.string.download_error_stream_unsupported)
                exc is ProcessingFailure -> context.getString(R.string.download_error_processing)
                exc is IOException -> context.getString(R.string.download_error_network)
                else -> context.getString(R.string.download_error_storage)
            }
            failed.record(request, reason)
            lastReason = reason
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

    /** The failure's message without any address: signed URLs work as passwords. */
    private fun safeReason(exc: Exception): String =
        exc.message.orEmpty().replace(Regex("""\S*(://|[?&=%])\S*"""), "[...]").take(120)

    private data class StagedDownload(val plan: DownloadTransfer.Plan, val primary: File, val audio: File?)

    private fun ensureDownloading(generation: Long) {
        if (isCancelled(generation)) throw Cancelled()
    }

    private suspend fun <T> awaitDownload(generation: Long, block: suspend () -> T): T = supervisorScope {
        val work = async { block() }
        while (!work.isCompleted) {
            if (isCancelled(generation)) {
                work.cancelAndJoin()
                throw Cancelled()
            }
            delay(125)
        }
        ensureDownloading(generation)
        work.await()
    }

    private fun stage(source: DownloadTransfer.Source, folder: File, prefix: String, progress: Progress): File {
        val suffix = source.extension?.takeIf { it.matches(Regex("[a-zA-Z0-9]{1,8}")) } ?: "bin"
        val file = File(folder, "$prefix.$suffix")
        progress.reset()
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

    private suspend fun <T> process(request: Request, generation: Long, step: DownloadStep, format: String = "", block: suspend ((Int?) -> Unit) -> T): T =
        try {
            val first = Status(request.title, liveWaiting(), step, format = format)
            publish(first)
            sayStep(first.stepText(context))
            coroutineScope {
                val conversion = async { block { percent -> publish(first.copy(waiting = liveWaiting(), percent = percent?.coerceIn(0, 100))) } }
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
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: LinkageError) {
            throw ProcessingFailure(failure)
        } catch (failure: Exception) {
            throw ProcessingFailure(failure)
        }

    /** Conta o que chegou e avisa o serviço, no máximo algumas vezes por segundo; para se cancelarem. */
    private inner class Progress(
        val title: String, val generation: Long, val milestones: DownloadMilestones?,
        val step: DownloadStep = DownloadStep.DOWNLOADING,
    ) : TransferProgress {
        var done = 0L
        /** A porcentagem de um áudio que vem em pedaços; vale no lugar da dos bytes. */
        private var partsPercent: Int? = null
        override var total: Long? = null

        override fun add(bytes: Int) {
            done += bytes
            if (isCancelled(generation)) throw Cancelled()
            val now = System.currentTimeMillis()
            if (now - lastProgressAt >= PROGRESS_INTERVAL_MS) report()
        }

        override fun parts(done: Int, total: Int) {
            partsPercent = if (total > 0) done * 100 / total else null
        }

        fun reset() {
            done = 0
            total = null
            partsPercent = null
            report()
        }

        fun report() {
            val now = System.currentTimeMillis()
            lastProgressAt = now
            val percent = partsPercent ?: total?.takeIf { it > 0 }?.let { ((done * 100) / it).toInt().coerceIn(0, 100) }
            publish(Status(title, liveWaiting(), step, percent))
            percent?.let { milestones?.next(it, now) }?.let {
                sayStep(context.getString(R.string.download_step_percent, context.getString(R.string.download_step_downloading), it))
            }
        }
    }

    /** Se ainda há algo baixando ou na fila. */
    val isBusy: Boolean
        get() = waiting.get() > 0

    private fun publish(next: Status?) {
        val batch = current?.let { batches[it.batch] }
        status = if (next != null && batch != null) next.copy(item = batch.item, items = batch.total) else next
        mainHandler.post {
            val current = status
            // Um pedido novo entrou logo depois de a fila esvaziar: o serviço continua.
            if (current == null && isBusy) return@post
            listener?.invoke(current)
            screenListener?.invoke(current)
            itemsChanged()
        }
    }

    /**
     * O começo de um pedido que esperava na fila. O que começou na hora já foi falado ao entrar
     * ([enqueue]). Num "Baixar tudo", cada item diz qual é e de quantos.
     */
    private fun sayStart(request: Request) {
        val batch = batches[request.batch]
        if (batch != null) {
            sayStep(context.getString(R.string.download_step_item, batch.item, batch.total, request.title))
        } else if (!request.startSpoken) {
            sayStep(context.getString(R.string.download_started, request.title))
        }
    }

    /** Uma etapa do download. Sem tela aberta não fala nada: a notificação já mostra a etapa. */
    private fun sayStep(text: String) {
        mainHandler.post { announcer?.invoke(text, AnnounceKind.DOWNLOAD_STEPS) }
    }

    /** Avisos falados numa frase só, cada um com a sua categoria; sem tela, só o último, num aviso. */
    private fun sayTogether(parts: List<Pair<String, AnnounceKind>>) {
        mainHandler.post {
            val speaker = announcer
            if (speaker != null) parts.forEach { (text, kind) -> speaker(text, kind) }
            else Toast.makeText(context, parts.last().first, Toast.LENGTH_LONG).show()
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
            MediaItems.externalWebUrl(item)?.let { url ->
                val mime = MediaItems.mimeTypeOf(item)
                val resolve = MediaItems.isExternalWebPage(item)
                val extension = MediaTypes.extensionOf(url.substringBefore('?').substringBefore('#').substringAfterLast('/'))
                return Request(title, artist, url = url, mime = mime, resolvePage = resolve,
                    videoAllowed = resolve || mime?.startsWith("video/") == true || extension in MediaTypes.VIDEO_EXTENSIONS)
            }
            if (metadata.mediaType == MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE &&
                (location.startsWith("https://") || location.startsWith("http://"))
            ) {
                return Request(title, artist, url = location, mime = item.localConfiguration?.mimeType)
            }
            return null
        }
    }
}
