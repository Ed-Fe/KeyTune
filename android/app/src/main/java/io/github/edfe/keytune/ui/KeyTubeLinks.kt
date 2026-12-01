package io.github.edfe.keytune.ui

import android.content.Intent
import io.github.edfe.keytune.R
import io.github.edfe.keytune.keytube.KeyTubeItem
import io.github.edfe.keytune.keytube.YouTubeLinks
import io.github.edfe.keytune.playback.MediaItems

/**
 * O que um link do YouTube abre no KeyTube, colado no "Abrir link" ou vindo de outro app
 * (um link tocado no navegador ou compartilhado com o KeyTune), como no Windows: o vídeo
 * toca, a playlist abre na lista do KeyTube e o canal abre o canal.
 */
object KeyTubeLinks {
    private val FIRST_LINK = Regex("https?://\\S+", RegexOption.IGNORE_CASE)

    /**
     * Abre [link]. Vindo de outro app ([fromOtherApp]), um vídeo dentro de uma playlist toca
     * só o vídeo, como no Windows; colado no KeyTube, abre a playlist.
     */
    fun open(main: MainActivity, link: String, fromOtherApp: Boolean = false) {
        val videoId = if (fromOtherApp) YouTubeLinks.videoId(link) else null
        val target = videoId?.let { YouTubeLinks.Target.Video(it) } ?: YouTubeLinks.target(link)
        when (target) {
            is YouTubeLinks.Target.Playlist -> main.push(
                KeyTubeListFragment.create(
                    KeyTubeItem(kind = KeyTubeItem.Kind.PLAYLIST, title = main.getString(R.string.keytube_link_playlist), openRef = target.url),
                ),
            )
            is YouTubeLinks.Target.Channel -> main.push(
                KeyTubeListFragment.create(
                    KeyTubeItem(kind = KeyTubeItem.Kind.CHANNEL, title = main.getString(R.string.keytube_link_channel), openRef = target.url),
                ),
            )
            is YouTubeLinks.Target.Video -> {
                val title = main.getString(R.string.keytube_link_video, target.videoId)
                val media = MediaItems.keyTube(KeyTubeItem(kind = KeyTubeItem.Kind.VIDEO, title = title, videoId = target.videoId)) ?: return
                main.hub.play(listOf(media), 0)
                main.announce(main.getString(R.string.keytube_opening, title))
            }
            null -> main.announce(main.getString(if (fromOtherApp) R.string.yt_link_not_youtube else R.string.keytube_link_invalid))
        }
    }

    /**
     * O link que outro app mandou: um link do YouTube aberto (`VIEW`) ou um texto
     * compartilhado (`SEND`). `null` quando a intent não traz link nenhum.
     */
    fun linkOf(intent: Intent?): String? {
        intent ?: return null
        return when (intent.action) {
            Intent.ACTION_VIEW -> intent.dataString?.takeIf { it.isNotBlank() }
            Intent.ACTION_SEND -> {
                val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
                if (text.isEmpty()) null else FIRST_LINK.find(text)?.value ?: text
            }
            else -> null
        }
    }
}
