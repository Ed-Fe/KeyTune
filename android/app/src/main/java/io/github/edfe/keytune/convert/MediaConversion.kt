package io.github.edfe.keytune.convert

import android.content.Context
import android.net.Uri
import io.github.edfe.keytune.core.ConversionPlan
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/** Converte arquivos locais pelo FFmpeg, sem ler a árvore inteira nem sobrescrever a origem. */
object MediaConversion {
    suspend fun convert(
        context: Context,
        source: Uri,
        sourceName: String,
        options: ConversionPlan.Options,
        destinationTree: Uri,
        onProgress: (Int?) -> Unit,
    ): String = withContext(Dispatchers.IO) {
        require(source.scheme == "content" || source.scheme == "file")
        val work = FfmpegJobs.workspace(context, "conversion")
        try {
            onProgress(null)
            val input = FfmpegJobs.copySource(context, source, sourceName, work)
            val output = File(work, "result.${options.targetFormat}")
            renderLocal(input, output, options, onProgress)
            currentCoroutineContext().ensureActive()
            // O arquivo só aparece no destino depois de o FFmpeg terminar. A cópia, se falhar, é apagada.
            FfmpegJobs.save(
                context, destinationTree, source, FfmpegJobs.safeStem(sourceName), options.targetFormat,
                ConversionPlan.outputMime(options), output,
            )
        } catch (error: LinkageError) {
            throw IOException("The FFmpeg library could not load on this device", error)
        } finally {
            work.deleteRecursively()
        }
    }

    /** Fase local do conversor, reutilizada pelo download sem criar um segundo arquivo público. */
    internal suspend fun renderLocal(
        input: File, output: File, options: ConversionPlan.Options, onProgress: (Int?) -> Unit,
    ) {
        val media = FfmpegJobs.probe(input)
        val cover = if (options.mode == ConversionPlan.Mode.AUDIO_TO_VIDEO && options.useCover) {
            media.streams.firstOrNull { it.attachedPicture }?.let { picture ->
                val target = File(output.parentFile, "cover.png")
                if (FfmpegJobs.encode(ConversionPlan.extractCoverArguments(input.path, picture, target.path), null) {} &&
                    target.length() > 0
                ) target.path else null
            }
        } else null
        val args = ConversionPlan.arguments(options, input.path, media.streams, output.path, cover)
        if (!FfmpegJobs.encode(args, media.durationMs, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not produce the selected format")
        }
    }

    /** Junta vídeo e áudio adaptativos sem recodificar. Nunca usa endereços da rede no FFmpeg. */
    internal suspend fun mergeDownload(video: File, audio: File, output: File, onProgress: (Int?) -> Unit) {
        val duration = FfmpegJobs.probe(video).durationMs
        val args = listOf(
            "-hide_banner", "-nostdin", "-loglevel", "error", "-n",
            "-protocol_whitelist", "file,pipe", "-i", video.path,
            "-protocol_whitelist", "file,pipe", "-i", audio.path,
            "-map", "0:v:0", "-map", "1:a:0", "-c", "copy", output.path,
        )
        if (!FfmpegJobs.encode(args, duration, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not join download streams")
        }
    }

    /** O codec do áudio ("aac", "opus"...), ou null quando não dá para saber. */
    internal suspend fun audioCodec(input: File): String? = try {
        FfmpegJobs.probe(input).streams.firstOrNull { it.type == "audio" }?.codec
    } catch (exc: IOException) {
        null
    }

    /** Guarda só o áudio de um fluxo progressivo, sem recodificar na opção Original. */
    internal suspend fun copyDownloadAudio(input: File, folder: File, onProgress: (Int?) -> Unit): File {
        val media = FfmpegJobs.probe(input)
        val audio = media.streams.firstOrNull { it.type == "audio" }
            ?: throw IOException("The download has no audio track")
        val extension = when (audio.codec) {
            "aac", "alac" -> "m4a"
            "mp3" -> "mp3"
            "opus" -> "opus"
            "vorbis" -> "ogg"
            "flac" -> "flac"
            else -> "mka"
        }
        val output = File(folder, "original.$extension")
        val args = listOf(
            "-hide_banner", "-nostdin", "-loglevel", "error", "-n",
            "-protocol_whitelist", "file,pipe", "-i", input.path,
            "-map", "0:${audio.index}", "-c:a", "copy", output.path,
        )
        if (!FfmpegJobs.encode(args, media.durationMs, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not copy the original audio")
        }
        return output
    }

    /** Identifica o contêiner de uma origem que não informou formato pela URL ou MIME. */
    internal suspend fun detectAudioExtension(input: File): String {
        val media = FfmpegJobs.probe(input)
        val audio = media.streams.firstOrNull { it.type == "audio" }
            ?: throw IOException("The download has no audio track")
        val formats = media.format.split(',')
        return when {
            "mp3" in formats -> "mp3"
            "mp4" in formats || "m4a" in formats -> "m4a"
            "webm" in formats -> "webm"
            "ogg" in formats && audio.codec == "opus" -> "opus"
            "ogg" in formats -> "ogg"
            "flac" in formats -> "flac"
            "aac" in formats -> "aac"
            "wav" in formats -> "wav"
            else -> throw IOException("Unsupported original audio format")
        }
    }
}
