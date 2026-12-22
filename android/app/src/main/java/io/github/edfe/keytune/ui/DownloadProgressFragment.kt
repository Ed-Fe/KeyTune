package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.DownloadNames
import io.github.edfe.keytune.download.DownloadList
import io.github.edfe.keytune.download.stepText

/**
 * O andamento dos downloads: uma linha por música, com a situação de cada uma. Abre com o "Baixar
 * tudo" e volta pela notificação. As linhas mudam no lugar, sem tirar o foco de onde está.
 */
class DownloadProgressFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.download_screen_title)
    private val downloads get() = app.downloads
    private val changed: () -> Unit = { if (isViewReady && !isHidden) refresh() }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        refresh()
    }

    override fun onStart() {
        super.onStart()
        downloads.itemsListeners += changed
        refresh()
    }

    /** Outra tela cobriu esta e saiu: o que mudou enquanto isso aparece agora. */
    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (!hidden && isViewReady) refresh()
    }

    override fun onStop() {
        downloads.itemsListeners -= changed
        super.onStop()
    }

    private var busy: Boolean? = null

    private fun refresh() {
        val items = downloads.items
        val done = items.count { it.state == DownloadList.State.DONE }
        val failed = items.count { it.state == DownloadList.State.FAILED }
        setHeading(
            getString(R.string.download_screen_summary, done, items.size) +
                if (failed > 0) " " + getString(R.string.download_screen_summary_failed, failed) else "",
        )
        if (busy != downloads.isBusy) {
            busy = downloads.isBusy
            setActions(
                listOfNotNull(
                    ScreenAction(getString(R.string.download_cancel_all)) { downloads.cancelAll() }.takeIf { downloads.isBusy },
                    failedDownloadsAction(),
                    findAction(),
                ),
            )
        }
        showRows(items.mapIndexed(::row), getString(R.string.download_screen_empty))
    }

    private fun row(index: Int, item: DownloadList.Item): Row {
        val request = item.request
        val detail = when (item.state) {
            DownloadList.State.WAITING -> getString(R.string.download_item_waiting)
            DownloadList.State.ACTIVE -> downloads.status?.stepText(requireContext()) ?: getString(R.string.download_step_preparing)
            DownloadList.State.DONE -> getString(R.string.download_item_done)
            DownloadList.State.FAILED -> getString(R.string.download_item_failed, item.reason)
            DownloadList.State.CANCELLED -> getString(R.string.download_item_cancelled)
        }
        val (label, click) = when (item.state) {
            DownloadList.State.WAITING, DownloadList.State.ACTIVE ->
                getString(R.string.download_cancel_one) to { DownloadActions.request(main, request) }
            DownloadList.State.FAILED, DownloadList.State.CANCELLED ->
                getString(R.string.download_item_retry) to { downloads.retry(listOf(request)) }
            DownloadList.State.DONE -> null to null
        }
        return Row(
            id = request.key.orEmpty(),
            title = "${index + 1}. ${DownloadNames.baseName(request.artist, request.title)}",
            detail = detail,
            clickLabel = label,
            onClick = click,
        )
    }
}
