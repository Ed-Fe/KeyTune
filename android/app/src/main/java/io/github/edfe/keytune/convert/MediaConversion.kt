package io.github.edfe.keytune.convert

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import com.arthenica.ffmpegkit.FFmpegKit
import com.arthenica.ffmpegkit.FFmpegSession
import com.arthenica.ffmpegkit.FFprobeKit
import com.arthenica.ffmpegkit.ReturnCode
import io.github.edfe.keytune.core.ConversionPlan
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.util.Locale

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
        val root = File(context.cacheDir, "conversion").apply { mkdirs() }
        val work = File.createTempFile("job-", ".tmp", root)
        if (!work.delete() || !work.mkdir()) throw IOException("Could not create conversion workspace")
        try {
            onProgress(null)
            val extension = sourceName.substringAfterLast('.', "").takeIf { it.matches(Regex("[a-zA-Z0-9]{1,8}")) }
            val input = File(work, if (extension == null) "input" else "input.$extension")
            val resolver = context.contentResolver
            val body = resolver.openInputStream(source) ?: throw IOException("Could not open source")
            body.use { from -> input.outputStream().use { to -> copy(from, to) } }
            if (input.length() == 0L) throw IOException("The source is empty")

            val output = File(work, "result.${options.targetFormat}")
            renderLocal(input, output, options, onProgress)
            currentCoroutineContext().ensureActive()
            // O arquivo só aparece no destino depois de o FFmpeg terminar. A cópia, se falhar, é apagada.
            val stem = safeStem(sourceName)
            return@withContext if (destinationTree.scheme == "file") {
                savePrivate(context, destinationTree, stem, options.targetFormat, output)
            } else {
                saveDocument(context, destinationTree, source, stem, options.targetFormat, ConversionPlan.outputMime(options), output)
            }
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
        val media = probe(input)
        val cover = if (options.mode == ConversionPlan.Mode.AUDIO_TO_VIDEO && options.useCover) {
            media.streams.firstOrNull { it.attachedPicture }?.let { picture ->
                val target = File(output.parentFile, "cover.png")
                if (encode(ConversionPlan.extractCoverArguments(input.path, picture, target.path), null) {} &&
                    target.length() > 0
                ) target.path else null
            }
        } else null
        val args = ConversionPlan.arguments(options, input.path, media.streams, output.path, cover)
        if (!encode(args, media.durationMs, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not produce the selected format")
        }
    }

    /** Junta vídeo e áudio adaptativos sem recodificar. Nunca usa endereços da rede no FFmpeg. */
    internal suspend fun mergeDownload(video: File, audio: File, output: File, onProgress: (Int?) -> Unit) {
        val duration = probe(video).durationMs
        val args = listOf(
            "-hide_banner", "-nostdin", "-loglevel", "error", "-n",
            "-protocol_whitelist", "file,pipe", "-i", video.path,
            "-protocol_whitelist", "file,pipe", "-i", audio.path,
            "-map", "0:v:0", "-map", "1:a:0", "-c", "copy", output.path,
        )
        if (!encode(args, duration, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not join download streams")
        }
    }

    /** Guarda só o áudio de um fluxo progressivo, sem recodificar na opção Original. */
    internal suspend fun copyDownloadAudio(input: File, folder: File, onProgress: (Int?) -> Unit): File {
        val media = probe(input)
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
        if (!encode(args, media.durationMs, onProgress) || output.length() == 0L) {
            throw IOException("FFmpeg could not copy the original audio")
        }
        return output
    }

    /** Identifica o contêiner de uma origem que não informou formato pela URL ou MIME. */
    internal suspend fun detectAudioExtension(input: File): String {
        val media = probe(input)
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

    private data class Media(val streams: List<ConversionPlan.Stream>, val durationMs: Double?, val format: String)

    private suspend fun probe(input: File): Media {
        currentCoroutineContext().ensureActive()
        val session = FFprobeKit.executeWithArguments(
            arrayOf("-v", "error", "-protocol_whitelist", "file,pipe", "-show_streams", "-show_format", "-of", "json", input.path),
        )
        currentCoroutineContext().ensureActive()
        if (!ReturnCode.isSuccess(session.returnCode)) throw IOException("Could not inspect source tracks")
        val json = JSONObject(session.output)
        val streams = json.optJSONArray("streams") ?: throw IOException("No tracks in source")
        val items = (0 until streams.length()).mapNotNull { index ->
            val stream = streams.optJSONObject(index) ?: return@mapNotNull null
            val id = stream.optInt("index", -1)
            if (id < 0) return@mapNotNull null
            ConversionPlan.Stream(
                id, stream.optString("codec_type"), stream.optString("codec_name"),
                stream.optJSONObject("disposition")?.optInt("attached_pic") == 1,
            )
        }
        val duration = json.optJSONObject("format")?.optDouble("duration")
            ?.takeIf { it.isFinite() && it > 0.0 }?.times(1000)
        return Media(items, duration, json.optJSONObject("format")?.optString("format_name").orEmpty())
    }

    private suspend fun encode(arguments: List<String>, durationMs: Double?, onProgress: (Int?) -> Unit): Boolean {
        currentCoroutineContext().ensureActive()
        val completion = CompletableDeferred<FFmpegSession>()
        val session = FFmpegKit.executeWithArgumentsAsync(
            arguments.toTypedArray(),
            { completion.complete(it) },
            { _ -> },
            { statistics ->
                val percent = durationMs?.let { (statistics.time * 100.0 / it).toInt().coerceIn(0, 99) }
                onProgress(percent)
            },
        )
        try {
            return ReturnCode.isSuccess(completion.await().returnCode)
        } catch (cancelled: CancellationException) {
            FFmpegKit.cancel(session.sessionId)
            // O código nativo ainda pode estar fechando o arquivo. Só limpe depois que ele parar.
            withContext(NonCancellable) { completion.await() }
            throw cancelled
        }
    }

    private suspend fun savePrivate(context: Context, destination: Uri, stem: String, extension: String, media: File): String {
        val folder = File(destination.path ?: throw IOException("Missing output folder")).canonicalFile
        val roots = listOfNotNull(context.filesDir, context.getExternalFilesDir(null)).map { it.canonicalFile }
        if (!folder.isDirectory || roots.none { folder == it || folder.path.startsWith(it.path + File.separator) }) {
            throw IOException("Output folder is not in the app's writable storage")
        }
        var file: File? = null
        try {
            var number = 0
            while (file == null) {
                currentCoroutineContext().ensureActive()
                val name = withSuffix(stem, extension, number++)
                val candidate = File(folder, name)
                if (candidate.createNewFile()) file = candidate
            }
            val target = checkNotNull(file)
            media.inputStream().use { from -> target.outputStream().use { to -> copy(from, to) } }
            currentCoroutineContext().ensureActive()
            return target.name
        } catch (error: Exception) {
            file?.delete()
            throw error
        }
    }

    private suspend fun saveDocument(
        context: Context, destination: Uri, source: Uri, stem: String, extension: String, mime: String, media: File,
    ): String {
        if (!DocumentsContract.isTreeUri(destination)) throw IOException("Output folder is missing a document tree grant")
        val resolver = context.contentResolver
        val folder = if (DocumentsContract.isDocumentUri(context, destination)) destination
            else DocumentsContract.buildDocumentUriUsingTree(destination, DocumentsContract.getTreeDocumentId(destination))
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(folder, DocumentsContract.getDocumentId(folder))
        val column = DocumentsContract.Document.COLUMN_DISPLAY_NAME
        val existing = resolver.query(children, arrayOf(column), null, null, null)?.use { cursor ->
            buildSet<String> { while (cursor.moveToNext()) cursor.getString(0)?.let { add(it.lowercase(Locale.ROOT)) } }
        } ?: throw IOException("Could not list the output folder")
        var suffix = 0
        while (withSuffix(stem, extension, suffix).lowercase(Locale.ROOT) in existing) suffix++
        val requested = withSuffix(stem, extension, suffix)
        currentCoroutineContext().ensureActive()
        val uri = DocumentsContract.createDocument(resolver, folder, mime, requested)
            ?: throw IOException("Could not create the converted file")
        if (uri == source || (
                uri.authority == source.authority && DocumentsContract.isDocumentUri(context, source) &&
                    DocumentsContract.getDocumentId(uri) == DocumentsContract.getDocumentId(source)
            )
        ) throw IOException("Output provider returned the original document")
        try {
            val sink = resolver.openOutputStream(uri, "w") ?: throw IOException("Could not write the converted file")
            sink.use { to -> media.inputStream().use { from -> copy(from, to) } }
            currentCoroutineContext().ensureActive()
            return resolver.query(uri, arrayOf(column), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            } ?: requested
        } catch (error: Exception) {
            runCatching { DocumentsContract.deleteDocument(resolver, uri) }
            throw error
        }
    }

    private suspend fun copy(input: InputStream, output: OutputStream) {
        val state = currentCoroutineContext()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            state.ensureActive()
            val count = input.read(buffer)
            if (count < 0) return
            output.write(buffer, 0, count)
        }
    }

    private fun safeStem(name: String): String {
        val clean = name.substringBeforeLast('.').replace(Regex("[\\\\/:*?\"<>|\\x00-\\x1f]"), " ").trim().trim('.')
        var end = 0
        var bytes = 0
        // Reserve space for the suffix and extension on filesystems that limit UTF-8 bytes.
        while (end < clean.length) {
            val next = end + Character.charCount(clean.codePointAt(end))
            bytes += clean.substring(end, next).toByteArray(Charsets.UTF_8).size
            if (bytes > 220) break
            end = next
        }
        return clean.substring(0, end).trimEnd(' ', '.').ifEmpty { "KeyTune" }
    }

    private fun withSuffix(stem: String, extension: String, number: Int): String =
        if (number == 0) "$stem.$extension" else "$stem ($number).$extension"
}
