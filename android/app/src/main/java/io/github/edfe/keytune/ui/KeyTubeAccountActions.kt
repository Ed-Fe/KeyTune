package io.github.edfe.keytune.ui

import android.util.Log
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.MediaItem
import io.github.edfe.keytune.KeyTuneApp
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.keytube.KeyTubeException
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.playback.Cues
import io.github.edfe.keytune.playback.MediaItems
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * O que o KeyTune para Windows faz com uma música do YouTube na conta: Iniciar rádio
 * desta faixa (`Ctrl+R`), Curtir e Não gostei no YouTube Music, Adicionar à playlist do
 * YouTube Music (com Criar nova playlist) e Excluir playlist do YouTube Music. Vale para
 * qualquer faixa do YouTube, em qualquer lista (a fila, as playlists do app, o KeyTube).
 * A rádio não precisa de conta; o resto só aparece com ela conectada.
 */
object KeyTubeAccountActions {
    private fun account(window: MainActivity): YouTubeMusicAccount = (window.applicationContext as KeyTuneApp).keyTubeAccount

    /** O id do vídeo de um item do player, quando ele é do YouTube. */
    fun videoIdOf(item: MediaItem): String? =
        YouTubeLinks.videoId(item.requestMetadata.mediaUri?.toString() ?: item.mediaId)
            ?: YouTubeLinks.videoId(item.mediaId)

    private fun nameOf(window: MainActivity, item: MediaItem): String =
        MediaItems.label(item.mediaMetadata).ifEmpty { window.getString(R.string.untitled) }

    /** As ações do menu de uma faixa do YouTube; vazio para o resto. */
    fun rowActions(window: MainActivity, item: MediaItem): List<RowAction> {
        val videoId = videoIdOf(item) ?: return emptyList()
        val name = nameOf(window, item)
        return buildList {
            add(RowAction(window.getString(R.string.yt_radio_start)) { startRadio(window, item) })
            if (account(window).isSignedIn) {
                add(RowAction(window.getString(R.string.yt_like)) {
                    rateItem(window, item, YouTubeMusicAccount.Like.LIKE)
                })
                add(RowAction(window.getString(R.string.yt_rate)) { chooseOtherRating(window, item) })
                add(RowAction(window.getString(R.string.yt_add_to_playlist)) {
                    addToPlaylist(window, listOf(videoId), name)
                })
                add(RowAction(window.getString(R.string.yt_watch_later_save)) { saveToWatchLater(window, videoId, name) })
            }
            // Comentários e chat se leem sem conta; escrever neles pede a conta.
            add(RowAction(window.getString(R.string.comments_open)) { CommentsFragment.openVideo(window, videoId, name) })
            if (MediaItems.isLiveStream(item)) {
                add(RowAction(window.getString(R.string.live_chat_open)) { LiveChatFragment.open(window, videoId, name) })
            }
            addAll(YouTubeVideoActions.rowActions(window, videoId, name))
        }
    }

    /** Toca a faixa e, depois dela, a rádio do YouTube Music, como o `Ctrl+R` do Windows. */
    fun startRadio(window: MainActivity, item: MediaItem) {
        val videoId = videoIdOf(item)
        if (videoId == null) {
            window.announce(window.getString(R.string.yt_radio_not_youtube))
            return
        }
        val name = nameOf(window, item)
        window.announce(window.getString(R.string.yt_radio_loading, name), AnnounceKind.PROGRESS)
        run(window, work = { account(window).radio(videoId).items }) { found ->
            val radio = found.mapNotNull(MediaItems::keyTube)
            if (radio.isEmpty()) {
                window.announce(window.getString(R.string.yt_radio_empty, name))
                return@run
            }
            val seed = MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.SONG, title = name, artist = item.mediaMetadata.artist?.toString().orEmpty(), videoId = videoId))
            window.hub.play(listOfNotNull(seed) + radio, 0)
            window.announce(window.getString(R.string.yt_radio_started, name, radio.size))
        }
    }

    /** Não gostei e remover ficam juntos; Curtir é uma ação direta no menu. */
    fun chooseOtherRating(window: MainActivity, item: MediaItem, current: Boolean = false) {
        val videoId = accountVideoId(window, item, R.string.yt_sign_in_to_rate) ?: return
        val name = nameOf(window, item)
        val choices = listOf(
            YouTubeMusicAccount.Like.DISLIKE to R.string.yt_dislike,
            YouTubeMusicAccount.Like.REMOVE to R.string.yt_remove_rating,
        )
        Dialogs.choose(window, window.getString(R.string.yt_rate), choices.map { window.getString(it.second) }) { index ->
            rate(window, videoId, name, choices[index].first, current)
        }
    }

    /**
     * Manda a avaliação e fala o resultado. Para o que está tocando ([current]), o Não gostei
     * passa para a próxima faixa, como no Windows, se ela ainda é a mesma.
     */
    private fun rate(window: MainActivity, videoId: String, name: String, like: YouTubeMusicAccount.Like, current: Boolean) {
        run(window, work = { account(window).rate(videoId, like) }) {
            Cues.play(if (like == YouTubeMusicAccount.Like.LIKE) Cue.LIKE else Cue.UNLIKE)
            window.announce(
                window.getString(
                    when (like) {
                        YouTubeMusicAccount.Like.LIKE -> R.string.yt_liked
                        YouTubeMusicAccount.Like.DISLIKE -> R.string.yt_disliked
                        YouTubeMusicAccount.Like.REMOVE -> R.string.yt_rating_removed
                    },
                    name,
                ),
            )
            if (current && like == YouTubeMusicAccount.Like.DISLIKE) {
                window.hub.run { player ->
                    val still = player.currentMediaItem?.let { videoIdOf(it) } == videoId
                    if (still && player.hasNextMediaItem()) player.seekToNextMediaItem()
                }
            }
        }
    }

    // --- O que está tocando (Mais opções do player e teclado) ------------------------

    /**
     * O id do vídeo de [item] quando dá para usar a conta nele; senão fala por que não (não é
     * do YouTube, ou falta conectar a conta: [signInMessage]) e devolve null.
     */
    private fun accountVideoId(window: MainActivity, item: MediaItem, signInMessage: Int): String? {
        val videoId = videoIdOf(item)
        when {
            videoId == null -> window.announce(window.getString(R.string.yt_current_not_youtube), AnnounceKind.ERRORS)
            !account(window).isSignedIn -> window.announce(window.getString(signInMessage), AnnounceKind.ERRORS)
            else -> return videoId
        }
        return null
    }

    private fun rateItem(window: MainActivity, item: MediaItem, like: YouTubeMusicAccount.Like, current: Boolean = false) {
        val videoId = accountVideoId(window, item, R.string.yt_sign_in_to_rate) ?: return
        rate(window, videoId, nameOf(window, item), like, current)
    }

    /** Curtir ou Não gostei no que está tocando, como o `Ctrl+L` e o `Ctrl+Shift+L` do Windows. */
    fun rateCurrent(window: MainActivity, item: MediaItem, like: YouTubeMusicAccount.Like) =
        rateItem(window, item, like, current = true)

    /** Adicionar à playlist do YouTube Music o que está tocando, como o `Ctrl+Shift+A` do Windows. */
    fun addCurrentToPlaylist(window: MainActivity, item: MediaItem) {
        val videoId = accountVideoId(window, item, R.string.yt_sign_in_to_add) ?: return
        addToPlaylist(window, listOf(videoId), nameOf(window, item))
    }

    /**
     * Pergunta em qual playlist da conta pôr [videoIds] ([what] é o nome falado no fim),
     * com "Criar nova playlist..." primeiro, como no Windows.
     */
    fun addToPlaylist(window: MainActivity, videoIds: List<String>, what: String) {
        if (videoIds.isEmpty()) {
            window.announce(window.getString(R.string.playlist_nothing_to_play))
            return
        }
        window.announce(window.getString(R.string.loading), AnnounceKind.PROGRESS)
        run(window, work = { account(window).editablePlaylists() }) { playlists ->
            val options = listOf(window.getString(R.string.yt_new_playlist)) + playlists.map { it.title }
            Dialogs.choose(window, window.getString(R.string.yt_add_to_playlist), options) { index ->
                if (index == 0) {
                    createPlaylist(window, videoIds)
                    return@choose
                }
                val playlist = playlists[index - 1]
                val ref = playlist.openRef ?: return@choose
                run(window, work = { account(window).addToPlaylist(ref, videoIds) }) {
                    Cues.play(Cue.SUCCESS)
                    window.announce(window.getString(R.string.yt_added_to_playlist, what, playlist.title), AnnounceKind.CONFIRMATIONS)
                }
            }
        }
    }

    private fun createPlaylist(window: MainActivity, videoIds: List<String>) {
        Dialogs.askText(window, window.getString(R.string.yt_create_playlist), window.getString(R.string.yt_playlist_name)) { title ->
            val privacy = listOf(
                YouTubeMusicAccount.PRIVATE to R.string.yt_privacy_private,
                YouTubeMusicAccount.UNLISTED to R.string.yt_privacy_unlisted,
                YouTubeMusicAccount.PUBLIC to R.string.yt_privacy_public,
            )
            Dialogs.choose(window, window.getString(R.string.yt_privacy), privacy.map { window.getString(it.second) }, checked = 0) { index ->
                run(window, work = { account(window).createPlaylist(title, privacy[index].first, videoIds) }) {
                    Cues.play(Cue.SUCCESS)
                    window.announce(window.getString(R.string.yt_playlist_created, title), AnnounceKind.CONFIRMATIONS)
                }
            }
        }
    }

    /** Põe o vídeo no Assistir mais tarde da conta do YouTube, como no Windows. */
    private fun saveToWatchLater(window: MainActivity, videoId: String, name: String) {
        run(window, work = { (window.applicationContext as KeyTuneApp).youTubeWeb.addToWatchLater(videoId) }) {
            Cues.play(Cue.SUCCESS)
            window.announce(window.getString(R.string.yt_watch_later_saved, name), AnnounceKind.CONFIRMATIONS)
        }
    }

    /** Exclui uma playlist da conta, depois de confirmar; [onDeleted] tira a linha da tela. */
    fun deletePlaylist(window: MainActivity, playlist: KeyTubeItem, onDeleted: () -> Unit) {
        val ref = playlist.openRef ?: return
        Dialogs.confirm(
            window,
            window.getString(R.string.yt_delete_playlist),
            window.getString(R.string.yt_delete_playlist_message, playlist.title),
            window.getString(R.string.yt_delete),
        ) {
            run(window, work = { account(window).deletePlaylist(ref) }) {
                onDeleted()
                Cues.play(Cue.SUCCESS)
                window.announce(window.getString(R.string.yt_playlist_deleted, playlist.title), AnnounceKind.CONFIRMATIONS)
            }
        }
    }

    /** Se a playlist é uma das da conta que dá para excluir (as Curtidas não). */
    fun isOwnPlaylist(item: KeyTubeItem): Boolean =
        item.kind == KeyTubeItem.Kind.PLAYLIST && item.openRef?.startsWith("VL") == true && item.openRef != "VLLM"

    /** Roda [work] fora da linha principal e fala o erro do jeito do KeyTube. */
    private fun <T> run(window: MainActivity, work: () -> T, onResult: (T) -> Unit) {
        window.lifecycleScope.launch {
            val result = try {
                withContext(Dispatchers.IO) { work() }
            } catch (exc: Exception) {
                if (exc is CancellationException) throw exc
                Log.w("KeyTuneUi", "YouTube Music action failed", exc)
                Cues.play(Cue.FAILURE)
                window.announce(KeyTubeException.message(window, exc), AnnounceKind.ERRORS)
                return@launch
            }
            onResult(result)
        }
    }
}
