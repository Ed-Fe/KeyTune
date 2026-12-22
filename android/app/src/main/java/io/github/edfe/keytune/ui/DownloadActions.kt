package io.github.edfe.keytune.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.media3.common.MediaItem
import com.google.android.material.dialog.MaterialAlertDialogBuilder
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.DownloadFilename
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.download.MediaDownloads
import io.github.edfe.keytune.playback.Cues

/**
 * Os pedidos de download das telas: o Baixar de uma faixa (o menu dela e o `Ctrl+Shift+B`)
 * e o Baixar tudo de uma lista, como no Windows. Pedir de novo o que já está na fila não o
 * repete: diz o andamento e oferece cancelar.
 */
object DownloadActions {
    private const val NOTIFICATION_PERMISSION_REQUEST = 4303

    private fun app(window: MainActivity): KeyTuneApp = window.applicationContext as KeyTuneApp

    /** Baixa uma mídia; se ela já está baixando ou na fila, diz como ela está e pergunta se cancela. */
    fun request(window: MainActivity, request: MediaDownloads.Request) {
        val downloads = app(window).downloads
        val position = downloads.positionOf(request)
        if (position != null) {
            offerCancel(window, request, position)
            return
        }
        val options = DownloadOptionsDialog.defaultsWithoutPrompt(window, videoAllowed = request.videoAllowed)
        if (options == null) {
            DownloadOptionsDialog.show(window, DownloadOptionsDialog.Job(listOf(request), null))
        } else {
            askNotificationsOnce(window)
            downloads.enqueue(request.copy(options = options))
        }
    }

    /** Como o Windows ao apertar `Ctrl+Shift+B` durante o download: o andamento e "Deseja cancelar o download?". */
    private fun offerCancel(window: MainActivity, request: MediaDownloads.Request, position: MediaDownloads.Position) {
        val (title, state) = when (position) {
            is MediaDownloads.Position.Downloading -> position.title to (
                position.step ?: position.percent?.let { window.getString(R.string.download_state_percent, it) }
                    ?: window.getString(R.string.download_state)
                )
            is MediaDownloads.Position.Waiting -> position.title to (
                if (position.ahead > 0) window.getString(R.string.download_state_waiting, position.ahead)
                else window.getString(R.string.download_state_next)
                )
        }
        MaterialAlertDialogBuilder(window)
            .setTitle(title)
            .setMessage(state + "\n\n" + window.getString(R.string.download_cancel_ask))
            .setPositiveButton(R.string.download_cancel_one) { _, _ -> app(window).downloads.cancel(request) }
            .setNegativeButton(R.string.download_keep, null)
            .show()
        // O som da pergunta de confirmação, como no Windows (o Dialogs.confirm toca o mesmo).
        Cues.play(window, Cue.QUESTION)
    }

    /**
     * O Baixar tudo de uma lista ([listName]: o álbum, a playlist, o podcast): só o que dá para
     * baixar (KeyTube e episódios de podcast), numa subpasta com o nome da lista. Pergunta antes,
     * como o Windows, com quantos itens e a pasta.
     */
    fun requestAll(window: MainActivity, items: List<MediaItem?>, listName: String) {
        val candidates = items.mapIndexedNotNull { index, item ->
            item?.let(MediaDownloads::requestOf)?.copy(
                playlistPosition = DownloadFilename.PlaylistPosition(listName, index + 1, items.size),
            )
        }
        val requests = candidates.distinctBy { it.key }
        if (requests.isEmpty()) {
            window.announce(window.getString(R.string.download_all_none))
            return
        }
        val ignored = items.size - candidates.size
        DownloadOptionsDialog.show(window, DownloadOptionsDialog.Job(requests, listName, ignored))
    }

    /**
     * A ação de tentar de novo as que falharam, com quantas são; vazia sem falhas. Com
     * [listName], só as do "Baixar tudo" dessa lista.
     */
    internal fun failedActions(window: MainActivity, listName: String?): List<ScreenAction> {
        val folder = listName?.let { DownloadNames.folderName(it) ?: return emptyList() }
        val count = app(window).downloads.failed.entries(folder).size
        if (count == 0) return emptyList()
        return listOf(ScreenAction(window.getString(R.string.download_failed_action, count)) { showFailed(window, folder) })
    }

    /** As que falharam, com o motivo e uma caixa cada, todas marcadas: baixar de novo ou tirar da lista. */
    private fun showFailed(window: MainActivity, folder: String?) {
        val downloads = app(window).downloads
        val entries = downloads.failed.entries(folder)
            .sortedWith(compareBy({ it.request.folder.orEmpty() }, { it.request.playlistPosition?.index ?: 0 }))
        if (entries.isEmpty()) {
            window.announce(window.getString(R.string.download_failed_none))
            return
        }
        val checked = BooleanArray(entries.size) { true }
        val labels = entries.map { (request, reason) ->
            "${DownloadNames.baseName(request.artist, request.title)}\n${reason.replaceFirstChar(Char::uppercase)}"
        }
        fun chosen() = entries.filterIndexed { index, _ -> checked[index] }.map { it.request }
            .also { if (it.isEmpty()) window.announce(window.getString(R.string.download_failed_unchecked)) }
        MaterialAlertDialogBuilder(window)
            .setTitle(R.string.download_failed_title)
            .setMultiChoiceItems(labels.toTypedArray(), checked) { _, index, on -> checked[index] = on }
            .setPositiveButton(R.string.download_failed_retry) { _, _ ->
                val requests = chosen()
                if (requests.isNotEmpty()) {
                    askNotificationsOnce(window)
                    downloads.retry(requests)
                    if (requests.size > 1) window.window.decorView.post { window.openDownloadProgress() }
                }
            }
            .setNeutralButton(R.string.download_failed_forget) { _, _ ->
                val requests = chosen()
                if (requests.isNotEmpty()) {
                    downloads.failed.remove(requests.mapNotNull { it.key }.toSet())
                    window.announce(window.getString(R.string.download_failed_forgotten, requests.size), AnnounceKind.CONFIRMATIONS)
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /**
     * No Android 13 em diante, a notificação do andamento (com o Cancelar) pede permissão.
     * Pede uma vez só, no primeiro download; recusada, o download segue sem ela.
     */
    internal fun askNotificationsOnce(window: MainActivity) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val settings = app(window).settings
        if (settings.downloadNotificationsAsked) return
        if (window.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        settings.downloadNotificationsAsked = true
        window.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), NOTIFICATION_PERMISSION_REQUEST)
    }
}
