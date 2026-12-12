package io.github.edfe.keytune.core

import java.math.BigDecimal
import java.math.RoundingMode
import kotlin.math.abs
import kotlin.math.pow

/**
 * "Salvar cópia com os efeitos atuais": o comando do FFmpeg que grava uma cópia de um arquivo
 * local com os efeitos que o player usa agora, no mesmo formato e com a mesma qualidade.
 *
 * O som sai como no Windows: os mesmos filtros do FFmpeg ([FfmpegEffectFilters]), na ordem
 * da reprodução de lá (equalizador, efeito especial, normalização ou ReplayGain, compressor),
 * e no fim um só "rubberband" para o tom e a velocidade.
 *
 * Os textos para a pessoa (nomes dos efeitos, sufixo do arquivo) ficam com a tela; aqui só
 * há identificadores.
 */
object EffectCopyPlan {
    const val PITCH = "pitch"
    const val SPEED = "speed"
    const val EQUALIZER = "equalizer"
    const val SPECIAL = "special"
    const val NORMALIZATION = "normalization"
    const val COMPRESSOR = "compressor"
    const val REPLAYGAIN = "replaygain"

    /** Os efeitos, numa ordem que não muda (a da lista na tela). */
    val IDS = listOf(PITCH, SPEED, EQUALIZER, SPECIAL, NORMALIZATION, COMPRESSOR, REPLAYGAIN)

    /**
     * Os efeitos que o player usa agora. A tela os lê do mesmo lugar que o player:
     *
     * - [pitchSemitones]: `Settings.pitchSemitones` (o tom que o player recebe por
     *   `Shortcuts.pitchScale`).
     * - [speed]: `Settings.speed`. Não a velocidade do player: o crossfade do AutoDJ a muda por
     *   um instante.
     * - [equalizer]: o da faixa atual, como em `PlayerEqualizer.apply`: com
     *   `choice = settings.effectiveEqualizer(MediaItems.playlistId(item))`, é
     *   `equalizerPresets.resolve(choice.presetId)` se `choice.enabled`, e nulo se não.
     *   [equalizerName] é o nome que a tela mostra (o rótulo do preset embutido ou o nome do
     *   personalizado); não entra no comando.
     * - [specialEffect]: `Settings.audioEffect`.
     * - [normalization]: `Settings.audioNormalization`.
     * - [compressorMode]: `Settings.audioCompressorMode`. Como no Windows, ele soma com o
     *   compressor do preset (no player do Android, um substitui o outro).
     * - [replayGainMode]: `Settings.audioReplayGainMode`.
     */
    data class Effects(
        val pitchSemitones: Int = 0,
        val speed: Float = 1f,
        val equalizer: EqualizerCurves.Preset? = null,
        val equalizerName: String = "",
        val specialEffect: String = AudioEffects.NONE,
        val normalization: Boolean = false,
        val compressorMode: String = AudioDynamics.COMPRESSOR_OFF,
        val replayGainMode: String = AudioDynamics.REPLAYGAIN_OFF,
    )

    /**
     * Os efeitos de [effects] que mudam o som, na ordem de [IDS]. O ReplayGain só muda o som de
     * um arquivo que tem o ganho gravado: a tela que já sabe que a faixa não tem passa
     * [replayGainTagged] falso (o comando confere de novo no arquivo).
     */
    fun active(effects: Effects, replayGainTagged: Boolean = true): List<String> = IDS.filter { id ->
        when (id) {
            PITCH -> effects.pitchSemitones != 0
            SPEED -> speedChanges(effects.speed)
            EQUALIZER -> effects.equalizer?.let { !isFlat(it) } == true
            SPECIAL -> AudioEffects.normalize(effects.specialEffect) != AudioEffects.NONE
            NORMALIZATION -> effects.normalization
            COMPRESSOR -> AudioDynamics.normalizeCompressorMode(effects.compressorMode) != AudioDynamics.COMPRESSOR_OFF
            REPLAYGAIN -> replayGainTagged &&
                AudioDynamics.normalizeReplayGainMode(effects.replayGainMode) != AudioDynamics.REPLAYGAIN_OFF
            else -> false
        }
    }

    /**
     * Os filtros do FFmpeg para os efeitos de [selected] que estão ativos, separados por ","
     * (o 8D e o cinema trazem partes separadas por ";", para -filter_complex). Vazio quando
     * nada muda o som.
     *
     * Como no Windows, num arquivo com o ganho da faixa gravado ([trackGain]) e o ReplayGain
     * escolhido, o ganho gravado entra no lugar da normalização. Também como lá (o MPV), sem o
     * ganho da faixa nada muda, e por álbum sem o ganho do álbum ([albumGain]) vale o da faixa.
     */
    fun filterGraph(effects: Effects, selected: Set<String>, trackGain: Boolean = false, albumGain: Boolean = false): String {
        val use = active(effects, trackGain).toSet() intersect selected
        val parts = buildList {
            if (EQUALIZER in use) add(FfmpegEffectFilters.equalizer(effects.equalizer!!))
            if (SPECIAL in use) add(FfmpegEffectFilters.effect(effects.specialEffect))
            if (REPLAYGAIN in use) {
                // O "volume" do FFmpeg, por álbum, não cai no ganho da faixa: o modo sai daqui.
                val mode = AudioDynamics.normalizeReplayGainMode(effects.replayGainMode)
                val album = albumGain && mode == AudioDynamics.REPLAYGAIN_ALBUM
                add("volume=replaygain=${if (album) "album" else "track"}")
            } else if (NORMALIZATION in use) {
                add(FfmpegEffectFilters.NORMALIZATION)
            }
            if (COMPRESSOR in use) add(FfmpegEffectFilters.compressor(effects.compressorMode))
            add(rubberband(effects, use))
        }
        return parts.filter { it.isNotEmpty() }.joinToString(",")
    }

    /** Se a cópia precisa do filtro "rubberband" do FFmpeg (tom ou velocidade). */
    fun needsRubberband(effects: Effects, selected: Set<String>): Boolean =
        rubberband(effects, active(effects).toSet() intersect selected).isNotEmpty()

    /** A escala da velocidade que vale na cópia: 1 sem a velocidade escolhida. */
    fun tempo(effects: Effects, selected: Set<String>): Double =
        if (SPEED in selected && speedChanges(effects.speed)) effects.speed.toDouble() else 1.0

    /** A duração da cópia, para o progresso: a da origem dividida pela velocidade. */
    fun outputDurationMs(probe: ConversionPlan.Probe, effects: Effects, selected: Set<String>): Double? =
        probe.durationMs?.div(tempo(effects, selected))

    /**
     * A extensão da cópia: a da origem, quando o FFmpeg sabe gravar nela; senão a do formato
     * que o FFprobe leu. Nula quando nenhuma serve.
     */
    fun outputExtension(sourceName: String, probe: ConversionPlan.Probe): String? {
        val extension = MediaTypes.extensionOf(sourceName)
        if (extension in CONTAINERS) return extension
        val formats = probe.format.split(',')
        val video = hasVideo(probe.streams)
        val audio = probe.streams.firstOrNull { it.type == "audio" }
        return when {
            "mp3" in formats -> "mp3"
            "flac" in formats -> "flac"
            "ogg" in formats -> if (audio?.codec == "opus") "opus" else "ogg"
            "wav" in formats -> "wav"
            "aiff" in formats -> "aiff"
            "mp4" in formats || "mov" in formats -> if (video) "mp4" else "m4a"
            "matroska" in formats -> if (video) "mkv" else "mka"
            "webm" in formats -> "webm"
            "asf" in formats -> if (video) "wmv" else "wma"
            "avi" in formats -> "avi"
            "aac" in formats -> "aac"
            else -> null
        }
    }

    /** O tipo MIME da cópia com [extension]; [video] distingue o WebM de áudio do de vídeo. */
    fun mime(extension: String, video: Boolean): String =
        if (extension == "webm" && !video) "audio/webm" else CONTAINERS[extension] ?: "application/octet-stream"

    /** Se a origem tem vídeo de verdade (e não só a capa) num contêiner de vídeo. */
    fun isVideo(extension: String, probe: ConversionPlan.Probe): Boolean =
        extension in VIDEO_CONTAINERS && hasVideo(probe.streams)

    /**
     * O comando inteiro, um argumento por item. [inputPath] e [outputPath] são arquivos locais
     * do app; a extensão de [outputPath] (veja [outputExtension]) escolhe o contêiner. Só a
     * primeira faixa de áudio vai para a cópia. [title], quando vem, troca o título nas tags.
     *
     * Lança [IllegalArgumentException] quando nada muda o som ou o FFmpeg não grava o codec.
     */
    fun arguments(
        inputPath: String,
        outputPath: String,
        probe: ConversionPlan.Probe,
        effects: Effects,
        selected: Set<String>,
        title: String?,
    ): List<String> {
        require(inputPath != outputPath) { "Source and output must differ" }
        val extension = MediaTypes.extensionOf(outputPath)
        require(extension in CONTAINERS) { "Unsupported container: $extension" }
        val audio = requireNotNull(probe.streams.firstOrNull { it.type == "audio" }) { "No audio stream" }
        val codec = requireNotNull(audioCodec(audio.codec)) { "No encoder for ${audio.codec}" }
        val use = active(effects, audio.replayGain).toSet() intersect selected
        val graph = filterGraph(effects, selected, audio.replayGain, audio.albumGain)
        require(graph.isNotEmpty()) { "No selected effect changes the sound" }
        val tempo = tempo(effects, selected)
        val speedChanges = tempo != 1.0
        val video = isVideo(extension, probe)
        val videos = probe.streams.filter { it.type == "video" && !it.attachedPicture }

        return buildList {
            addAll(ConversionPlan.base())
            addAll(ConversionPlan.fileInput(inputPath))
            var complex = "[0:${audio.index}]$graph[$AUDIO_LABEL]"
            if (video && speedChanges) complex += ";[0:${videos.first().index}]setpts=PTS/${number(tempo)}[$VIDEO_LABEL]"
            addAll(listOf("-filter_complex", complex))

            if (video) {
                if (speedChanges) {
                    addAll(listOf("-map", "[$VIDEO_LABEL]"))
                    addAll(ConversionPlan.videoEncoder(extension, ":v:0"))
                } else {
                    videos.forEach { addAll(listOf("-map", "0:${it.index}")) }
                    addAll(listOf("-c:v", "copy"))
                    videos.forEachIndexed { index, stream ->
                        if (stream.codec == "hevc" && extension in MP4_FAMILY) addAll(listOf("-tag:v:$index", "hvc1"))
                    }
                }
            }

            addAll(listOf("-map", "[$AUDIO_LABEL]", "-c:a", codec.encoder))
            if (codec.lossy) addAll(listOf("-b:a", bitRate(audio, probe, codec).toString()))
            val sampleRate = if (codec.encoder == "libopus") 48000 else audio.sampleRate
            if (sampleRate > 0) addAll(listOf("-ar", sampleRate.toString()))
            codec.sampleFormat(wide = wideSamples(audio))?.let { addAll(listOf("-sample_fmt", it)) }

            val picture = probe.streams.firstOrNull { it.type == "video" && it.attachedPicture }
            if (!video && extension in COVER_CAPABLE && picture != null) {
                val coverCodec = if (picture.codec in setOf("mjpeg", "png")) "copy" else "mjpeg"
                addAll(listOf("-map", "0:${picture.index}", "-c:v", coverCodec, "-disposition:v:0", "attached_pic"))
            }
            if (extension == "mp3") addAll(listOf("-id3v2_version", "3"))

            if (video && !speedChanges) {
                val subtitles = probe.streams.filter { it.type == "subtitle" && subtitleFits(extension, it.codec) }
                subtitles.forEach { addAll(listOf("-map", "0:${it.index}")) }
                if (subtitles.isNotEmpty()) addAll(listOf("-c:s", "copy"))
                if (extension == "mkv") {
                    val attachments = probe.streams.filter { it.type == "attachment" }
                    attachments.forEach { addAll(listOf("-map", "0:${it.index}")) }
                    if (attachments.isNotEmpty()) addAll(listOf("-c:t", "copy"))
                }
            }

            addAll(listOf("-map_metadata", "0", "-map_metadata:s:a:0", "0:s:${audio.index}"))
            // Os capítulos ficariam fora do lugar com outra velocidade.
            if (speedChanges) addAll(listOf("-map_chapters", "-1"))
            val streamTags = extension in STREAM_TAGGED
            fun tag(key: String, value: String) {
                addAll(listOf("-metadata", "$key=$value"))
                if (streamTags) addAll(listOf("-metadata:s:a:0", "$key=$value"))
            }
            title?.takeIf { it.isNotBlank() }?.let { tag("title", it) }
            // Com outro tom, a tonalidade gravada nas tags deixa de valer.
            if (PITCH in use) KEY_TAGS.forEach { tag(it, "") }
            // O ganho já está no som; com as tags, outro player o aplicaria de novo.
            if (REPLAYGAIN in use) REPLAYGAIN_TAGS.forEach { tag(it, "") }
            if (extension in MP4_FAMILY) addAll(listOf("-movflags", "+faststart"))
            add(outputPath)
        }
    }

    // --- Detalhes ---

    private const val AUDIO_LABEL = "keytune_audio"
    private const val VIDEO_LABEL = "keytune_video"
    private const val DEFAULT_BITRATE = 192_000L

    /** Os contêineres em que a cópia pode sair, com o tipo MIME de cada um. */
    private val CONTAINERS = linkedMapOf(
        "mp3" to "audio/mpeg",
        "m4a" to "audio/mp4",
        "m4b" to "audio/mp4",
        "aac" to "audio/aac",
        "ogg" to "audio/ogg",
        "oga" to "audio/ogg",
        "opus" to "audio/ogg",
        "flac" to "audio/flac",
        "wav" to "audio/wav",
        "aif" to "audio/aiff",
        "aiff" to "audio/aiff",
        "wma" to "audio/x-ms-wma",
        "mka" to "audio/x-matroska",
        "ac3" to "audio/ac3",
        "wv" to "audio/x-wavpack",
        "mp4" to "video/mp4",
        "m4v" to "video/mp4",
        "mkv" to "video/x-matroska",
        "webm" to "video/webm",
        "mov" to "video/quicktime",
        "avi" to "video/x-msvideo",
        "3gp" to "video/3gpp",
        "wmv" to "video/x-ms-wmv",
        "ts" to "video/mp2t",
    )
    private val VIDEO_CONTAINERS = setOf("mp4", "m4v", "mkv", "webm", "mov", "avi", "3gp", "wmv", "ts")
    private val MP4_FAMILY = setOf("mp4", "m4v", "m4a", "m4b", "mov", "3gp")
    /** Os mesmos formatos em que o conversor guarda a capa. */
    private val COVER_CAPABLE = setOf("mp3", "m4a", "m4b", "flac")
    /** No Ogg, as tags ficam na faixa de áudio, e não no arquivo. */
    private val STREAM_TAGGED = setOf("ogg", "oga", "opus")
    /** A tonalidade da música, como o ID3 (TKEY) e os comentários Vorbis e MP4 a guardam. */
    private val KEY_TAGS = listOf("TKEY", "initialkey", "key")
    private val REPLAYGAIN_TAGS = listOf(
        "REPLAYGAIN_TRACK_GAIN", "REPLAYGAIN_TRACK_PEAK", "REPLAYGAIN_ALBUM_GAIN", "REPLAYGAIN_ALBUM_PEAK",
        "R128_TRACK_GAIN", "R128_ALBUM_GAIN",
    )

    /** O codificador do FFmpeg para o mesmo codec da origem, e o formato das amostras sem perdas. */
    private data class AudioCodec(val encoder: String, val lossy: Boolean, val narrow: String? = null, val wide: String? = null) {
        fun sampleFormat(wide: Boolean): String? = if (wide) this.wide else narrow
    }

    private fun audioCodec(codec: String): AudioCodec? = when {
        codec == "mp3" -> AudioCodec("libmp3lame", lossy = true)
        codec == "aac" -> AudioCodec("aac", lossy = true)
        codec == "vorbis" -> AudioCodec("libvorbis", lossy = true)
        codec == "opus" -> AudioCodec("libopus", lossy = true)
        codec in setOf("ac3", "eac3", "mp2", "wmav1", "wmav2") -> AudioCodec(codec, lossy = true)
        codec == "flac" -> AudioCodec("flac", lossy = false, "s16", "s32")
        codec == "alac" -> AudioCodec("alac", lossy = false, "s16p", "s32p")
        codec == "wavpack" -> AudioCodec("wavpack", lossy = false, "s16p", "s32p")
        codec == "tta" -> AudioCodec("tta", lossy = false, "s16", "s32")
        codec.startsWith("pcm_") -> AudioCodec(codec, lossy = false)
        else -> null
    }

    /** Se a origem sem perdas tem mais de 16 bits por amostra. */
    private fun wideSamples(stream: ConversionPlan.Stream): Boolean = when {
        stream.bitsPerSample > 0 -> stream.bitsPerSample > 16
        else -> stream.sampleFormat.isNotEmpty() && stream.sampleFormat !in setOf("u8", "u8p", "s16", "s16p")
    }

    /**
     * A taxa de bits da origem: a da faixa, ou a do arquivo quando ele só tem essa faixa (o Opus
     * e o Matroska não a dão por faixa). Sem nenhuma, 192 kbit/s, a do conversor.
     */
    private fun bitRate(stream: ConversionPlan.Stream, probe: ConversionPlan.Probe, codec: AudioCodec): Long {
        val alone = probe.streams.count { it.type != "data" } == 1
        val rate = stream.bitRate.takeIf { it > 0 } ?: probe.bitRate.takeIf { it > 0 && alone } ?: DEFAULT_BITRATE
        // O LAME não passa de 320 kbit/s.
        return if (codec.encoder == "libmp3lame") rate.coerceAtMost(320_000) else rate
    }

    private fun subtitleFits(extension: String, codec: String): Boolean = when (extension) {
        "mkv" -> true
        "webm" -> codec == "webvtt"
        in MP4_FAMILY -> codec == "mov_text"
        else -> false
    }

    private fun hasVideo(streams: List<ConversionPlan.Stream>): Boolean =
        streams.any { it.type == "video" && !it.attachedPicture }

    private fun speedChanges(speed: Float): Boolean = speed > 0f && abs(speed - 1f) > 0.001f

    private fun isFlat(preset: EqualizerCurves.Preset): Boolean {
        val gains = EqualizerCurves.normalizeGains(preset.bandGainsDb)
        return EqualizerCurves.safePreampDb(preset.preampDb, gains) == 0.0 && gains.all { it == 0.0 } &&
            preset.key !in FfmpegEffectFilters.PRESET_EXTRAS
    }

    private fun rubberband(effects: Effects, use: Set<String>): String {
        val tempo = if (SPEED in use) effects.speed.toDouble() else 1.0
        val pitch = if (PITCH in use) 2.0.pow(effects.pitchSemitones / 12.0) else 1.0
        if (tempo == 1.0 && pitch == 1.0) return ""
        return "rubberband=tempo=${number(tempo)}:pitch=${number(pitch)}:pitchq=quality:channels=together"
    }

    /** Até 6 casas, sem zeros sobrando: a velocidade 1,1 guardada como Float sai "1.1". */
    private fun number(value: Double): String =
        BigDecimal(value).setScale(6, RoundingMode.HALF_EVEN).stripTrailingZeros().toPlainString()
}
