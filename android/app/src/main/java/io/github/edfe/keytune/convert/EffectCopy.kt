package io.github.edfe.keytune.convert

import android.content.Context
import android.net.Uri
import io.github.edfe.keytune.core.ConversionPlan
import io.github.edfe.keytune.core.EffectCopyPlan
import io.github.edfe.keytune.core.EffectCopyText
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
     * "<nome> (<sufixo>).<extensão>", com " (1)" e assim por diante quando o nome já existe.
     * O sufixo sai de [suffixOf] com os efeitos que entram de fato na cópia, decididos depois de
     * ler o arquivo (o ReplayGain depende das tags dele); o título é [sourceTitle] com o mesmo
     * sufixo, e nulo mantém o das tags. [onProgress] recebe a porcentagem, ou nulo enquanto ela
     * não é conhecida.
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
        sourceTitle: String?,
        suffixOf: (List<String>) -> String,
        destinationTree: Uri,
        onProgress: (Int?) -> Unit,
    ): String = withContext(Dispatchers.IO) {
        require(source.scheme == "content" || source.scheme == "file")
        val work = FfmpegJobs.workspace(context, "effect-copy")
        try {
            onProgress(null)
            val input = FfmpegJobs.copySource(context, source, sourceName, work)
            val probed = FfmpegJobs.probe(input)
            val probe = if (EffectCopyPlan.needsPictureBytes(probed)) {
                probed.copy(pictureBytes = FfmpegJobs.pictureBytes(input, probed))
            } else {
                probed
            }
            val extension = EffectCopyPlan.outputExtension(sourceName, probe)
                ?: throw IOException("Unsupported source format: ${probe.format}")
            if (EffectCopyPlan.needsRubberband(effects, selected) && !FfmpegJobs.hasFilter(RUBBERBAND)) {
                throw IOException("This FFmpeg build has no rubberband filter, needed to change pitch or speed")
            }
            val applied = EffectCopyPlan.applied(effects, selected, probe)
            if (applied.isEmpty()) throw IOException("No selected effect changes the sound")
            val suffix = suffixOf(applied)
            val title = EffectCopyText.title(sourceTitle, suffix)
            val cover = oggCover(input, extension, probe, work)
            val coverAttachment = matroskaCover(input, extension, probe, work)

            val output = File(work, "result.$extension")
            fun arguments(withCover: Boolean) = try {
                EffectCopyPlan.arguments(
                    input.path, output.path, probe, effects, selected, title,
                    cover.takeIf { withCover }, coverAttachment.takeIf { withCover },
                )
            } catch (error: IllegalArgumentException) {
                throw IOException(error.message ?: "Cannot save this file with effects", error)
            }
            val duration = EffectCopyPlan.outputDurationMs(probe, effects, selected)
            var saved = FfmpegJobs.encode(arguments(true), duration, onProgress) && output.length() > 0L
            if (!saved && (cover != null || coverAttachment != null)) {
                // A capa nas tags ou no anexo não deve custar a cópia: tenta de novo sem ela.
                currentCoroutineContext().ensureActive()
                output.delete()
                saved = FfmpegJobs.encode(arguments(false), duration, onProgress) && output.length() > 0L
            }
            if (!saved) throw IOException("FFmpeg could not save the copy with effects")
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

    /**
     * A capa de um Ogg (Vorbis ou Opus) para as tags da cópia: o FFmpeg a lê como faixa de
     * vídeo, mas não a grava de volta no Ogg, e a biblioteca de tags do app não lê Opus. Ela é
     * tirada para um arquivo e volta como METADATA_BLOCK_PICTURE. Nula sem capa ou se falhar.
     */
    private suspend fun oggCover(input: File, extension: String, probe: ConversionPlan.Probe, work: File): String? {
        val (picture, name) = EffectCopyPlan.coverFile(extension, probe) ?: return null
        val file = File(work, name)
        if (!FfmpegJobs.encode(EffectCopyPlan.coverExtraction(input.path, file.path, picture), null) { }) return null
        val data = file.takeIf { it.isFile }?.readBytes() ?: return null
        file.delete()
        return EffectCopyPlan.pictureBlock(data, png = name.endsWith(".png"), picture.width, picture.height)
    }

    /**
     * A capa de um Matroska para voltar como anexo da cópia, como no Windows: o FFmpeg lê o
     * anexo da imagem como uma faixa de vídeo, que copiada viraria um vídeo de verdade (e o
     * player abriria a saída de vídeo). Os bytes dela são copiados, como estão, para a pasta de
     * trabalho. Nula sem capa, fora do Matroska ou se falhar: aí a cópia sai sem a capa.
     */
    private suspend fun matroskaCover(
        input: File, extension: String, probe: ConversionPlan.Probe, work: File,
    ): EffectCopyPlan.CoverAttachment? {
        val picture = EffectCopyPlan.matroskaCover(extension, probe) ?: return null
        val file = File(work, "cover")
        if (!FfmpegJobs.encode(EffectCopyPlan.coverBytesExtraction(input.path, file.path, picture), null) { }) return null
        if (!file.isFile || file.length() == 0L) return null
        return EffectCopyPlan.coverAttachment(picture, file.path)
    }

    private const val RUBBERBAND = "rubberband"
    private const val SUFFIX_BYTES = 60
    private const val STEM_BYTES = 220 - SUFFIX_BYTES - 3
}
