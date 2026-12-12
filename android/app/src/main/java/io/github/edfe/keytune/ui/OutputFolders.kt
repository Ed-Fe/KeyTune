package io.github.edfe.keytune.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import io.github.edfe.keytune.R
import java.io.File

/**
 * A pasta de saída dos trabalhos do FFmpeg (a conversão e a cópia com os efeitos atuais): o
 * seletor de pastas do Android, as permissões de gravar que ele deu e a pasta do arquivo
 * original, quando o KeyTune pode gravar nela.
 */
internal object OutputFolders {
    /** As opções da conversão; a última "Outra pasta" fica nelas e vale também para a cópia com efeitos. */
    const val PREFERENCES = "media_conversion"
    const val KEY_TREE = "tree"

    /** O seletor de pastas, aberto em [initial] quando há uma. */
    fun pickerIntent(initial: Uri?): Intent {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or Intent.FLAG_GRANT_PREFIX_URI_PERMISSION,
        )
        if (initial != null) intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, initial)
        return intent
    }

    /**
     * Guarda a permissão da pasta [tree] que o seletor devolveu em [data]. Devolve false quando
     * ele não deu permissão de gravar.
     */
    fun keepGrant(context: Context, data: Intent, tree: Uri): Boolean {
        val flags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        if (flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION == 0) return false
        // Só as duas constantes que o takePersistableUriPermission aceita (o lint confere).
        val keep = if (flags and Intent.FLAG_GRANT_READ_URI_PERMISSION != 0) {
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        } else {
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        }
        runCatching { context.contentResolver.takePersistableUriPermission(tree, keep) }
        return true
    }

    /** O nome curto da pasta, para mostrar. */
    fun label(context: Context, tree: Uri): String = runCatching {
        DocumentsContract.getTreeDocumentId(tree).substringAfterLast('/').substringAfterLast(':').ifBlank {
            context.getString(R.string.conversion_folder_selected)
        }
    }.getOrDefault(context.getString(R.string.conversion_folder_selected))

    /** As pastas em que o app guardou permissão de gravar. */
    fun writableTrees(context: Context): List<Uri> = context.contentResolver.persistedUriPermissions
        .filter { it.isWritePermission }.map { it.uri }

    /** Onde o seletor abre para pedir a pasta do arquivo original, quando ela é conhecida. */
    fun originalFolder(source: ConversionInput): Uri? =
        source.parentId?.let { DocumentsContract.buildDocumentUri(ConversionInput.EXTERNAL, it) }

    /**
     * A pasta do próprio arquivo, quando o KeyTune pode gravar nela: uma pasta do app, ou uma
     * pasta coberta por um dos [grants] do seletor. Null quando não pode.
     */
    fun sameFolder(context: Context, source: ConversionInput, grants: List<Uri>): Uri? {
        if (source.uri.scheme == "file") {
            val allowed = runCatching {
                val parent = source.uri.path?.let { File(it).canonicalFile.parentFile } ?: return@runCatching null
                val roots = listOfNotNull(context.filesDir, context.getExternalFilesDir(null))
                Uri.fromFile(parent).takeIf {
                    roots.any { root ->
                        val directory = root.canonicalPath
                        parent.path == directory || parent.path.startsWith("$directory${File.separator}")
                    }
                }
            }.getOrNull()
            if (allowed != null) return allowed
        }
        return source.parentId?.let { ConversionInput.writableFolder(context, it, grants) }
    }
}
