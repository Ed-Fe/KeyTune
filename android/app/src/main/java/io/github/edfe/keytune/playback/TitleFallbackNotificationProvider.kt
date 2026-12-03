package io.github.edfe.keytune.playback

import androidx.annotation.OptIn
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSessionService

/**
 * Na notificação, o nome do arquivo entra quando a mídia não tem título nas tags;
 * sem isso, uma faixa sem tags apareceria sem nome.
 */
@OptIn(UnstableApi::class)
internal class TitleFallbackNotificationProvider(service: MediaSessionService) : DefaultMediaNotificationProvider(service) {
    override fun getNotificationContentTitle(metadata: MediaMetadata): CharSequence? =
        metadata.title ?: metadata.displayTitle ?: metadata.station
}
