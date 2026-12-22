package io.github.edfe.keytune

import android.app.Application
import io.github.edfe.keytune.data.BookmarkStore
import io.github.edfe.keytune.data.PlaylistStore
import io.github.edfe.keytune.data.PodcastStore
import io.github.edfe.keytune.data.RadioFavoritesStore
import io.github.edfe.keytune.data.ResumeStore
import io.github.edfe.keytune.data.Settings
import io.github.edfe.keytune.keytube.KeyTubeStreams
import io.github.edfe.keytune.keytube.YouTubeMusicAccount
import io.github.edfe.keytune.library.LibraryRepository
import io.github.edfe.keytune.plugins.exec.PortablePluginWorkerProtocol
import io.github.edfe.keytune.podcasts.PodcastRepository
import io.github.edfe.keytune.radio.RadioBrowserClient

/**
 * Guarda os objetos que a interface e o serviço de reprodução dividem. Tudo roda
 * num processo só, então o serviço e as telas veem os mesmos marcadores e ajustes.
 */
class KeyTuneApp : Application() {
    val settings by lazy { Settings(this) }
    val bookmarks by lazy { BookmarkStore(filesDir) }
    val resume by lazy { ResumeStore(filesDir) }
    /** Onde cada playlist parou (a faixa e a posição), para "Tocar" voltar dali. */
    val playlistResume by lazy { io.github.edfe.keytune.data.PlaylistResumeStore(filesDir) }
    val libraryMarks by lazy { io.github.edfe.keytune.data.LibraryMarksStore(filesDir) }
    val smartPlaylists by lazy { io.github.edfe.keytune.data.SmartPlaylistStore(this) }
    val playlists by lazy { PlaylistStore(filesDir) }
    val radioFavorites by lazy { RadioFavoritesStore(filesDir) }
    val radioRecents by lazy { io.github.edfe.keytune.data.RadioRecentsStore(filesDir) }
    val podcastStore by lazy { PodcastStore(filesDir) }
    val podcastHistory by lazy { io.github.edfe.keytune.data.PodcastHistoryStore(filesDir) }
    val equalizerPresets by lazy { io.github.edfe.keytune.data.EqualizerPresetStore(filesDir) }
    val library by lazy { LibraryRepository(this, settings) }
    val radioBrowser by lazy { RadioBrowserClient() }
    val podcasts by lazy { PodcastRepository() }
    val keyTubeAccount by lazy { YouTubeMusicAccount(this) }
    val youTubeWeb by lazy { io.github.edfe.keytune.keytube.YouTubeWeb(keyTubeAccount) }
    val downloads by lazy { io.github.edfe.keytune.download.MediaDownloads(this) { keyTubeAccount.sessionCookie() } }

    override fun onCreate() {
        super.onCreate()
        // O processo isolado também cria a Application, mas não pode abrir os dados do app.
        if (!PortablePluginWorkerProtocol.hasHostPermissions(this)) return
        // Os cookies que sobraram num arquivo se o Android encerrou o app no meio de uma busca.
        val startedAt = System.currentTimeMillis()
        kotlin.concurrent.thread { io.github.edfe.keytune.net.YtDlpResolver.deleteCookieFiles(cacheDir, before = startedAt) }
        // As cores do papel de parede (Material You) no Android 12 ou mais novo; antes, as do tema.
        com.google.android.material.color.DynamicColors.applyToActivitiesIfAvailable(this)
        // O áudio do KeyTube usa a conta só quando o YouTube pede para confirmar que não é robô.
        KeyTubeStreams.session = { keyTubeAccount.sessionCookie() }
        io.github.edfe.keytune.keytube.KeyTubeDownloader.authUser = { keyTubeAccount.authUser }
        // O idioma e a região do conteúdo do YouTube, das Preferências.
        io.github.edfe.keytune.keytube.ContentLocale.configure(settings.keyTubeContentLanguage, settings.keyTubeContentRegion)
        // O áudio dos vídeos dublados vale também para o player, que roda no mesmo processo.
        io.github.edfe.keytune.core.AudioLanguage.preference = settings.youTubeAudioLanguage
    }
}
