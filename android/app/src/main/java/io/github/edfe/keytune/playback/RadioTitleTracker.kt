package io.github.edfe.keytune.playback

import android.content.Context
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.RadioStreamTitle
import io.github.edfe.keytune.data.Settings

/**
 * A música que a rádio atual diz que está tocando (o título ICY do stream, já limpo). Como no
 * Windows, o nome da estação continua o mesmo e a música aparece ao lado dele, na notificação
 * e no anúncio de status (S); a troca é falada pelo locutor ou pelo leitor de tela.
 */
internal class RadioTitleTracker(
    private val context: Context,
    private val player: Player,
    private val settings: Settings,
    private val announcer: TrackAnnouncer,
    private val notice: (String) -> Unit,
    private val changed: () -> Unit,
    /** Avisa a sessão (telas, notificação, relógio) de que a linha da música mudou. */
    private val metadataChanged: () -> Unit,
) {
    /** A música de agora, ou vazio. */
    var title = ""
        private set

    /** O stream da rádio mudou de título (ICY). */
    fun onTitle(raw: String?) {
        val item = player.currentMediaItem ?: return
        if (!MediaItems.isLiveRadio(item.mediaMetadata)) return
        val station = stationName(item)
        val clean = RadioStreamTitle.clean(raw, item.localConfiguration?.uri?.toString() ?: item.mediaId, station)
        if (clean == title) return
        title = clean
        metadataChanged()
        if (clean.isEmpty()) {
            changed()
            return
        }
        if (settings.announcerEnabled) {
            // Com o locutor, a música da rádio é falada por ele, como a troca de faixa.
            AnnouncerPhrases.trackOf(null, null, clean)?.let { track ->
                announcer.announce(track) { player.playWhenReady && player.currentMediaItem?.mediaId == item.mediaId }
            }
            changed()
        } else {
            notice(context.getString(R.string.radio_now_playing, station, clean))
        }
    }

    /** Outra mídia começou: a música da rádio anterior sai. */
    fun clear() {
        if (title.isEmpty()) return
        title = ""
        metadataChanged()
    }

    private fun stationName(item: MediaItem): String =
        (item.mediaMetadata.station ?: item.mediaMetadata.title ?: item.mediaMetadata.displayTitle)?.toString().orEmpty()
}
