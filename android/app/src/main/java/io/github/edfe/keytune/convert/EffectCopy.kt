package io.github.edfe.keytune.convert

import android.content.Context
import android.net.Uri
import io.github.edfe.keytune.core.EffectCopyPlan
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/**
 * Grava uma cópia de um arquivo local com os efeitos que o player usa agora
 * ([EffectCopyPlan]), no mesmo formato e com a mesma qualidade da origem, sem tocar nela.
 */
object EffectCopy {
    /**
     * Copia [source] para o cache, passa pelo FFmpeg e grava em [destinationTree] como
     * "<nome> ([suffix]).<extensão>", com " (1)" e assim por diante quando o nome já existe.
     * [suffix] e [title] vêm da tela (textos traduzidos); [title] nulo mantém o das tags.
     * [onProgress] recebe a porcentagem, ou nulo enquanto ela não é conhecida.
     *
     * Devolve o nome gravado. Lança [IOException] quando a origem não serve, o FFmpeg do
     * aparelho não tem o "rubberband" (para tom e velocidade) ou a gravação falha; nada fica
     * no destino nem no cache depois de uma falha ou de um cancelamento.
     */
    suspend fun save(
        context: Context,
        source: Uri,
        sourceName: String,
        effects: EffectCopyPlan.Effects,
        selected: Set<String>,
        suffix: String,
        title: String?,
        destinationTree: Uri,
        onProgress: (Int?) -> Unit,
    ): String = withContext(Dispatchers.IO) {
        require(source.scheme == "content" || source.scheme == "file")
        val work = FfmpegJobs.workspace(context, "effect-copy")
        try {
            onProgress(null)
            val input = FfmpegJobs.copySource(context, source, sourceName, work)
            val probe = FfmpegJobs.probe(input)
            val extension = EffectCopyPlan.outputExtension(sourceName, probe)
                ?: throw IOException("Unsupported source format: ${probe.format}")
            if (EffectCopyPlan.needsRubberband(effects, selected) && !FfmpegJobs.hasFilter(RUBBERBAND)) {
                throw IOException("This FFmpeg build has no rubberband filter, needed to change pitch or speed")
            }

            val output = File(work, "result.$extension")
            val args = try {
                EffectCopyPlan.arguments(input.path, output.path, probe, effects, selected, title)
            } catch (error: IllegalArgumentException) {
                throw IOException(error.message ?: "Cannot save this file with effects", error)
            }
            val duration = EffectCopyPlan.outputDurationMs(probe, effects, selected)
            if (!FfmpegJobs.encode(args, duration, onProgress) || output.length() == 0L) {
                throw IOException("FFmpeg could not save the copy with effects")
            }
            currentCoroutineContext().ensureActive()

            // O sufixo cabe no limite de bytes do nome junto com o nome da origem.
            val label = FfmpegJobs.safeName(suffix, SUFFIX_BYTES)
            val base = FfmpegJobs.safeStem(sourceName)
            val stem = if (label.isEmpty()) base else "${FfmpegJobs.safeName(base, STEM_BYTES)} ($label)"
            val mime = EffectCopyPlan.mime(extension, EffectCopyPlan.isVideo(extension, probe))
            FfmpegJobs.save(context, destinationTree, source, stem, extension, mime, output)
        } catch (error: LinkageError) {
            throw IOException("The FFmpeg library could not load on this device", error)
        } finally {
            work.deleteRecursively()
        }
    }

    private const val RUBBERBAND = "rubberband"
    private const val SUFFIX_BYTES = 60
    private const val STEM_BYTES = 220 - SUFFIX_BYTES - 3
}
