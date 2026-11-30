package io.github.edfe.keytune.tags

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import io.github.edfe.keytune.core.MediaTypes
import io.github.edfe.keytune.core.TagRules
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException

/**
 * O editor de tags com os arquivos de verdade. Os arquivos da biblioteca chegam como
 * `content://` (o Android não dá o caminho), então cada um é copiado para o armazenamento
 * do app, editado com a [TagFiles], conferido e devolvido por cima do original. Se a volta
 * falha no meio, o original é gravado de novo.
 */
class TagEditing(private val context: Context) {
    /** Um arquivo a editar: o endereço e o nome que ele tem na pasta. */
    data class Target(val uri: Uri, val name: String) {
        val isTaggable: Boolean get() = uri.scheme == "content" && TagRules.isTaggable(name)
    }

    data class Loaded(val target: Target, val tags: TagRules.FileTags)

    /** O que a leitura deu: os arquivos lidos e os que não deu para ler, com o motivo. */
    data class LoadResult(val files: List<Loaded>, val failures: List<Pair<Target, TagFiles.Problem>>)

    data class SaveResult(val written: List<Target>, val failures: List<Pair<Target, TagFiles.Problem>>)

    private val folder: File get() = File(context.cacheDir, "tag-editor").apply { mkdirs() }

    /** Lê as tags de cada arquivo, na ordem; o id de cada um no plano é a posição dele. */
    fun load(targets: List<Target>): LoadResult {
        val files = mutableListOf<Loaded>()
        val failures = mutableListOf<Pair<Target, TagFiles.Problem>>()
        targets.forEachIndexed { index, target ->
            if (!target.isTaggable) {
                failures += target to TagFiles.Problem.UNSUPPORTED
                return@forEachIndexed
            }
            val copy = workFile(index, target, "read")
            try {
                copyIn(target.uri, copy)
                files += Loaded(target, TagFiles.read(copy, index.toString()))
            } catch (exc: TagFiles.TagFileException) {
                failures += target to exc.problem
            } catch (exc: IOException) {
                Log.d(TAG, "Could not read ${target.name}", exc)
                failures += target to TagFiles.Problem.DAMAGED
            } finally {
                copy.delete()
            }
        }
        return LoadResult(files, failures)
    }

    /** Se o app pode gravar em [uri]; abre para escrita sem escrever nada. */
    fun canWrite(uri: Uri): Boolean =
        try {
            context.contentResolver.openFileDescriptor(uri, "rw")?.use { true } ?: false
        } catch (exc: SecurityException) {
            false
        } catch (exc: IOException) {
            false
        } catch (exc: IllegalArgumentException) {
            false
        } catch (exc: UnsupportedOperationException) {
            false
        }

    /** Grava o plano, arquivo por arquivo; um arquivo que falha não impede os outros. */
    fun save(plan: List<Pair<Loaded, TagRules.Changes>>, onProgress: (done: Int, total: Int) -> Unit = { _, _ -> }): SaveResult {
        val written = mutableListOf<Target>()
        val failures = mutableListOf<Pair<Target, TagFiles.Problem>>()
        plan.forEachIndexed { index, (file, changes) ->
            onProgress(index, plan.size)
            try {
                write(index, file.target, changes)
                written += file.target
            } catch (exc: TagFiles.TagFileException) {
                Log.d(TAG, "Could not save ${file.target.name}", exc)
                failures += file.target to exc.problem
            }
        }
        folder.deleteRecursively()
        return SaveResult(written, failures)
    }

    fun cleanUp() {
        folder.deleteRecursively()
    }

    private fun write(index: Int, target: Target, changes: TagRules.Changes) {
        val original = workFile(index, target, "original")
        val edited = workFile(index, target, "edited")
        try {
            try {
                copyIn(target.uri, original)
            } catch (exc: IOException) {
                throw TagFiles.TagFileException(TagFiles.Problem.DAMAGED, exc)
            }
            original.copyTo(edited, overwrite = true)
            TagFiles.write(edited, changes)
            // Confere que o arquivo gravado ainda abre antes de pôr por cima do original.
            TagFiles.read(edited, target.name)
            try {
                copyOut(edited, target.uri)
            } catch (exc: SecurityException) {
                throw TagFiles.TagFileException(TagFiles.Problem.READ_ONLY, exc)
            } catch (exc: IOException) {
                restore(original, target)
                throw TagFiles.TagFileException(TagFiles.Problem.READ_ONLY, exc)
            }
        } finally {
            original.delete()
            edited.delete()
        }
    }

    private fun restore(original: File, target: Target) {
        try {
            copyOut(original, target.uri)
        } catch (exc: Exception) {
            Log.w(TAG, "Could not restore ${target.name}", exc)
        }
    }

    /** O arquivo de trabalho, com a extensão que a [TagFiles] conhece (.oga vira .ogg). */
    private fun workFile(index: Int, target: Target, kind: String): File {
        val extension = when (val ext = MediaTypes.extensionOf(target.name)) {
            "oga" -> "ogg"
            else -> ext
        }
        return File(folder, "$index-$kind.$extension")
    }

    private fun copyIn(uri: Uri, file: File) {
        try {
            val input = context.contentResolver.openInputStream(uri) ?: throw FileNotFoundException(uri.toString())
            input.use { source -> file.outputStream().use { source.copyTo(it) } }
        } catch (exc: SecurityException) {
            throw IOException(exc)
        }
    }

    private fun copyOut(file: File, uri: Uri) {
        // "wt" troca o arquivo inteiro; sem o "t", alguns provedores deixam o fim do antigo.
        val output = try {
            context.contentResolver.openOutputStream(uri, "wt")
        } catch (exc: IllegalArgumentException) {
            context.contentResolver.openOutputStream(uri, "w")
        } ?: throw FileNotFoundException(uri.toString())
        output.use { target -> file.inputStream().use { it.copyTo(target) } }
    }

    companion object {
        private const val TAG = "KeyTuneTags"

        /** O nome do arquivo de [uri], como a pasta mostra. */
        fun displayName(context: Context, uri: Uri): String {
            try {
                context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst()) cursor.getString(0)?.takeIf { it.isNotBlank() }?.let { return it }
                }
            } catch (exc: Exception) {
                Log.d(TAG, "Could not read the file name", exc)
            }
            return nameFromUri(uri)
        }

        /** O nome do arquivo pelo próprio endereço ("primary:Música/faixa.mp3" dá "faixa.mp3"). */
        fun nameFromUri(uri: Uri): String =
            Uri.decode(uri.toString().substringBefore('?').trimEnd('/')).substringAfterLast('/').substringAfterLast(':')

        /** Se um item do player é um arquivo cujas tags o editor aceita. */
        fun isTaggable(location: String?): Boolean {
            if (location.isNullOrEmpty() || !location.startsWith("content://")) return false
            return TagRules.isTaggable(nameFromUri(Uri.parse(location)))
        }
    }
}
