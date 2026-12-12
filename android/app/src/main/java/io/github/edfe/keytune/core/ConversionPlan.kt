package io.github.edfe.keytune.core

import kotlin.math.roundToInt

/**
 * Opções e comandos de conversão do KeyTune, como em src/player/convert no Windows.
 * O chamador fornece caminhos locais de trabalho e passa cada argumento separado ao FFmpeg.
 */
object ConversionPlan {
    enum class Kind { AUDIO, VIDEO }

    enum class Mode(val source: Kind, val target: Kind) {
        AUDIO_TO_VIDEO(Kind.AUDIO, Kind.VIDEO),
        VIDEO_TO_AUDIO(Kind.VIDEO, Kind.AUDIO),
        AUDIO_TO_AUDIO(Kind.AUDIO, Kind.AUDIO),
        VIDEO_TO_VIDEO(Kind.VIDEO, Kind.VIDEO),
    }

    data class Options(
        val mode: Mode,
        val targetFormat: String,
        val bitrateKbps: Int = 192,
        val sampleRate: Int = 0,
        val videoHeight: Int = 720,
        val useCover: Boolean = true,
    ) {
        init {
            require(targetFormat in formats(mode)) { "Unsupported conversion format: $targetFormat" }
            require(bitrateKbps in AUDIO_BITRATES) { "Unsupported bitrate: $bitrateKbps" }
            require(sampleRate in SAMPLE_RATES) { "Unsupported sample rate: $sampleRate" }
            require(videoHeight in VIDEO_HEIGHTS) { "Unsupported video height: $videoHeight" }
        }
    }

    /**
     * Os índices são os da entrada do FFprobe; capa embutida não é faixa de vídeo. Zero (ou
     * vazio) no que o FFprobe não informou: [sampleRate] em Hz, [bitRate] em bits por segundo,
     * [bitsPerSample] da gravação sem perdas, [sampleFormat] como o "sample_fmt" do FFmpeg,
     * [width] e [height] em pixels (de um vídeo ou de uma capa). [tags] são as tags da faixa
     * (nome e valor, como o FFprobe as dá; no Ogg ficam aqui, e não nas do arquivo).
     */
    data class Stream(
        val index: Int,
        val type: String,
        val codec: String,
        val attachedPicture: Boolean = false,
        val sampleRate: Int = 0,
        val bitRate: Long = 0,
        val bitsPerSample: Int = 0,
        val sampleFormat: String = "",
        val width: Int = 0,
        val height: Int = 0,
        val tags: List<Pair<String, String>> = emptyList(),
    )

    /**
     * O que o FFprobe diz de um arquivo: as faixas, a duração (nula se ele não soube), o nome
     * do formato ("mov,mp4,m4a,..."), a taxa de bits do arquivo inteiro e o tamanho dele em
     * bytes (zero se não vieram) e as tags do arquivo. [pictureBytes] soma os bytes das capas
     * embutidas, quando foram medidos (zero se não foram).
     */
    data class Probe(
        val streams: List<Stream>,
        val durationMs: Double?,
        val format: String,
        val bitRate: Long = 0,
        val sizeBytes: Long = 0,
        val tags: List<Pair<String, String>> = emptyList(),
        val pictureBytes: Long = 0,
    )

    private data class AudioFormat(val codec: String, val mime: String, val lossy: Boolean)

    private val audio = linkedMapOf(
        "mp3" to AudioFormat("libmp3lame", "audio/mpeg", true),
        "m4a" to AudioFormat("aac", "audio/mp4", true),
        "ogg" to AudioFormat("libvorbis", "audio/ogg", true),
        "opus" to AudioFormat("libopus", "audio/ogg", true),
        "flac" to AudioFormat("flac", "audio/flac", false),
        "wav" to AudioFormat("pcm_s16le", "audio/wav", false),
    )

    val AUDIO_BITRATES = listOf(128, 192, 256, 320)
    /** Zero mantém a taxa da origem, salvo em Opus. */
    val SAMPLE_RATES = listOf(0, 44100, 48000)
    val VIDEO_HEIGHTS = listOf(1080, 720, 480)

    private val coverCapable = setOf("mp3", "m4a", "flac")
    private val videoMime = linkedMapOf(
        "mp4" to "video/mp4",
        "mkv" to "video/x-matroska",
        "webm" to "video/webm",
        "avi" to "video/x-msvideo",
        "mov" to "video/quicktime",
    )
    private val copyableVideo = mapOf(
        "mp4" to setOf("h264", "hevc", "av1", "mpeg4", "vp9"),
        "mov" to setOf("h264", "hevc", "mpeg4", "prores", "mjpeg"),
        "webm" to setOf("vp8", "vp9", "av1"),
        "avi" to setOf("h264", "mpeg4", "mjpeg", "msmpeg4v3", "mpeg2video"),
    )
    private val copyableAudio = mapOf(
        "mp4" to setOf("aac", "mp3", "ac3", "eac3", "opus", "alac", "flac"),
        "mov" to setOf("aac", "mp3", "ac3", "alac", "pcm_s16le", "pcm_s24le"),
        "webm" to setOf("vorbis", "opus"),
        "avi" to setOf("mp3", "ac3", "pcm_s16le"),
    )

    fun formats(mode: Mode): List<String> = when (mode) {
        Mode.AUDIO_TO_VIDEO -> listOf("mp4", "mkv", "webm")
        Mode.VIDEO_TO_VIDEO -> videoMime.keys.toList()
        Mode.AUDIO_TO_AUDIO, Mode.VIDEO_TO_AUDIO -> audio.keys.toList()
    }

    fun isLossy(format: String): Boolean = audio[format]?.lossy == true

    fun outputMime(options: Options): String =
        if (options.mode.target == Kind.AUDIO) audio.getValue(options.targetFormat).mime else videoMime.getValue(options.targetFormat)

    fun kind(name: String, mime: String? = null): Kind? {
        val type = mime.orEmpty().substringBefore(';').trim().lowercase()
        if (MediaTypes.isRemote(name) || MediaTypes.isPlaylistName(name, type)) return null
        val extension = MediaTypes.extensionOf(name)
        return when {
            type.startsWith("video/") -> Kind.VIDEO
            type.startsWith("audio/") -> Kind.AUDIO
            extension in MediaTypes.AUDIO_EXTENSIONS || extension in setOf("wma", "aiff", "aif", "ac3", "wv", "ape") -> Kind.AUDIO
            extension in MediaTypes.VIDEO_EXTENSIONS || extension in setOf("avi", "mpeg", "mpg", "flv", "wmv", "vob", "asf", "ogv", "rm", "rmvb", "3g2") -> Kind.VIDEO
            else -> null
        }
    }

    fun modes(kind: Kind): List<Mode> = Mode.entries.filter { it.source == kind }

    /**
     * Os caminhos são de arquivos locais criados pelo app (o resultado ainda não existe). Nunca
     * sobrescreve. Restringe os protocolos para que um arquivo não abra endereços pela internet.
     */
    fun arguments(options: Options, source: String, streams: List<Stream>, output: String, cover: String? = null): List<String> {
        require(source != output && (cover == null || cover != output)) { "Source and output must differ" }
        return when (options.mode) {
            Mode.VIDEO_TO_AUDIO, Mode.AUDIO_TO_AUDIO -> audioArguments(options, source, streams, output)
            Mode.AUDIO_TO_VIDEO -> stillVideoArguments(options, source, streams, output, cover.takeIf { options.useCover })
            Mode.VIDEO_TO_VIDEO -> videoArguments(options, source, streams, output)
        }
    }

    fun extractCoverArguments(source: String, stream: Stream, output: String): List<String> {
        require(stream.type == "video" && stream.attachedPicture && source != output)
        return base() + fileInput(source) + listOf("-map", "0:${stream.index}", "-frames:v", "1", output)
    }

    internal fun base(): List<String> = listOf(
        "-hide_banner", "-nostdin", "-n", "-loglevel", "error", "-nostats", "-progress", "pipe:1",
    )

    internal fun fileInput(path: String): List<String> = listOf("-protocol_whitelist", "file,pipe", "-i", path)

    private fun firstAudio(streams: List<Stream>): Stream =
        requireNotNull(streams.firstOrNull { it.type == "audio" }) { "No audio stream to convert" }

    private fun audioArguments(options: Options, source: String, streams: List<Stream>, output: String): List<String> = buildList {
        val spec = audio.getValue(options.targetFormat)
        addAll(base())
        addAll(fileInput(source))
        addAll(listOf("-map", "0:${firstAudio(streams).index}"))
        val picture = streams.firstOrNull { it.type == "video" && it.attachedPicture }
        if (options.mode == Mode.AUDIO_TO_AUDIO && options.targetFormat in coverCapable && picture != null) {
            val codec = if (picture.codec in setOf("mjpeg", "png")) "copy" else "mjpeg"
            addAll(listOf("-map", "0:${picture.index}", "-c:v", codec, "-disposition:v:0", "attached_pic"))
            if (options.targetFormat == "mp3") addAll(listOf("-id3v2_version", "3"))
        }
        addAll(listOf("-map_metadata", "0", "-c:a", spec.codec))
        if (spec.lossy) addAll(listOf("-b:a", "${options.bitrateKbps}k"))
        val sampleRate = if (options.targetFormat == "opus") 48000 else options.sampleRate
        if (sampleRate != 0) addAll(listOf("-ar", sampleRate.toString()))
        add(output)
    }

    private fun stillVideoArguments(
        options: Options, source: String, streams: List<Stream>, output: String, cover: String?,
    ): List<String> = buildList {
        val height = options.videoHeight
        val width = (height * 16.0 / 18).roundToInt() * 2
        val fps = "10"
        addAll(base())
        if (cover != null) {
            addAll(listOf("-loop", "1", "-framerate", fps))
            addAll(fileInput(cover))
        } else {
            addAll(listOf("-f", "lavfi", "-i", "color=c=black:s=${width}x$height:r=$fps"))
        }
        addAll(fileInput(source))
        addAll(listOf(
            "-map", "0:v:0", "-map", "1:${firstAudio(streams).index}", "-map_metadata", "1",
            "-vf", "scale=$width:$height:force_original_aspect_ratio=decrease," +
                "pad=$width:$height:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,format=yuv420p",
            "-r", fps,
        ))
        if (options.targetFormat == "webm") {
            addAll(listOf(
                "-c:v", "libvpx-vp9", "-crf", "35", "-b:v", "0", "-deadline", "realtime", "-cpu-used", "8",
                "-g", fps, "-c:a", "libopus", "-b:a", "160k",
            ))
        } else {
            addAll(listOf("-c:v", "libx264", "-tune", "stillimage", "-preset", "veryfast", "-crf", "23", "-g", fps, "-c:a", "aac", "-b:a", "192k"))
            if (options.targetFormat == "mp4") addAll(listOf("-movflags", "+faststart"))
        }
        addAll(listOf("-shortest", output))
    }

    /**
     * O codificador de vídeo das conversões para o contêiner [target]; [specifier] escolhe a
     * faixa de saída (":0", ":v:0").
     */
    internal fun videoEncoder(target: String, specifier: String): List<String> = if (target == "webm") {
        listOf("-c$specifier", "libvpx-vp9", "-crf$specifier", "32", "-b$specifier", "0", "-row-mt$specifier", "1")
    } else {
        listOf("-c$specifier", "libx264", "-crf$specifier", "20", "-preset$specifier", "medium", "-pix_fmt$specifier", "yuv420p")
    }

    private fun videoArguments(options: Options, source: String, streams: List<Stream>, output: String): List<String> = buildList {
        val target = options.targetFormat
        val videos = streams.filter { it.type == "video" && !it.attachedPicture }
        require(videos.isNotEmpty()) { "No video stream to convert" }
        val selected = videos + streams.filter { it.type == "audio" } +
            (if (target == "mkv") streams.filter { it.type == "subtitle" } else emptyList())
        addAll(base())
        addAll(fileInput(source))
        selected.forEachIndexed { index, stream ->
            val suffix = ":$index"
            addAll(listOf("-map", "0:${stream.index}"))
            val copy = target == "mkv" || when (stream.type) {
                "video" -> stream.codec in copyableVideo.getValue(target)
                "audio" -> stream.codec in copyableAudio.getValue(target)
                else -> false
            }
            when {
                copy -> {
                    addAll(listOf("-c$suffix", "copy"))
                    if (stream.codec == "hevc" && target in setOf("mp4", "mov")) {
                        addAll(listOf("-tag$suffix", "hvc1"))
                    }
                }
                stream.type == "video" -> addAll(videoEncoder(target, suffix))
                target == "webm" -> addAll(listOf("-c$suffix", "libopus", "-b$suffix", "128k"))
                target == "avi" -> addAll(listOf("-c$suffix", "libmp3lame", "-b$suffix", "192k"))
                else -> addAll(listOf("-c$suffix", "aac", "-b$suffix", "192k"))
            }
        }
        addAll(listOf("-map_metadata", "0"))
        if (target == "mp4" || target == "mov") addAll(listOf("-movflags", "+faststart"))
        add(output)
    }
}
