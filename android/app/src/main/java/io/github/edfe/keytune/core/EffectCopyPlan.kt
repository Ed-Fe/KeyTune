package io.github.edfe.keytune.core

import java.math.BigDecimal
import java.math.RoundingMode
import java.util.Base64
import kotlin.math.abs
import kotlin.math.pow

/**
 * "Salvar cópia com os efeitos atuais": o comando do FFmpeg que grava uma cópia de um arquivo
 * local com os efeitos que o player usa agora, no mesmo formato e com a mesma qualidade.
 *
 * O som sai como no Windows: os mesmos filtros do FFmpeg ([FfmpegEffectFilters]), na ordem
 * da reprodução de lá (equalizador, efeito especial, normalização ou ReplayGain, compressor),
 * e no fim um só "rubberband" para o tom e a velocidade. O que entra segue o player do
 * Android: o ReplayGain e a normalização como em `PlayerEqualizer.apply`, e um compressor só.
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
     * - [compressorMode]: `Settings.audioCompressorMode`. Como no player do Android, ele
     *   substitui o compressor do preset: com ele na cópia, o do preset fica de fora.
     * - [replayGainMode]: `Settings.audioReplayGainMode`.
     * - [replayGainTagged]: se o player aplica o ReplayGain desta mídia quando o modo está
     *   ligado, como `PlayerEqualizer` decide: as tags da faixa têm o ganho da faixa
     *   (`AudioDynamics.replayGainDb` não é nulo) e o aparelho tem o processador de dinâmica.
     *   A tela o lê do estado que o player publica para a faixa que toca.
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
        val replayGainTagged: Boolean = false,
    )

    /**
     * Os efeitos de [effects] que mudam o som, na ordem de [IDS]: os que a caixa mostra. Como no
     * player, o ReplayGain só conta numa mídia em que ele age ([Effects.replayGainTagged]), e aí
     * a normalização fica de fora.
     */
    fun active(effects: Effects): List<String> = active(
        effects,
        replayGain = effects.replayGainTagged &&
            AudioDynamics.normalizeReplayGainMode(effects.replayGainMode) != AudioDynamics.REPLAYGAIN_OFF,
    )

    private fun active(effects: Effects, replayGain: Boolean): List<String> = IDS.filter { id ->
        when (id) {
            PITCH -> effects.pitchSemitones != 0
            SPEED -> speedChanges(effects.speed)
            EQUALIZER -> effects.equalizer?.let { !isFlat(it) } == true
            SPECIAL -> AudioEffects.normalize(effects.specialEffect) != AudioEffects.NONE
            NORMALIZATION -> effects.normalization && !replayGain
            COMPRESSOR -> AudioDynamics.normalizeCompressorMode(effects.compressorMode) != AudioDynamics.COMPRESSOR_OFF
            REPLAYGAIN -> replayGain
            else -> false
        }
    }

    /**
     * O ganho do ReplayGain que a cópia aplica, em dB, lido das tags que o FFprobe deu ([probe]),
     * com a mesma conta do player (`AudioDynamics.replayGainDb`, a do Windows): sem o ganho da
     * faixa nada; por álbum, o do álbum ou, sem ele, o da faixa; as tags R128 com +5 dB; e o
     * pico gravado limita o ganho. Nulo quando o player não aplica o ReplayGain nesta mídia.
     */
    fun replayGainDb(effects: Effects, probe: ConversionPlan.Probe): Double? {
        if (!effects.replayGainTagged) return null
        val audio = probe.streams.firstOrNull { it.type == "audio" }
        val tags = AudioDynamics.replayGainTags(probe.tags + audio?.tags.orEmpty())
        return AudioDynamics.replayGainDb(tags, effects.replayGainMode)
    }

    /**
     * Os efeitos de [selected] que entram de fato na cópia, depois de ler o arquivo:
     * [replayGainDb] (veja [replayGainDb]) decide entre o ReplayGain e a normalização. O nome e
     * o título da cópia saem desta lista.
     *
     * Um ganho que arredonda para 0,00 dB não muda o som: o ReplayGain sai da cópia (nem conta
     * como efeito, nem tira as tags), mas a normalização continua de fora, como no player, que
     * toca o arquivo com o ReplayGain no lugar dela.
     */
    fun applied(effects: Effects, selected: Set<String>, replayGainDb: Double?): List<String> =
        active(effects, replayGain = replayGainDb != null)
            .filter { it in selected && (it != REPLAYGAIN || abs(replayGainDb!!) >= MIN_REPLAYGAIN_DB) }

    /** [applied] com o ganho lido de [probe]. */
    fun applied(effects: Effects, selected: Set<String>, probe: ConversionPlan.Probe): List<String> =
        applied(effects, selected, replayGainDb(effects, probe))

    /**
     * Os filtros do FFmpeg para os efeitos de [selected] que entram na cópia, separados por ","
     * (o 8D e o cinema trazem partes separadas por ";", para -filter_complex). Vazio quando
     * nada muda o som. [replayGainDb] é o ganho do arquivo ([replayGainDb]); com ele, o ganho
     * entra no lugar da normalização, como no player.
     */
    fun filterGraph(effects: Effects, selected: Set<String>, replayGainDb: Double? = null): String {
        val use = applied(effects, selected, replayGainDb).toSet()
        val parts = buildList {
            // Um compressor só, como no player do Android: o escolhido substitui o do preset.
            if (EQUALIZER in use) add(FfmpegEffectFilters.equalizer(effects.equalizer!!, presetCompressor = COMPRESSOR !in use))
            if (SPECIAL in use) add(FfmpegEffectFilters.effect(effects.specialEffect))
            if (REPLAYGAIN in use) {
                // O ganho fica onde o Android o aplica: é o ganho de entrada do processador de
                // dinâmica, antes do compressor (no lugar da normalização). O Windows o põe no
                // fim; a diferença entre as plataformas é de propósito.
                add("volume=${decibels(replayGainDb!!)}dB")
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
     * [cover] é a capa de um Ogg (veja [pictureBlock]): o FFmpeg lê a do original como uma
     * faixa de vídeo, mas não sabe gravá-la de volta no Ogg. [coverAttachment] é a capa de um
     * Matroska já tirada para um arquivo (veja [matroskaCover]), que volta como anexo.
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
        cover: String? = null,
        coverAttachment: CoverAttachment? = null,
    ): List<String> {
        require(inputPath != outputPath) { "Source and output must differ" }
        val extension = MediaTypes.extensionOf(outputPath)
        require(extension in CONTAINERS) { "Unsupported container: $extension" }
        val audio = requireNotNull(probe.streams.firstOrNull { it.type == "audio" }) { "No audio stream" }
        val codec = requireNotNull(audioCodec(audio.codec)) { "No encoder for ${audio.codec}" }
        val gain = replayGainDb(effects, probe)
        val use = applied(effects, selected, gain).toSet()
        val graph = filterGraph(effects, selected, gain)
        require(graph.isNotEmpty()) { "No selected effect changes the sound" }
        val tempo = tempo(effects, selected)
        val speedChanges = tempo != 1.0
        val video = isVideo(extension, probe)
        val videos = probe.streams.filter { it.type == "video" && !it.attachedPicture }

        // As tags de cada faixa copiada ("s:v:0" a "0:2"): com o "-map_metadata:s:a:0" do áudio, o
        // FFmpeg deixa de copiar as das outras faixas sozinho (o idioma das legendas, o nome dos
        // anexos, que o Matroska exige).
        val streamTags = mutableListOf<Pair<String, Int>>()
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
                    videos.forEachIndexed { index, stream ->
                        addAll(listOf("-map", "0:${stream.index}"))
                        streamTags += "v:$index" to stream.index
                    }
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
                streamTags += "v:0" to picture.index
            }
            if (extension == "mp3") addAll(listOf("-id3v2_version", "3"))

            if (video && !speedChanges) {
                val subtitles = probe.streams.filter { it.type == "subtitle" && subtitleFits(extension, it.codec) }
                subtitles.forEachIndexed { index, stream ->
                    addAll(listOf("-map", "0:${stream.index}"))
                    streamTags += "s:$index" to stream.index
                }
                if (subtitles.isNotEmpty()) addAll(listOf("-c:s", "copy"))
            }
            if (extension in MATROSKA) {
                // Como no Windows, os anexos da origem (as fontes das legendas) vão sempre, também
                // com outra velocidade. As capas, que o FFmpeg lê como faixas de vídeo e copiaria
                // como vídeo de verdade, ficam de fora: a capa volta como anexo novo, depois deles.
                val attachments = probe.streams.filter { it.type == "attachment" }
                addAll(listOf("-map", "0:t?", "-c:t", "copy"))
                attachments.forEachIndexed { index, stream -> streamTags += "t:$index" to stream.index }
                coverAttachment?.let { attachment ->
                    val output = "-metadata:s:t:${attachments.size}"
                    addAll(listOf("-attach", attachment.path))
                    addAll(listOf(output, "mimetype=${attachment.mimetype}", output, "filename=${attachment.filename}"))
                }
            }

            addAll(listOf("-map_metadata", "0", "-map_metadata:s:a:0", "0:s:${audio.index}"))
            streamTags.forEach { (output, input) -> addAll(listOf("-map_metadata:s:$output", "0:s:$input")) }
            // Os capítulos ficariam fora do lugar com outra velocidade.
            if (speedChanges) addAll(listOf("-map_chapters", "-1"))
            val tagsOnStream = extension in STREAM_TAGGED
            fun tag(key: String, value: String) {
                addAll(listOf("-metadata", "$key=$value"))
                if (tagsOnStream) addAll(listOf("-metadata:s:a:0", "$key=$value"))
            }
            title?.takeIf { it.isNotBlank() }?.let { tag("title", it) }
            // A capa vai só nos comentários da faixa, onde o Ogg guarda as tags.
            if (cover != null && extension in STREAM_TAGGED) addAll(listOf("-metadata:s:a:0", "$PICTURE_TAG=$cover"))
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
    /** O menor ganho do ReplayGain que muda a cópia: abaixo dele, o "volume" sairia 0.00 dB. */
    private const val MIN_REPLAYGAIN_DB = 0.005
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
    /**
     * Os formatos de áudio em que a capa volta como faixa de vídeo marcada como capa. O Ogg a
     * guarda nas tags (veja [pictureBlock]) e o Matroska num anexo (veja [matroskaCover]).
     */
    private val COVER_CAPABLE = setOf("mp3", "m4a", "m4b", "flac")
    private val MATROSKA = setOf("mka", "mkv")
    /** As capas que vão como anexo num Matroska: o tipo MIME e o nome do anexo, como no Windows. */
    private val COVER_ATTACHMENT_TYPES = mapOf(
        "mjpeg" to ("image/jpeg" to "cover.jpg"),
        "png" to ("image/png" to "cover.png"),
        "bmp" to ("image/bmp" to "cover.bmp"),
        "gif" to ("image/gif" to "cover.gif"),
        "webp" to ("image/webp" to "cover.webp"),
    )
    /** O comentário Vorbis da capa, em Ogg Vorbis e Opus. */
    private const val PICTURE_TAG = "METADATA_BLOCK_PICTURE"
    /** O tamanho máximo da capa que vai nas tags de um Ogg. */
    private const val MAX_TAG_PICTURE_BYTES = 8 * 1024 * 1024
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
     * A taxa de bits da cópia, como no Windows: a da faixa; sem ela, a estimada do arquivo
     * ([estimatedBitRate]); sem nenhuma, 192 kbit/s, a do conversor. Em kbit/s inteiros, entre
     * 32 kbit/s e o máximo do codificador.
     */
    private fun bitRate(stream: ConversionPlan.Stream, probe: ConversionPlan.Probe, codec: AudioCodec): Long {
        val rate = stream.bitRate.takeIf { it > 0 } ?: estimatedBitRate(probe) ?: DEFAULT_BITRATE
        val kbps = ((rate + 500) / 1000).coerceIn(MIN_KBPS, MAX_KBPS[codec.encoder] ?: DEFAULT_MAX_KBPS)
        return kbps * 1000
    }

    /**
     * A taxa de bits do áudio pelo tamanho do arquivo, quando ele só tem essa faixa de áudio e
     * nenhum vídeo (o Opus e o Matroska não a dão por faixa): (tamanho − capas) · 8 / duração,
     * arredondada para a maior taxa comum que não passa dela com 3% de folga, como no Windows
     * (o tamanho também conta o contêiner).
     * Sem o tamanho, a taxa do arquivo inteiro, se não há capa. Nula quando não dá para saber.
     */
    internal fun estimatedBitRate(probe: ConversionPlan.Probe): Long? {
        val streams = probe.streams
        if (hasVideo(streams) || streams.count { it.type == "audio" } != 1) return null
        val pictures = streams.count { it.type == "video" && it.attachedPicture }
        val duration = probe.durationMs?.takeIf { it > 0.0 }
        val bits = when {
            probe.sizeBytes > 0 && duration != null && (pictures == 0 || probe.pictureBytes > 0) -> {
                val audioBytes = probe.sizeBytes - pictureCost(probe, pictures)
                (audioBytes * 8 * 1000 / duration).toLong()
            }
            pictures == 0 && probe.bitRate > 0 -> probe.bitRate
            else -> return null
        }
        if (bits <= 0) return null
        return (COMMON_KBPS.lastOrNull { it * 1000 <= bits * BITRATE_SNAP_TOLERANCE } ?: COMMON_KBPS.first()) * 1000
    }

    /**
     * Se vale medir os bytes das capas ([ConversionPlan.Probe.pictureBytes]) para a estimativa
     * de [estimatedBitRate]: só quando a faixa de áudio não diz a sua taxa e há capa.
     */
    fun needsPictureBytes(probe: ConversionPlan.Probe): Boolean {
        val audio = probe.streams.filter { it.type == "audio" }
        return audio.size == 1 && audio.single().bitRate <= 0 && !hasVideo(probe.streams) &&
            probe.streams.any { it.type == "video" && it.attachedPicture }
    }

    /** Quanto as capas ocupam no arquivo: no Ogg, em Base64 e com o cabeçalho do bloco FLAC. */
    private fun pictureCost(probe: ConversionPlan.Probe, pictures: Int): Long {
        if ("ogg" !in probe.format.split(',')) return probe.pictureBytes
        val raw = probe.pictureBytes + pictures * PICTURE_HEADER_BYTES
        return (raw + 2) / 3 * 4
    }

    private const val MIN_KBPS = 32L
    private const val DEFAULT_MAX_KBPS = 512L
    /** O máximo de cada codificador, como no Windows (o LAME não passa de 320 kbit/s). */
    private val MAX_KBPS = mapOf("libmp3lame" to 320L, "mp2" to 384L, "ac3" to 640L, "wmav1" to 320L, "wmav2" to 320L)
    /** As taxas comuns, em kbit/s, para onde a estimativa desce. */
    private val COMMON_KBPS = listOf(32L, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 640)
    /**
     * A folga para cima, como no Windows: uma taxa medida até 3% abaixo de uma comum (a variação
     * de um VBR, o resto do contêiner) sobe para ela.
     */
    private const val BITRATE_SNAP_TOLERANCE = 1.03
    /** O cabeçalho do bloco de imagem do FLAC com "image/jpeg" e sem descrição. */
    private const val PICTURE_HEADER_BYTES = 42

    /**
     * O comando que tira a capa [picture] de [inputPath] para [outputPath] (".jpg" ou ".png",
     * veja [coverFile]), para ela voltar nas tags de um Ogg ([pictureBlock]).
     */
    fun coverExtraction(inputPath: String, outputPath: String, picture: ConversionPlan.Stream): List<String> = buildList {
        addAll(ConversionPlan.base())
        addAll(ConversionPlan.fileInput(inputPath))
        val codec = if (picture.codec in setOf("mjpeg", "png")) "copy" else "mjpeg"
        addAll(listOf("-map", "0:${picture.index}", "-c:v", codec, "-frames:v", "1", "-f", "image2", outputPath))
    }

    /**
     * A capa que um Ogg de saída em [extension] pode levar nas tags: a primeira de [probe]
     * e o nome do arquivo em que ela é tirada ("cover.png" ou "cover.jpg"). Nula sem capa ou
     * quando a cópia não é um Ogg.
     */
    fun coverFile(extension: String, probe: ConversionPlan.Probe): Pair<ConversionPlan.Stream, String>? {
        if (extension !in STREAM_TAGGED) return null
        val picture = probe.streams.firstOrNull { it.type == "video" && it.attachedPicture } ?: return null
        return picture to if (picture.codec == "png") "cover.png" else "cover.jpg"
    }

    /**
     * O valor do comentário Vorbis METADATA_BLOCK_PICTURE com a imagem [data]: o bloco de
     * imagem do FLAC em Base64, como capa da frente (tipo 3), sem descrição. Nulo quando a
     * imagem é vazia ou grande demais para as tags.
     */
    fun pictureBlock(data: ByteArray, png: Boolean, width: Int, height: Int): String? {
        if (data.isEmpty() || data.size > MAX_TAG_PICTURE_BYTES) return null
        val mime = (if (png) "image/png" else "image/jpeg").toByteArray(Charsets.US_ASCII)
        val block = java.nio.ByteBuffer.allocate(32 + mime.size + data.size)
        block.putInt(3)
        block.putInt(mime.size).put(mime)
        block.putInt(0)
        block.putInt(width.coerceAtLeast(0)).putInt(height.coerceAtLeast(0))
        block.putInt(24).putInt(0)
        block.putInt(data.size).put(data)
        return Base64.getEncoder().encodeToString(block.array())
    }

    /** A capa de um Matroska já tirada para [path], com o tipo MIME e o nome do anexo. */
    data class CoverAttachment(val path: String, val mimetype: String, val filename: String)

    /**
     * A capa que volta como anexo numa cópia Matroska em [extension]: a primeira de [probe] num
     * formato de imagem conhecido. Nula sem capa ou quando a cópia não é Matroska. Copiada
     * como faixa, ela viraria um vídeo de verdade (sem a marca de capa) e o player abriria a
     * saída de vídeo; por isso os bytes dela saem antes ([coverBytesExtraction]) e voltam com
     * "-attach" ([coverAttachment]), como no Windows.
     */
    fun matroskaCover(extension: String, probe: ConversionPlan.Probe): ConversionPlan.Stream? {
        if (extension !in MATROSKA) return null
        return probe.streams.firstOrNull { it.type == "video" && it.attachedPicture && it.codec in COVER_ATTACHMENT_TYPES }
    }

    /** O anexo da capa [picture] (veja [matroskaCover]) tirada para [path]. */
    fun coverAttachment(picture: ConversionPlan.Stream, path: String): CoverAttachment {
        val (mimetype, filename) = COVER_ATTACHMENT_TYPES.getValue(picture.codec)
        return CoverAttachment(path, mimetype, filename)
    }

    /** O comando que copia os bytes da capa [picture] de [inputPath], como estão, para [outputPath]. */
    fun coverBytesExtraction(inputPath: String, outputPath: String, picture: ConversionPlan.Stream): List<String> = buildList {
        addAll(ConversionPlan.base())
        addAll(ConversionPlan.fileInput(inputPath))
        addAll(listOf("-map", "0:${picture.index}", "-c", "copy", "-f", "data", outputPath))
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

    /**
     * O ganho em dB com duas casas e ponto, em qualquer língua, como o Windows
     * (`f"{round(gain, 2):.2f}"`): -6,5 sai "-6.50".
     */
    internal fun decibels(value: Double): String =
        BigDecimal(value).setScale(2, RoundingMode.HALF_EVEN).toPlainString()

    /** Até 6 casas, sem zeros sobrando: a velocidade 1,1 guardada como Float sai "1.1". */
    private fun number(value: Double): String =
        BigDecimal(value).setScale(6, RoundingMode.HALF_EVEN).stripTrailingZeros().toPlainString()
}
