package io.github.edfe.keytune.playback

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.SoundPool
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Handler
import android.provider.OpenableColumns
import android.util.Log
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AutoDj
import io.github.edfe.keytune.core.AutoDjAnalysis
import io.github.edfe.keytune.core.AutoDjAnalyzer
import io.github.edfe.keytune.core.AutoDjCandidate
import io.github.edfe.keytune.core.AutoDjPlanner
import io.github.edfe.keytune.core.EffectiveAutoDj
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.MonoResampler
import io.github.edfe.keytune.core.PlaylistAutoDj
import io.github.edfe.keytune.core.TransitionPlan
import io.github.edfe.keytune.data.PlaylistStore
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeLinks
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteOrder
import java.security.MessageDigest
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

/** A transição que o AutoDJ preparou da faixa atual para a seguinte. */
internal data class AutoDjTransition(
    val outgoingId: String,
    val incomingId: String,
    val plan: TransitionPlan,
    val profile: String,
    val sounds: Boolean,
    /** O andamento das duas faixas, para a tela da sessão AutoDJ dizer. */
    val outgoingBpm: Double = 0.0,
    val incomingBpm: Double = 0.0,
)

/** O que o AutoDJ está fazendo com a próxima transição, para a tela da sessão AutoDJ. */
internal enum class AutoDjActivity { IDLE, PAUSED, ANALYZING, READY, NO_MATCH }

/**
 * O AutoDJ no player, como no KeyTune para Windows: com ele ligado (nas Preferências ou na
 * playlist que está tocando), analisa a faixa atual e até [AutoDj.CANDIDATES] seguintes,
 * escolhe a que combina melhor, a põe como próxima na fila e prepara a transição no
 * compasso, que o [Crossfader] faz.
 *
 * Com a ordem aleatória, a próxima é a que o aleatório escolheu: só a transição é preparada,
 * como na fila própria do Windows. Repetir uma faixa desliga o AutoDJ.
 */
internal class AutoDjEngine(
    private val context: Context,
    private val player: Player,
    private val handler: Handler,
    private val settings: Settings,
    private val playlists: PlaylistStore,
) {
    private val executor: ExecutorService = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "KeyTune-AutoDJ").apply { priority = Thread.MIN_PRIORITY }
    }
    private val generation = AtomicInteger()
    private val cache = AutoDjCache(File(context.filesDir, "autodj"))
    private val planner = AutoDjPlanner()
    private var sounds: TransitionSounds? = null

    /** A transição pronta, ou `null` enquanto analisa ou sem AutoDJ. */
    @Volatile
    var transition: AutoDjTransition? = null
        private set

    /** O que ele está fazendo agora; muda só na linha principal, e avisa [onChanged]. */
    var activity = AutoDjActivity.IDLE
        private set

    /** Chamado na linha principal quando [activity] ou [transition] mudam. */
    var onChanged: (() -> Unit)? = null

    /** Numa sessão AutoDJ ("Tocar com AutoDJ"), ele vale mesmo desligado nas Preferências. */
    var forceEnabled = false

    /** A preparação da sessão pausada: as próximas trocas não são analisadas. */
    var preparationPaused = false

    /** As faixas que já têm análise (nesta vez ou no cache), para a tela da sessão marcar. */
    private val analyzedIds: MutableSet<String> = java.util.concurrent.ConcurrentHashMap.newKeySet()

    fun isAnalyzed(mediaId: String): Boolean = mediaId in analyzedIds

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) = refresh()

        override fun onRepeatModeChanged(repeatMode: Int) = refresh()

        override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) = refresh()

        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            if (reason != Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) return
            // A fila mudou por fora: a próxima de antes pode não ser mais a próxima.
            val planned = transition?.incomingId
            if (planned == null || nextItem()?.mediaId != planned) refresh()
        }
    }

    init {
        player.addListener(listener)
    }

    /** O AutoDJ e o crossfade que valem para a faixa atual, com os da playlist dela. */
    fun effective(item: MediaItem? = player.currentMediaItem): EffectiveAutoDj {
        val id = item?.let(MediaItems::playlistId)
        // O arquivo da playlist é lido uma vez; [refresh] esquece o que foi lido.
        val own = id?.let { playlistSettings.getOrPut(it) { playlists.get(it)?.let { list -> PlaylistAutoDj.fromDirectives(list.directives) } ?: PlaylistAutoDj() } }
        val resolved = EffectiveAutoDj.resolve(settings.autoDj, own)
        return if (forceEnabled) resolved.copy(enabled = true) else resolved
    }

    private val playlistSettings = mutableMapOf<String, PlaylistAutoDj>()

    /** A transição preparada de [current] para [next], se for a deles. */
    fun transitionFor(current: MediaItem?, next: MediaItem?): AutoDjTransition? {
        val ready = transition ?: return null
        if (current == null || next == null || ready.outgoingId != current.mediaId || ready.incomingId != next.mediaId) return null
        return ready
    }

    fun playSound(profile: String) {
        val pool = sounds ?: TransitionSounds(context).also { sounds = it }
        pool.play(profile)
    }

    /** Começa de novo: as Preferências, a playlist ou a fila mudaram. */
    fun refresh() {
        val token = generation.incrementAndGet()
        transition = null
        playlistSettings.clear()
        setActivity(AutoDjActivity.IDLE)
        val current = player.currentMediaItem ?: return
        val options = effective(current)
        if (!options.enabled || player.repeatMode == Player.REPEAT_MODE_ONE || !isAnalyzable(current)) return
        if (preparationPaused) {
            setActivity(AutoDjActivity.PAUSED)
            return
        }
        val indexes = candidateIndexes()
        val candidates = indexes.map { player.getMediaItemAt(it) }
            .filter { it.mediaId != current.mediaId && isAnalyzable(it) }
            .distinctBy { it.mediaId }
            .take(AutoDj.CANDIDATES)
        if (candidates.isEmpty()) return
        val recent = recentArtists()
        val beats = options.beats
        val profile = options.profile
        val sounds = options.transitionSounds
        setActivity(AutoDjActivity.ANALYZING)
        executor.execute {
            if (generation.get() != token) return@execute
            val outgoing = analysis(current, token)
            if (outgoing == null) {
                noMatch(token)
                return@execute
            }
            val analyzed = candidates.mapIndexedNotNull { order, item ->
                if (generation.get() != token) return@execute
                analysis(item, token)?.let { AutoDjCandidate(item.mediaId, artistOf(item), it, order) }
            }
            val chosen = planner.chooseNext(outgoing, analyzed, recent, beats, profile)
            if (chosen == null) {
                noMatch(token)
                return@execute
            }
            val bpms = outgoing.bpm to chosen.candidate.analysis.bpm
            handler.post { apply(token, current.mediaId, chosen.candidate.id, chosen.plan, profile, sounds, bpms) }
        }
    }

    private fun noMatch(token: Int) {
        handler.post { if (generation.get() == token) setActivity(AutoDjActivity.NO_MATCH) }
    }

    private fun setActivity(value: AutoDjActivity) {
        activity = value
        onChanged?.invoke()
    }

    fun release() {
        generation.incrementAndGet()
        player.removeListener(listener)
        executor.shutdownNow()
        sounds?.release()
        sounds = null
    }

    private fun apply(
        token: Int,
        currentId: String,
        chosenId: String,
        plan: TransitionPlan,
        profile: String,
        sounds: Boolean,
        bpms: Pair<Double, Double>,
    ) {
        if (generation.get() != token || player.currentMediaItem?.mediaId != currentId) return
        val ready = AutoDjTransition(currentId, chosenId, plan, profile, sounds, bpms.first, bpms.second)
        val currentIndex = player.currentMediaItemIndex
        if (!player.shuffleModeEnabled) {
            // A escolhida passa a ser a próxima da fila, como no Windows.
            val from = (currentIndex + 1 until player.mediaItemCount).firstOrNull { player.getMediaItemAt(it).mediaId == chosenId }
                ?: (0 until currentIndex).firstOrNull { player.getMediaItemAt(it).mediaId == chosenId }
            if (from != null && from != currentIndex + 1) {
                val to = if (from < currentIndex) currentIndex else currentIndex + 1
                transition = ready
                player.moveMediaItem(from, to)
            }
        }
        if (generation.get() != token) return
        if (nextItem()?.mediaId != chosenId) {
            transition = null
            setActivity(AutoDjActivity.NO_MATCH)
            return
        }
        transition = ready
        setActivity(AutoDjActivity.READY)
    }

    private fun nextItem(): MediaItem? {
        val index = player.nextMediaItemIndex
        return if (index == androidx.media3.common.C.INDEX_UNSET) null else player.getMediaItemAt(index)
    }

    /** As próximas da ordem de tocar: só a seguinte no aleatório, até 6 na ordem da fila. */
    private fun candidateIndexes(): List<Int> {
        val timeline = player.currentTimeline
        if (timeline.isEmpty) return emptyList()
        if (player.shuffleModeEnabled) {
            val next = player.nextMediaItemIndex
            return if (next == androidx.media3.common.C.INDEX_UNSET) emptyList() else listOf(next)
        }
        val current = player.currentMediaItemIndex
        val after = (current + 1 until player.mediaItemCount).toList()
        val wrap = if (player.repeatMode == Player.REPEAT_MODE_ALL) (0 until current).toList() else emptyList()
        return (after + wrap).take(AutoDj.CANDIDATES * 3)
    }

    private fun recentArtists(): List<String> {
        val current = player.currentMediaItemIndex
        return (maxOf(0, current - 2)..current).mapNotNull { index ->
            if (index >= player.mediaItemCount) null else artistOf(player.getMediaItemAt(index)).ifEmpty { null }
        }
    }

    private fun artistOf(item: MediaItem): String = item.mediaMetadata.artist?.toString().orEmpty()

    /** Só música: arquivos de áudio, links de áudio e músicas do KeyTube (sem lives, rádios e podcasts). */
    private fun isAnalyzable(item: MediaItem): Boolean {
        val type = item.mediaMetadata.mediaType
        if (type == MediaMetadata.MEDIA_TYPE_RADIO_STATION || type == MediaMetadata.MEDIA_TYPE_PODCAST_EPISODE ||
            type == MediaMetadata.MEDIA_TYPE_VIDEO
        ) {
            return false
        }
        val id = item.mediaId
        val videoId = YouTubeLinks.videoId(id)
        if (videoId != null) return !KeyTubeStreams.isLive(videoId)
        val name = Uri.decode(id.substringBefore('?')).substringAfterLast('/').substringAfterLast(':')
        if (MediaTypes.extensionOf(name) in MediaTypes.VIDEO_EXTENSIONS || MediaTypes.isPlaylistName(name)) return false
        val scheme = Uri.parse(id).scheme?.lowercase()
        return scheme == "content" || scheme == "file" || scheme == null || MediaTypes.isWebUrl(id)
    }

    private fun isRemote(item: MediaItem): Boolean = YouTubeLinks.videoId(item.mediaId) != null || MediaTypes.isWebUrl(item.mediaId)

    /** A análise do cache, ou uma nova; `null` quando não dá para analisar agora. */
    private fun analysis(item: MediaItem, token: Int): AutoDjAnalysis? {
        val key = cacheKey(item)
        cache.get(key)?.let {
            remember(item)
            return it
        }
        // Baixar faixas inteiras para analisar gasta dados: na rede móvel, só as do aparelho.
        if (isRemote(item) && isMetered()) return null
        return try {
            AutoDjDecoder.analyze(context, item) { generation.get() != token }?.also {
                cache.put(key, it)
                remember(item)
            }
        } catch (error: Exception) {
            Log.w(TAG, "analysis failed for ${item.mediaId}", error)
            null
        }
    }

    private fun remember(item: MediaItem) {
        if (analyzedIds.size > MAX_ANALYZED_IDS) analyzedIds.clear()
        analyzedIds += item.mediaId
    }

    private fun cacheKey(item: MediaItem): String {
        val id = item.mediaId
        val uri = Uri.parse(id)
        // Um arquivo trocado por outro com o mesmo nome tem outro tamanho.
        val size = if (uri.scheme == "content") {
            runCatching {
                context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst() && !cursor.isNull(0)) cursor.getLong(0) else null
                }
            }.getOrNull()
        } else {
            null
        }
        return "$id|${size ?: ""}"
    }

    private fun isMetered(): Boolean =
        context.getSystemService(ConnectivityManager::class.java)?.isActiveNetworkMetered ?: true

    private companion object {
        const val TAG = "AutoDJ"
        const val MAX_ANALYZED_IDS = 2000
    }
}

/** Decodifica uma faixa e passa o som, em mono, pelo [AutoDjAnalyzer]. */
internal object AutoDjDecoder {
    private const val TIMEOUT_US = 10_000L

    fun analyze(context: Context, item: MediaItem, cancelled: () -> Boolean): AutoDjAnalysis? {
        val extractor = MediaExtractor()
        try {
            val videoId = YouTubeLinks.videoId(item.mediaId)
            if (videoId != null) {
                val audio = KeyTubeStreams.resolve(videoId)
                if (audio.isLive) return null
                // Pelo cache do KeyTube: a faixa escolhida não é baixada de novo para tocar.
                extractor.setDataSource(StreamCache.mediaDataSource(context, item.mediaId))
            } else if (MediaTypes.isWebUrl(item.mediaId)) {
                extractor.setDataSource(item.mediaId, emptyMap())
            } else {
                val uri = Uri.parse(item.mediaId)
                if (uri.scheme == null) extractor.setDataSource(item.mediaId) else extractor.setDataSource(context, uri, null)
            }
            val track = (0 until extractor.trackCount).firstOrNull {
                extractor.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true
            } ?: return null
            extractor.selectTrack(track)
            val format = extractor.getTrackFormat(track)
            val codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
            try {
                codec.configure(format, null, null, 0)
                codec.start()
                return decode(extractor, codec, format, cancelled)
            } finally {
                runCatching { codec.stop() }
                codec.release()
            }
        } finally {
            extractor.release()
        }
    }

    private fun decode(extractor: MediaExtractor, codec: MediaCodec, input: MediaFormat, cancelled: () -> Boolean): AutoDjAnalysis? {
        val analyzer = AutoDjAnalyzer()
        val info = MediaCodec.BufferInfo()
        var rate = input.getInteger(MediaFormat.KEY_SAMPLE_RATE)
        var channels = input.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
        var float = false
        var resampler = MonoResampler(rate, channels)
        var samples = FloatArray(0)
        var inputDone = false
        val feed: (FloatArray, Int) -> Unit = { values, count -> analyzer.feed(values, count) }
        while (true) {
            if (cancelled()) return null
            if (!inputDone) {
                val index = codec.dequeueInputBuffer(TIMEOUT_US)
                if (index >= 0) {
                    val buffer = codec.getInputBuffer(index)!!
                    val size = extractor.readSampleData(buffer, 0)
                    if (size < 0) {
                        codec.queueInputBuffer(index, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                        inputDone = true
                    } else {
                        codec.queueInputBuffer(index, 0, size, extractor.sampleTime, 0)
                        extractor.advance()
                    }
                }
            }
            val index = codec.dequeueOutputBuffer(info, TIMEOUT_US)
            when {
                index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    val output = codec.outputFormat
                    rate = output.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    channels = output.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    float = output.containsKey(MediaFormat.KEY_PCM_ENCODING) &&
                        output.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_FLOAT
                    resampler = MonoResampler(rate, channels)
                }
                index >= 0 -> {
                    val buffer = codec.getOutputBuffer(index)
                    if (buffer != null && info.size > 0 && channels > 0) {
                        buffer.position(info.offset)
                        buffer.limit(info.offset + info.size)
                        val ordered = buffer.order(ByteOrder.nativeOrder())
                        val count = if (float) info.size / 4 else info.size / 2
                        if (samples.size < count) samples = FloatArray(count)
                        if (float) {
                            for (i in 0 until count) samples[i] = ordered.getFloat()
                        } else {
                            for (i in 0 until count) samples[i] = ordered.getShort() / 32768f
                        }
                        resampler.process(samples, count / channels, feed)
                    }
                    codec.releaseOutputBuffer(index, false)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0 || analyzer.isFull) break
                }
            }
        }
        return analyzer.finish()
    }
}

/** As análises já feitas, uma por arquivo em JSON, para não analisar a mesma faixa de novo. */
internal class AutoDjCache(private val folder: File) {
    fun get(key: String): AutoDjAnalysis? {
        val file = fileFor(key)
        if (!file.isFile) return null
        return runCatching {
            val json = JSONObject(file.readText())
            if (json.optInt("version") != AutoDjAnalyzer.VERSION || json.optString("key") != key) null else read(json)
        }.getOrNull()
    }

    fun put(key: String, analysis: AutoDjAnalysis) {
        runCatching {
            folder.mkdirs()
            val temporary = File(folder, "${fileFor(key).name}.tmp")
            temporary.writeText(write(analysis).put("version", AutoDjAnalyzer.VERSION).put("key", key).toString())
            temporary.renameTo(fileFor(key))
        }
    }

    private fun fileFor(key: String): File {
        val digest = MessageDigest.getInstance("SHA-1").digest(key.toByteArray()).joinToString("") { "%02x".format(it) }
        return File(folder, "$digest.json")
    }

    private fun write(a: AutoDjAnalysis): JSONObject = JSONObject().apply {
        put("bpm", a.bpm)
        put("beats", JSONArray(a.beatsMs))
        put("confidence", a.confidence)
        put("energy", a.energy)
        a.musicalKey?.let { put("key_name", it) }
        a.musicalMode?.let { put("mode", it) }
        a.entryMs?.let { put("entry", it) }
        a.exitMs?.let { put("exit", it) }
        put("key_confidence", a.keyConfidence)
        put("downbeat", a.downbeatOffset)
        put("phrases", JSONArray(a.phraseBoundariesMs))
        put("sections", JSONArray(a.sectionBoundariesMs))
        a.entryEnergy?.let { put("entry_energy", it) }
        a.exitEnergy?.let { put("exit_energy", it) }
        a.loudnessDb?.let { put("loudness", it) }
        put("truncated", a.analysisTruncated)
        a.entryLoudnessDb?.let { put("entry_loudness", it) }
        a.exitLoudnessDb?.let { put("exit_loudness", it) }
    }

    private fun read(json: JSONObject): AutoDjAnalysis {
        fun longs(name: String): List<Long> {
            val array = json.optJSONArray(name) ?: return emptyList()
            return (0 until array.length()).map { array.getLong(it) }
        }
        fun optDouble(name: String): Double? = if (json.has(name)) json.getDouble(name) else null
        fun optLong(name: String): Long? = if (json.has(name)) json.getLong(name) else null
        return AutoDjAnalysis(
            bpm = json.getDouble("bpm"),
            beatsMs = longs("beats"),
            confidence = json.getDouble("confidence"),
            energy = json.getDouble("energy"),
            musicalKey = json.optString("key_name").ifEmpty { null },
            entryMs = optLong("entry"),
            exitMs = optLong("exit"),
            musicalMode = json.optString("mode").ifEmpty { null },
            keyConfidence = json.optDouble("key_confidence", 0.0),
            downbeatOffset = json.optInt("downbeat"),
            phraseBoundariesMs = longs("phrases"),
            sectionBoundariesMs = longs("sections"),
            entryEnergy = optDouble("entry_energy"),
            exitEnergy = optDouble("exit_energy"),
            loudnessDb = optDouble("loudness"),
            analysisTruncated = json.optBoolean("truncated"),
            entryLoudnessDb = optDouble("entry_loudness"),
            exitLoudnessDb = optDouble("exit_loudness"),
        )
    }
}

/** Os efeitos de DJ do Windows, um por perfil, tocados no começo de cada transição. */
private class TransitionSounds(context: Context) {
    private val pool = SoundPool.Builder()
        .setMaxStreams(1)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build(),
        )
        .build()
    private val ids = mapOf(
        AutoDj.SMOOTH to pool.load(context, R.raw.fast_small_sweep_transition, 1),
        AutoDj.PARTY to pool.load(context, R.raw.dj_record_swipe, 1),
        AutoDj.ELECTRONIC to pool.load(context, R.raw.swell_vinyl_scratch, 1),
    )

    fun play(profile: String) {
        val id = ids[profile] ?: ids.getValue(AutoDj.SMOOTH)
        pool.play(id, 1f, 1f, 1, 0, 1f)
    }

    fun release() = pool.release()
}
