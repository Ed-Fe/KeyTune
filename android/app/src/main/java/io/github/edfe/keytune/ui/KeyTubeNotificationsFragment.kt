package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.NotificationsPage
import io.github.edfe.keytune.keytube.YouTubeNotification
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.Job

/**
 * As notificações da conta do YouTube (as do sino do site), como no Windows: as não lidas
 * dizem "não lida". Tocar numa notificação toca o vídeo dela e a marca como lida; as
 * ações abrem os comentários, marcam como lida e ocultam. Aberta do KeyTube, é uma pasta
 * como as da biblioteca: a Pasta acima no topo, o caminho no nome da lista, o som de pasta
 * aberta quando as notificações chegam e o de volta ao sair. Pelo aviso de notificações
 * novas, ela abre sozinha, como uma tela comum.
 */
class KeyTubeNotificationsFragment : ListScreen() {
    override val screenTitle: String get() = getString(R.string.keytube_yt_notifications)

    private var notifications: List<YouTubeNotification> = emptyList()
    private var nextToken: String? = null
    private var job: Job? = null

    /** Se o som de entrar na pasta ainda vai tocar, quando as notificações chegarem (uma vez só). */
    private var openCuePending = false

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        // Aberta como pasta, o Voltar (e a Pasta acima) a fecha com o som de volta.
        val nested = parentList != null
        setCanGoBack(nested)
        openCuePending = nested && savedInstanceState == null
        setHeading(nestedHeading(screenTitle))
        setActions(listOf(ScreenAction(getString(R.string.refresh)) { load(refresh = true) }))
        load(refresh = false)
    }

    override fun onBack() = closeNested()

    /** Carrega a primeira página; no Atualizar ([refresh]), o foco fica onde está, como nos episódios. */
    private fun load(refresh: Boolean) {
        job?.cancel()
        notifications = emptyList()
        nextToken = null
        showStatus(getString(R.string.loading))
        job = background(
            work = { app.youTubeWeb.notifications() },
            onError = { exc ->
                val message = getString(R.string.yt_notifications_failed) + " " + KeyTubeException.message(requireContext(), exc)
                showStatus(message)
                // Mesmo sem notificações, a pasta abriu: o som de entrar toca, e o Voltar sai com o de volta.
                playOpenCue()
                announce(message)
            },
        ) { page ->
            notifications = page.notifications
            nextToken = page.nextToken
            render(focusIndex = if (refresh) null else 0)
            playOpenCue()
            announce(getString(R.string.keytube_count, notifications.size))
        }
    }

    private fun playOpenCue() {
        if (!openCuePending) return
        openCuePending = false
        Cues.play(Cue.OPEN)
    }

    /** Só um aviso ([text]), depois da Pasta acima quando a lista foi aberta como pasta. */
    private fun showStatus(text: String) {
        val rows = nestedUpRow()?.let { up -> listOf(up, Row(id = "status", title = text)) }.orEmpty()
        showRows(rows, text)
    }

    /** Quantas linhas vêm antes das notificações: a Pasta acima, quando a lista foi aberta como pasta. */
    private val leadingCount: Int get() = if (parentList != null) 1 else 0

    private fun loadMore() {
        val token = nextToken ?: return
        val firstNew = notifications.size
        nextToken = null
        Cues.play(Cue.LOADING)
        render(focusIndex = null, loading = true)
        job = background(
            work = { app.youTubeWeb.moreNotifications(token) },
            onError = { exc ->
                nextToken = token
                render(focusIndex = null)
                announce(KeyTubeException.message(requireContext(), exc))
            },
        ) { page: NotificationsPage ->
            notifications = notifications + page.notifications
            nextToken = page.nextToken
            render(focusIndex = leadingCount + firstNew)
            announce(getString(R.string.keytube_more_loaded, page.notifications.size))
        }
    }

    private fun render(focusIndex: Int?, loading: Boolean = false) {
        val rows = (listOfNotNull(nestedUpRow()) + notifications.map(::rowFor)).toMutableList()
        val empty = getString(R.string.yt_notifications_none)
        // Na pasta sem notificações, o aviso fica depois da Pasta acima, como na biblioteca.
        if (notifications.isEmpty() && rows.isNotEmpty()) rows += Row(id = "status", title = empty)
        if (loading) {
            rows += Row(id = "more", title = getString(R.string.loading))
        } else if (nextToken != null) {
            rows += Row(
                id = "more",
                title = getString(R.string.keytube_load_more),
                clickLabel = getString(R.string.keytube_load_more),
                onClick = { loadMore() },
            )
        }
        showRows(rows, empty, focusIndex)
    }

    private fun rowFor(notification: YouTubeNotification): Row {
        val detail = listOfNotNull(
            notification.sent.takeIf { it.isNotEmpty() },
            getString(R.string.yt_notification_unread).takeIf { !notification.read },
        ).joinToString(". ")
        return Row(
            id = notification.id,
            title = notification.message,
            detail = detail,
            clickLabel = if (notification.videoId != null) getString(R.string.play) else null,
            onClick = notification.videoId?.let { { play(notification) } },
            actions = buildList {
                notification.videoId?.let { videoId ->
                    add(RowAction(getString(R.string.play)) { play(notification) })
                    add(RowAction(getString(if (notification.commentId != null) R.string.yt_notification_conversation else R.string.comments_open)) {
                        CommentsFragment.openVideo(main, videoId, notification.message)
                    })
                }
                if (!notification.read && notification.readToken != null) {
                    add(RowAction(getString(R.string.yt_notification_mark_read)) { markRead(notification, announceIt = true) })
                }
                if (notification.hideToken != null) {
                    add(RowAction(getString(R.string.yt_notification_hide)) { hide(notification) })
                }
            },
        )
    }

    private fun play(notification: YouTubeNotification) {
        val videoId = notification.videoId ?: return
        val media = MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = notification.message, videoId = videoId)) ?: return
        main.hub.play(listOf(media), 0)
        announce(getString(R.string.keytube_opening, notification.message))
        if (!notification.read && notification.readToken != null) markRead(notification, announceIt = false)
    }

    private fun markRead(notification: YouTubeNotification, announceIt: Boolean) {
        background(
            work = { app.youTubeWeb.markNotificationRead(notification) },
            onError = {
                // Ao abrir a notificação, marcar como lida é um detalhe: só o pedido da pessoa tem som e aviso.
                if (announceIt) {
                    Cues.play(requireContext(), Cue.FAILURE)
                    announce(getString(R.string.yt_notification_mark_read_failed), AnnounceKind.ERRORS)
                }
            },
        ) {
            replace(notification, notification.copy(read = true))
            if (announceIt) {
                Cues.play(requireContext(), Cue.SUCCESS)
                announce(getString(R.string.yt_notification_marked_read), AnnounceKind.CONFIRMATIONS)
            }
        }
    }

    private fun hide(notification: YouTubeNotification) {
        background(
            work = { app.youTubeWeb.hideNotification(notification) },
            onError = { exc ->
                Cues.play(requireContext(), Cue.FAILURE)
                announce(getString(R.string.yt_notification_hide_failed) + " " + KeyTubeException.message(requireContext(), exc), AnnounceKind.ERRORS)
            },
        ) {
            // Pelo id: marcada como lida enquanto isto corria, ela já é outra cópia na lista.
            val index = notifications.indexOfFirst { it.id == notification.id }
            notifications = notifications.filterNot { it.id == notification.id }
            // Sem a última notificação, o foco vai para o aviso de lista vazia, depois da Pasta acima.
            // (Se ela já tinha saído da lista, numa atualização, o foco fica onde está.)
            val focus = index.coerceAtMost(notifications.lastIndex).takeIf { it >= 0 }?.plus(leadingCount)
            render(focusIndex = if (index < 0) null else focus ?: leadingCount)
            Cues.play(requireContext(), Cue.SUCCESS)
            announce(getString(R.string.yt_notification_hidden), AnnounceKind.CONFIRMATIONS)
        }
    }

    private fun replace(old: YouTubeNotification, new: YouTubeNotification) {
        val index = notifications.indexOfFirst { it.id == old.id }
        if (index < 0 || !isViewReady) return
        notifications = notifications.toMutableList().also { it[index] = new }
        replaceRow(rowFor(new))
    }

    companion object {
        /** [parent] é a lista do KeyTube de onde as notificações foram abertas como pasta; sem ela (o aviso de notificações novas), é uma tela só. */
        fun create(parent: ParentList? = null) = KeyTubeNotificationsFragment().apply {
            arguments = parent?.putInto(Bundle())
        }
    }
}
