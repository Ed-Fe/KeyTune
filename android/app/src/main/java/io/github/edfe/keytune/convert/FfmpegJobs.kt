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

/**
 * As partes comuns dos trabalhos com o FFmpeg ([MediaConversion], [EffectCopy]): a pasta de
 * trabalho no cache, a cópia da origem para ela, o FFprobe, o FFmpeg com progresso e
 * cancelamento, e a gravação do resultado no destino sem sobrescrever nada.
 */
internal object FfmpegJobs {
    /** Uma pasta nova e vazia em cache/[folder]; quem a pede a apaga no fim. */
    fun workspace(context: Context, folder: String): File {
        val root = File(context.cacheDir, folder).apply { mkdirs() }
        val work = File.createTempFile("job-", ".tmp", root)
        if (!work.delete() || !work.mkdir()) throw IOException("Could not create conversion workspace")
        return work
    }

    /** Copia [source] para [work], com a extensão de [sourceName] quando ela é simples. */
    suspend fun copySource(context: Context, source: Uri, sourceName: String, work: File): File {
        val extension = sourceName.substringAfterLast('.', "").takeIf { it.matches(Regex("[a-zA-Z0-9]{1,8}")) }
        val input = File(work, if (extension == null) "input" else "input.$extension")
        val body = context.contentResolver.openInputStream(source) ?: throw IOException("Could not open source")
        body.use { from -> input.outputStream().use { to -> copy(from, to) } }
        if (input.length() == 0L) throw IOException("The source is empty")
        return input
    }

    suspend fun probe(input: File): ConversionPlan.Probe {
        val json = probeJson(input, "-show_streams", "-show_format")
        val streams = json.optJSONArray("streams") ?: throw IOException("No tracks in source")
        val items = (0 until streams.length()).mapNotNull { index ->
            val stream = streams.optJSONObject(index) ?: return@mapNotNull null
            val id = stream.optInt("index", -1)
            if (id < 0) return@mapNotNull null
            ConversionPlan.Stream(
                id, stream.optString("codec_type"), stream.optString("codec_name"),
                stream.optJSONObject("disposition")?.optInt("attached_pic") == 1,
                sampleRate = stream.optString("sample_rate").toIntOrNull() ?: 0,
                bitRate = stream.optString("bit_rate").toLongOrNull() ?: 0,
                bitsPerSample = stream.optString("bits_per_raw_sample").toIntOrNull()
                    ?: stream.optInt("bits_per_sample", 0),
                sampleFormat = stream.optString("sample_fmt"),
                width = stream.optInt("width", 0),
                height = stream.optInt("height", 0),
                tags = tags(stream),
            )
        }
        val format = json.optJSONObject("format")
        val duration = format?.optDouble("duration")?.takeIf { it.isFinite() && it > 0.0 }?.times(1000)
        return ConversionPlan.Probe(
            items, duration, format?.optString("format_name").orEmpty(),
            format?.optString("bit_rate")?.toLongOrNull() ?: 0,
            sizeBytes = format?.optString("size")?.toLongOrNull() ?: 0,
            tags = tags(format),
        )
    }

    /**
     * Os bytes das capas embutidas (o pacote único de cada uma), para tirá-los do tamanho do
     * arquivo ao estimar a taxa de bits do áudio. Zero quando o FFprobe não os deu.
     */
    suspend fun pictureBytes(input: File, probe: ConversionPlan.Probe): Long {
        val pictures = probe.streams.filter { it.type == "video" && it.attachedPicture }.map { it.index }.toSet()
        val packets = try {
            probeJson(input, "-select_streams", "v", "-show_entries", "packet=stream_index,size").optJSONArray("packets")
        } catch (_: IOException) {
            null
        } ?: return 0
        return (0 until packets.length()).sumOf { index ->
            val packet = packets.optJSONObject(index)
            if (packet != null && packet.optInt("stream_index", -1) in pictures) packet.optString("size").toLongOrNull() ?: 0 else 0
        }
    }

    private suspend fun probeJson(input: File, vararg show: String): JSONObject {
        currentCoroutineContext().ensureActive()
        val session = FFprobeKit.executeWithArguments(
            arrayOf("-v", "error", "-protocol_whitelist", "file,pipe", *show, "-of", "json", input.path),
        )
        currentCoroutineContext().ensureActive()
        if (!ReturnCode.isSuccess(session.returnCode)) throw IOException("Could not inspect source tracks")
        return JSONObject(session.output)
    }

    /** As tags de um item do FFprobe, como pares (nome, valor). */
    private fun tags(item: JSONObject?): List<Pair<String, String>> {
        val tags = item?.optJSONObject("tags") ?: return emptyList()
        return tags.keys().asSequence().map { it to tags.optString(it) }.toList()
    }

    /**
     * Roda o FFmpeg com [arguments]. [durationMs] é a duração do resultado, para o progresso
     * (nulo: progresso desconhecido). Devolve se ele terminou bem.
     */
    suspend fun encode(arguments: List<String>, durationMs: Double?, onProgress: (Int?) -> Unit): Boolean {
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

    /** Se o FFmpeg do app tem o filtro [name] (a lista de "ffmpeg -filters"). */
    fun hasFilter(name: String): Boolean {
        val session = FFmpegKit.executeWithArguments(arrayOf("-hide_banner", "-filters"))
        // Cada linha: as marcas, o nome, a entrada e a saída (" TSC rubberband   A->A   ...").
        val names = session.output.orEmpty().lineSequence()
            .mapNotNull { line -> line.trim().split(Regex("\\s+")).getOrNull(1) }.toSet()
        if (ReturnCode.isSuccess(session.returnCode) && "anull" in names) return name in names
        // A lista não veio no registro da sessão: tenta o filtro num som curto de silêncio.
        val trial = FFmpegKit.executeWithArguments(
            arrayOf(
                "-hide_banner", "-nostdin", "-loglevel", "error", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
                "-t", "0.1", "-af", name, "-f", "null", "-",
            ),
        )
        return ReturnCode.isSuccess(trial.returnCode)
    }

    /**
     * Grava [media] no destino como "[stem].[extension]", ou "[stem] (1).[extension]" e assim por
     * diante se o nome já existe. [destinationTree] é uma árvore de documentos ou uma pasta do
     * próprio app (esquema "file"). Devolve o nome gravado.
     */
    suspend fun save(
        context: Context, destinationTree: Uri, source: Uri, stem: String, extension: String, mime: String, media: File,
    ): String = if (destinationTree.scheme == "file") {
        savePrivate(context, destinationTree, stem, extension, media)
    } else {
        saveDocument(context, destinationTree, source, stem, extension, mime, media)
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

    suspend fun copy(input: InputStream, output: OutputStream) {
        val state = currentCoroutineContext()
        val buffer = ByteArray(64 * 1024)
        while (true) {
            state.ensureActive()
            val count = input.read(buffer)
            if (count < 0) return
            output.write(buffer, 0, count)
        }
    }

    /** O nome de [name] sem a extensão, sem caracteres proibidos e curto o bastante para um sufixo. */
    fun safeStem(name: String): String = safeName(name.substringBeforeLast('.'), 220).ifEmpty { "KeyTune" }

    /** [text] sem caracteres proibidos em nomes de arquivo, com no máximo [maxBytes] bytes em UTF-8. */
    fun safeName(text: String, maxBytes: Int): String {
        val clean = text.replace(Regex("[\\\\/:*?\"<>|\\x00-\\x1f]"), " ").trim().trim('.')
        var end = 0
        var bytes = 0
        // Reserve space for the suffix and extension on filesystems that limit UTF-8 bytes.
        while (end < clean.length) {
            val next = end + Character.charCount(clean.codePointAt(end))
            bytes += clean.substring(end, next).toByteArray(Charsets.UTF_8).size
            if (bytes > maxBytes) break
            end = next
        }
        return clean.substring(0, end).trimEnd(' ', '.')
    }

    private fun withSuffix(stem: String, extension: String, number: Int): String =
        if (number == 0) "$stem.$extension" else "$stem ($number).$extension"
}
