package io.github.edfe.keytune.data

import android.content.Context
import androidx.core.content.edit
import io.github.edfe.keytune.BuildConfig
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.Announcements
import io.github.edfe.keytune.core.AnnouncerPhrases
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.AudioEffects
import io.github.edfe.keytune.core.AudioLanguage
import io.github.edfe.keytune.core.AutoDj
import io.github.edfe.keytune.core.CatalogRegions
import io.github.edfe.keytune.core.Cue
import io.github.edfe.keytune.core.CueRules
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.EffectiveAutoDj
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.LibrarySort
import io.github.edfe.keytune.core.PlaybackModes
import io.github.edfe.keytune.core.RepeatModes
import io.github.edfe.keytune.core.ResumePolicy
import io.github.edfe.keytune.core.Shortcuts
import io.github.edfe.keytune.core.StartScreens
import io.github.edfe.keytune.core.UpdateChannels
import io.github.edfe.keytune.keytube.SponsorBlockSegments
import java.util.Locale

/** Os ajustes que duram entre uma vez e outra que o app é aberto. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("keytune", Context.MODE_PRIVATE)

    var skipSilence: Boolean
        get() = prefs.getBoolean(KEY_SKIP_SILENCE, false)
        set(value) = prefs.edit { putBoolean(KEY_SKIP_SILENCE, value) }

    var resumeLongMedia: Boolean
        get() = prefs.getBoolean(KEY_RESUME, true)
        set(value) = prefs.edit { putBoolean(KEY_RESUME, value) }

    /** Só mídias com pelo menos estes minutos guardam a posição, como no Windows. */
    var resumeMinimumMinutes: Int
        get() = prefs.getInt(KEY_RESUME_MINUTES, ResumePolicy.DEFAULT_MINUTES).coerceIn(ResumePolicy.MIN_MINUTES, ResumePolicy.MAX_MINUTES)
        set(value) = prefs.edit { putInt(KEY_RESUME_MINUTES, value.coerceIn(ResumePolicy.MIN_MINUTES, ResumePolicy.MAX_MINUTES)) }

    /** A margem do começo e do fim em que a posição não é guardada, em segundos. */
    var resumeEdgeSeconds: Int
        get() = prefs.getInt(KEY_RESUME_EDGE, ResumePolicy.DEFAULT_EDGE_SECONDS).coerceIn(ResumePolicy.MIN_EDGE_SECONDS, ResumePolicy.MAX_EDGE_SECONDS)
        set(value) = prefs.edit { putInt(KEY_RESUME_EDGE, value.coerceIn(ResumePolicy.MIN_EDGE_SECONDS, ResumePolicy.MAX_EDGE_SECONDS)) }

    /** O histórico local de reprodução, como `smart_library_history_enabled` no Windows. */
    var historyEnabled: Boolean
        get() = prefs.getBoolean(KEY_HISTORY_ENABLED, true)
        set(value) = prefs.edit { putBoolean(KEY_HISTORY_ENABLED, value) }

    /** Quantas reproduções o histórico guarda, como `smart_library_history_limit` no Windows. */
    var historyLimit: Int
        get() = prefs.getInt(KEY_HISTORY_LIMIT, LibraryMarks.DEFAULT_HISTORY_LIMIT)
            .coerceIn(LibraryMarks.MIN_HISTORY_LIMIT, LibraryMarks.MAX_HISTORY_LIMIT)
        set(value) = prefs.edit {
            putInt(KEY_HISTORY_LIMIT, value.coerceIn(LibraryMarks.MIN_HISTORY_LIMIT, LibraryMarks.MAX_HISTORY_LIMIT))
        }

    var speed: Float
        get() = prefs.getFloat(KEY_SPEED, 1f).coerceIn(MIN_SPEED, MAX_SPEED)
        set(value) = prefs.edit { putFloat(KEY_SPEED, value.coerceIn(MIN_SPEED, MAX_SPEED)) }

    /** O tom em semitons, de -12 a +12, como no Windows: muda sem mudar a velocidade. */
    var pitchSemitones: Int
        get() = prefs.getInt(KEY_PITCH, 0).coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX)
        set(value) = prefs.edit { putInt(KEY_PITCH, value.coerceIn(Shortcuts.PITCH_MIN, Shortcuts.PITCH_MAX)) }

    var repeatMode: Int
        get() = prefs.getInt(KEY_REPEAT, 0)
        set(value) = prefs.edit { putInt(KEY_REPEAT, value) }

    /** "Tocar apenas esta faixa", o quarto modo de repetição do Windows: ao fim da faixa, para. */
    var repeatStop: Boolean
        get() = prefs.getBoolean(KEY_REPEAT_STOP, false)
        set(value) = prefs.edit { putBoolean(KEY_REPEAT_STOP, value) }

    /** A reprodução automática do Windows (`autoplay_next`): desligada, o que você escolhe toca até o fim e para. */
    var autoplayNext: Boolean
        get() = prefs.getBoolean(KEY_AUTOPLAY_NEXT, true)
        set(value) = prefs.edit { putBoolean(KEY_AUTOPLAY_NEXT, value) }

    var shuffle: Boolean
        get() = prefs.getBoolean(KEY_SHUFFLE, false)
        set(value) = prefs.edit { putBoolean(KEY_SHUFFLE, value) }

    /** O passo de voltar e avançar, de 1 a 120 segundos, como `seek_step_seconds` no Windows. */
    var seekStepSeconds: Int
        get() = prefs.getInt(KEY_SEEK_STEP, DEFAULT_SEEK_STEP).coerceIn(MIN_SEEK_STEP, MAX_SEEK_STEP)
        set(value) = prefs.edit { putInt(KEY_SEEK_STEP, value.coerceIn(MIN_SEEK_STEP, MAX_SEEK_STEP)) }

    /**
     * A ordem aleatória com que começa uma lista nova que não é playlist salva (uma pasta, um
     * álbum, uma busca, um podcast, um arquivo aberto), como `shuffle_new_playlists` no Windows.
     */
    var shuffleNewLists: Boolean
        get() = prefs.getBoolean(KEY_SHUFFLE_NEW_LISTS, false)
        set(value) = prefs.edit { putBoolean(KEY_SHUFFLE_NEW_LISTS, value) }

    /** A repetição dessas listas novas, um dos [RepeatModes], como `repeat_mode_new_playlists` no Windows. */
    var repeatNewLists: Int
        get() = prefs.getInt(KEY_REPEAT_NEW_LISTS, RepeatModes.OFF).takeIf { it in RepeatModes.ORDER } ?: RepeatModes.OFF
        set(value) = prefs.edit { putInt(KEY_REPEAT_NEW_LISTS, value.takeIf { it in RepeatModes.ORDER } ?: RepeatModes.OFF) }

    /** O crossfade entre faixas, em segundos; 0 desliga, como no Windows. */
    var crossfadeSeconds: Int
        get() = prefs.getInt(KEY_CROSSFADE, 0).coerceIn(0, CrossfadeCurve.MAX_SECONDS)
        set(value) = prefs.edit { putInt(KEY_CROSSFADE, value.coerceIn(0, CrossfadeCurve.MAX_SECONDS)) }

    /** Se o crossfade vale também ao avançar ou voltar de faixa pelos controles. */
    var crossfadeOnManualChange: Boolean
        get() = prefs.getBoolean(KEY_CROSSFADE_MANUAL, false)
        set(value) = prefs.edit { putBoolean(KEY_CROSSFADE_MANUAL, value) }

    var libraryRoot: String?
        get() = prefs.getString(KEY_LIBRARY_ROOT, null)
        set(value) = prefs.edit { putString(KEY_LIBRARY_ROOT, value) }

    /** O país das rádios; vazio ou nulo segue o país do aparelho. */
    var radioCountry: String?
        get() = prefs.getString(KEY_RADIO_COUNTRY, null)
        set(value) = prefs.edit { putString(KEY_RADIO_COUNTRY, value) }

    /** O país dos podcasts; vazio segue o país das rádios, como `podcast_country_code` no Windows. */
    var podcastCountry: String
        get() = prefs.getString(KEY_PODCAST_COUNTRY, null).orEmpty()
        set(value) = prefs.edit { putString(KEY_PODCAST_COUNTRY, value.trim().uppercase(Locale.ROOT)) }

    fun effectiveRadioCountry(): String = CatalogRegions.radio(radioCountry, Locale.getDefault().country)

    fun effectivePodcastCountry(): String = CatalogRegions.podcasts(podcastCountry, effectiveRadioCountry())

    var equalizerEnabled: Boolean
        get() = prefs.getBoolean(KEY_EQ_ENABLED, false)
        set(value) = prefs.edit { putBoolean(KEY_EQ_ENABLED, value) }

    /** O id do preset, como no Windows: "builtin:flat" ou "custom:" e o id do personalizado. */
    var equalizerPresetId: String
        get() = EqualizerCurves.normalizeId(prefs.getString(KEY_EQ_PRESET, null))
        set(value) = prefs.edit { putString(KEY_EQ_PRESET, EqualizerCurves.normalizeId(value)) }

    /** O compressor: "off", "light", "strong" ou "night", como no Windows. */
    var audioCompressorMode: String
        get() = AudioDynamics.normalizeCompressorMode(prefs.getString(KEY_COMPRESSOR, null))
        set(value) = prefs.edit { putString(KEY_COMPRESSOR, AudioDynamics.normalizeCompressorMode(value)) }

    /** O ReplayGain: "off", "track" ou "album", como no Windows. */
    var audioReplayGainMode: String
        get() = AudioDynamics.normalizeReplayGainMode(prefs.getString(KEY_REPLAYGAIN, null))
        set(value) = prefs.edit { putString(KEY_REPLAYGAIN, AudioDynamics.normalizeReplayGainMode(value)) }

    /** O efeito especial: "none", "8d", "hall" ou "cinema", como `audio_effect` no Windows. */
    var audioEffect: String
        get() = AudioEffects.normalize(prefs.getString(KEY_EFFECT, null))
        set(value) = prefs.edit { putString(KEY_EFFECT, AudioEffects.normalize(value)) }

    /** A normalização de volume, como `audio_normalization_enabled` no Windows. */
    var audioNormalization: Boolean
        get() = prefs.getBoolean(KEY_NORMALIZATION, false)
        set(value) = prefs.edit { putBoolean(KEY_NORMALIZATION, value) }

    /** O AutoDJ, como `autodj_enabled`, `autodj_profile`, `autodj_beats` e os efeitos no Windows. */
    var autoDjEnabled: Boolean
        get() = prefs.getBoolean(KEY_AUTODJ, false)
        set(value) = prefs.edit { putBoolean(KEY_AUTODJ, value) }

    var autoDjProfile: String
        get() = AutoDj.normalizeProfile(prefs.getString(KEY_AUTODJ_PROFILE, null)) ?: AutoDj.DEFAULT_PROFILE
        set(value) = prefs.edit { putString(KEY_AUTODJ_PROFILE, AutoDj.normalizeProfile(value) ?: AutoDj.DEFAULT_PROFILE) }

    var autoDjBeats: Int
        get() = AutoDj.normalizeBeats(prefs.getInt(KEY_AUTODJ_BEATS, AutoDj.DEFAULT_BEATS)) ?: AutoDj.DEFAULT_BEATS
        set(value) = prefs.edit { putInt(KEY_AUTODJ_BEATS, AutoDj.normalizeBeats(value) ?: AutoDj.DEFAULT_BEATS) }

    var autoDjTransitionSounds: Boolean
        get() = prefs.getBoolean(KEY_AUTODJ_SOUNDS, false)
        set(value) = prefs.edit { putBoolean(KEY_AUTODJ_SOUNDS, value) }

    /** O AutoDJ e o crossfade das Preferências, antes do que cada playlist muda para si. */
    val autoDj: EffectiveAutoDj
        get() = EffectiveAutoDj(autoDjEnabled, autoDjProfile, autoDjBeats, autoDjTransitionSounds, crossfadeSeconds)

    /** O tipo da busca do KeyTube: um nome de [io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind]. */
    var keyTubeSearchKind: String
        get() = prefs.getString(KEY_KEYTUBE_KIND, null) ?: "SONGS"
        set(value) = prefs.edit { putString(KEY_KEYTUBE_KIND, value) }

    /** O idioma do conteúdo do YouTube; vazio segue o aparelho, como `youtube_content_language` no Windows. */
    var keyTubeContentLanguage: String
        get() = prefs.getString(KEY_KEYTUBE_LANGUAGE, null).orEmpty()
        set(value) = prefs.edit { putString(KEY_KEYTUBE_LANGUAGE, value) }

    /** O país do conteúdo do YouTube; vazio é automático, como `youtube_content_region` no Windows. */
    var keyTubeContentRegion: String
        get() = prefs.getString(KEY_KEYTUBE_REGION, null).orEmpty()
        set(value) = prefs.edit { putString(KEY_KEYTUBE_REGION, value) }

    /** A rádio do YouTube Music quando a fila acaba numa faixa do KeyTube, como no Windows. */
    var keyTubeAutoplayRelated: Boolean
        get() = prefs.getBoolean(KEY_KEYTUBE_AUTOPLAY, false)
        set(value) = prefs.edit { putBoolean(KEY_KEYTUBE_AUTOPLAY, value) }

    /** De quantos em quantos minutos olhar as notificações da conta; 0 nunca. Padrão 15, como no Windows. */
    var keyTubeNotificationMinutes: Int
        get() = prefs.getInt(KEY_KEYTUBE_NOTIFY, DEFAULT_KEYTUBE_NOTIFY).takeIf { it in KEYTUBE_NOTIFY_CHOICES } ?: DEFAULT_KEYTUBE_NOTIFY
        set(value) = prefs.edit { putInt(KEY_KEYTUBE_NOTIFY, value.takeIf { it in KEYTUBE_NOTIFY_CHOICES } ?: DEFAULT_KEYTUBE_NOTIFY) }

    /** Se o app já pediu, no primeiro download, a permissão de mostrar a notificação do andamento (Android 13 em diante). */
    var downloadNotificationsAsked: Boolean
        get() = prefs.getBoolean(KEY_DOWNLOAD_NOTIFICATIONS_ASKED, false)
        set(value) = prefs.edit { putBoolean(KEY_DOWNLOAD_NOTIFICATIONS_ASKED, value) }

    /**
     * O canal das atualizações: "stable" ou "alpha", como `update_channel` no Windows. Sem um
     * canal guardado, uma versão alfa fica no alfa e as outras no estável.
     */
    var updateChannel: String
        get() = UpdateChannels.storedChannel(prefs.getString(KEY_UPDATE_CHANNEL, null), BuildConfig.VERSION_NAME)
        set(value) = prefs.edit { putString(KEY_UPDATE_CHANNEL, UpdateChannels.normalizeChannel(value)) }

    /** Na tela de letras, se o TalkBack fala cada linha da letra sincronizada quando ela começa. */
    var lyricsReadCurrentLine: Boolean
        get() = prefs.getBoolean(KEY_LYRICS_READ_LINE, false)
        set(value) = prefs.edit { putBoolean(KEY_LYRICS_READ_LINE, value) }

    /** Pôr o que tocou do YouTube no histórico da conta, como `youtube_music_save_history` no Windows. */
    var youTubeSaveHistory: Boolean
        get() = prefs.getBoolean(KEY_YOUTUBE_HISTORY, true)
        set(value) = prefs.edit { putBoolean(KEY_YOUTUBE_HISTORY, value) }

    /** SponsorBlock: pular (ou só avisar) os trechos marcados pela comunidade, desligado por padrão. */
    var sponsorBlockEnabled: Boolean
        get() = prefs.getBoolean(KEY_SPONSORBLOCK, false)
        set(value) = prefs.edit { putBoolean(KEY_SPONSORBLOCK, value) }

    /** [SponsorBlockSegments.MODE_SKIP] ou [SponsorBlockSegments.MODE_NOTIFY]. */
    var sponsorBlockMode: String
        get() = prefs.getString(KEY_SPONSORBLOCK_MODE, null)?.takeIf { it in SponsorBlockSegments.MODES } ?: SponsorBlockSegments.MODE_SKIP
        set(value) = prefs.edit { putString(KEY_SPONSORBLOCK_MODE, value.takeIf { it in SponsorBlockSegments.MODES } ?: SponsorBlockSegments.MODE_SKIP) }

    /** As categorias de trecho que valem, na ordem das Preferências. */
    var sponsorBlockCategories: List<String>
        get() {
            val stored = prefs.getString(KEY_SPONSORBLOCK_CATEGORIES, null) ?: return SponsorBlockSegments.DEFAULT_CATEGORIES
            return SponsorBlockSegments.normalize(stored.split(',').filter { it.isNotBlank() })
        }
        set(value) = prefs.edit { putString(KEY_SPONSORBLOCK_CATEGORIES, SponsorBlockSegments.normalize(value).joinToString(",")) }

    /** Ajudar o SponsorBlock: enviar trechos, votar e contar os pulos. */
    var sponsorBlockContribute: Boolean
        get() = prefs.getBoolean(KEY_SPONSORBLOCK_CONTRIBUTE, false)
        set(value) = prefs.edit { putBoolean(KEY_SPONSORBLOCK_CONTRIBUTE, value) }

    /** O id privado de quem envia e vota; criado na primeira vez que é preciso. */
    val sponsorBlockUserId: String
        get() = synchronized(this) {
            prefs.getString(KEY_SPONSORBLOCK_USER, null)?.takeIf { it.isNotBlank() }
                ?: SponsorBlockSegments.newUserId().also { id -> prefs.edit { putString(KEY_SPONSORBLOCK_USER, id) } }
        }

    /**
     * O "Áudio dos vídeos dublados", como `youtube_audio_language` no Windows: vazio (a faixa
     * que o YouTube entregar), "original" ou o código de um idioma. Mudar já vale para o
     * próximo vídeo buscado.
     */
    var youTubeAudioLanguage: String
        get() = AudioLanguage.normalize(prefs.getString(KEY_YOUTUBE_AUDIO_LANGUAGE, null))
        set(value) {
            val clean = AudioLanguage.normalize(value)
            prefs.edit { putString(KEY_YOUTUBE_AUDIO_LANGUAGE, clean) }
            AudioLanguage.preference = clean
        }

    /** "Ler legendas", como `read_subtitles` no Windows: ligado de início. */
    var readSubtitles: Boolean
        get() = prefs.getBoolean(KEY_READ_SUBTITLES, true)
        set(value) = prefs.edit { putBoolean(KEY_READ_SUBTITLES, value) }

    /** Mostrar a imagem dos vídeos no player; desligado de início, como `disable_video_output` no Windows. */
    var showVideo: Boolean
        get() = prefs.getBoolean(KEY_SHOW_VIDEO, false)
        set(value) = prefs.edit { putBoolean(KEY_SHOW_VIDEO, value) }

    /** Ao abrir, a última fila volta pausada, como "Restaurar sessão ao iniciar" no Windows. */
    var restoreQueue: Boolean
        get() = prefs.getBoolean(KEY_RESTORE_QUEUE, true)
        set(value) = prefs.edit { putBoolean(KEY_RESTORE_QUEUE, value) }

    /** O que abre ao iniciar, um dos [StartScreens.CHOICES], como "Abrir o KeyTube ao iniciar" no Windows. */
    var startScreen: String
        get() = StartScreens.normalize(prefs.getString(KEY_START_SCREEN, null))
        set(value) = prefs.edit { putString(KEY_START_SCREEN, StartScreens.normalize(value)) }

    /** A última aba de baixo mostrada, para "Última aba usada". */
    var lastTab: String?
        get() = prefs.getString(KEY_LAST_TAB, null)?.takeIf { it in StartScreens.TABS }
        set(value) = prefs.edit { putString(KEY_LAST_TAB, value?.takeIf { it in StartScreens.TABS }) }

    // --- Acessibilidade, sons de aviso e locutor, como no Windows ---------------

    /** A chave geral dos avisos falados, como `announcements_enabled` no Windows. */
    var announcementsEnabled: Boolean
        get() = prefs.getBoolean(KEY_ANNOUNCEMENTS, true)
        set(value) = prefs.edit { putBoolean(KEY_ANNOUNCEMENTS, value) }

    /** As categorias caladas (chaves de [AnnounceKind]), como `announcements_disabled`. */
    var disabledAnnouncements: Set<String>
        get() = Announcements.normalizeDisabled(prefs.getStringSet(KEY_ANNOUNCEMENTS_DISABLED, null))
        set(value) = prefs.edit { putStringSet(KEY_ANNOUNCEMENTS_DISABLED, Announcements.normalizeDisabled(value)) }

    /** Os sons de aviso, como `interface_sounds_enabled` no Windows. */
    var soundsEnabled: Boolean
        get() = prefs.getBoolean(KEY_SOUNDS, true)
        set(value) = prefs.edit { putBoolean(KEY_SOUNDS, value) }

    /** O volume dos sons de aviso, de 0 a 100. */
    var soundVolume: Int
        get() = prefs.getInt(KEY_SOUND_VOLUME, Cue.DEFAULT_VOLUME).coerceIn(0, 100)
        set(value) = prefs.edit { putInt(KEY_SOUND_VOLUME, value.coerceIn(0, 100)) }

    /** Os sons desligados um a um (chaves de [Cue]). */
    var disabledSounds: Set<String>
        get() = CueRules.normalizeDisabled(prefs.getStringSet(KEY_SOUNDS_DISABLED, null))
        set(value) = prefs.edit { putStringSet(KEY_SOUNDS_DISABLED, CueRules.normalizeDisabled(value)) }

    /** O arquivo escolhido para tocar no lugar de [cue], como `interface_sounds_custom` no Windows; nulo é o som original. */
    fun customSound(cue: Cue): String? =
        prefs.getString(KEY_SOUND_CUSTOM_PREFIX + cue.key, null)?.takeIf { it.isNotBlank() }

    fun setCustomSound(cue: Cue, path: String?) = prefs.edit {
        if (path.isNullOrBlank()) remove(KEY_SOUND_CUSTOM_PREFIX + cue.key) else putString(KEY_SOUND_CUSTOM_PREFIX + cue.key, path)
    }

    /** O modo locutor, como `announcer_mode_enabled` no Windows: desligado de início. */
    var announcerEnabled: Boolean
        get() = prefs.getBoolean(KEY_ANNOUNCER, false)
        set(value) = prefs.edit { putBoolean(KEY_ANNOUNCER, value) }

    /** O nome da voz do sistema; vazio é a automática, que segue o idioma do app. */
    var announcerVoice: String
        get() = prefs.getString(KEY_ANNOUNCER_VOICE, null).orEmpty()
        set(value) = prefs.edit { putString(KEY_ANNOUNCER_VOICE, value) }

    /** A velocidade da fala, de -10 a 10. */
    var announcerRate: Int
        get() = prefs.getInt(KEY_ANNOUNCER_RATE, AnnouncerPhrases.DEFAULT_RATE).coerceIn(AnnouncerPhrases.RATE_MIN, AnnouncerPhrases.RATE_MAX)
        set(value) = prefs.edit { putInt(KEY_ANNOUNCER_RATE, value.coerceIn(AnnouncerPhrases.RATE_MIN, AnnouncerPhrases.RATE_MAX)) }

    /** O volume da fala, de 10 a 100, à parte do volume da música. */
    var announcerVolume: Int
        get() = prefs.getInt(KEY_ANNOUNCER_VOLUME, AnnouncerPhrases.DEFAULT_VOLUME).coerceIn(AnnouncerPhrases.VOLUME_MIN, AnnouncerPhrases.VOLUME_MAX)
        set(value) = prefs.edit { putInt(KEY_ANNOUNCER_VOLUME, value.coerceIn(AnnouncerPhrases.VOLUME_MIN, AnnouncerPhrases.VOLUME_MAX)) }

    /** A classificação das pastas da biblioteca, com os valores do Windows (LibrarySort). */
    var librarySortBy: String
        get() = LibrarySort.normalize(prefs.getString(KEY_LIBRARY_SORT, null))
        set(value) = prefs.edit { putString(KEY_LIBRARY_SORT, LibrarySort.normalize(value)) }

    var librarySortDescending: Boolean
        get() = prefs.getBoolean(KEY_LIBRARY_SORT_DESCENDING, false)
        set(value) = prefs.edit { putBoolean(KEY_LIBRARY_SORT_DESCENDING, value) }

    /** O equalizador geral, o que vale fora de uma playlist com equalizador próprio. */
    val globalEqualizer: EqualizerChoice get() = EqualizerChoice(equalizerEnabled, equalizerPresetId)

    /** O equalizador próprio de uma playlist, como o de uma aba do Windows; null segue o geral. */
    fun playlistEqualizer(playlistId: String): EqualizerChoice? =
        EqualizerChoice.decode(prefs.getString(KEY_PLAYLIST_EQ + playlistId, null))
            ?.let { it.copy(presetId = EqualizerCurves.normalizeId(it.presetId)) }

    fun setPlaylistEqualizer(playlistId: String, choice: EqualizerChoice?) = prefs.edit {
        if (choice == null) remove(KEY_PLAYLIST_EQ + playlistId)
        else putString(KEY_PLAYLIST_EQ + playlistId, choice.copy(presetId = EqualizerCurves.normalizeId(choice.presetId)).encode())
    }

    /** O equalizador que vale para [playlistId]: o próprio dela, ou o geral. */
    fun effectiveEqualizer(playlistId: String?): EqualizerChoice =
        EqualizerChoice.effective(globalEqualizer, playlistId?.let(::playlistEqualizer))

    /** As playlists que usavam um preset excluído voltam ao preset padrão, como as abas do Windows. */
    fun resetPlaylistEqualizers(usesPreset: (String) -> Boolean, defaultPresetId: String) {
        val stale = prefs.all.filter { (key, value) ->
            key.startsWith(KEY_PLAYLIST_EQ) && EqualizerChoice.decode(value as? String)?.presetId?.let(usesPreset) == true
        }
        if (stale.isEmpty()) return
        prefs.edit {
            for ((key, value) in stale) {
                val choice = EqualizerChoice.decode(value as? String) ?: continue
                putString(key, choice.copy(presetId = defaultPresetId).encode())
            }
        }
    }

    /** As gerais: o modo de repetição inclui "Tocar apenas esta faixa" (veja [RepeatModes]). */
    val globalModes: PlaybackModes get() = PlaybackModes(shuffle, RepeatModes.of(repeatMode, repeatStop))

    /** A ordem aleatória e a repetição de uma playlist, como as de uma aba do Windows; null segue as gerais. */
    fun playlistModes(playlistId: String): PlaybackModes? =
        PlaybackModes.decode(prefs.getString(KEY_PLAYLIST_MODES + playlistId, null))

    fun setPlaylistModes(playlistId: String, modes: PlaybackModes?) = prefs.edit {
        if (modes == null) remove(KEY_PLAYLIST_MODES + playlistId) else putString(KEY_PLAYLIST_MODES + playlistId, modes.encode())
    }

    /** Esquece o que é só de uma playlist excluída. */
    fun forgetPlaylist(playlistId: String) = prefs.edit {
        remove(KEY_PLAYLIST_EQ + playlistId)
        remove(KEY_PLAYLIST_MODES + playlistId)
    }

    companion object {
        /** Os limites da velocidade do Windows (`PLAYBACK_RATE_MIN` e `PLAYBACK_RATE_MAX`). */
        const val MIN_SPEED = 0.25f
        const val MAX_SPEED = 3f
        private const val KEY_SKIP_SILENCE = "skip_silence"
        private const val KEY_RESUME = "resume_long_media"
        private const val KEY_HISTORY_ENABLED = "history_enabled"
        private const val KEY_HISTORY_LIMIT = "history_limit"
        private const val KEY_SPEED = "speed"
        private const val KEY_REPEAT = "repeat_mode"
        private const val KEY_PITCH = "pitch_semitones"
        private const val KEY_REPEAT_STOP = "repeat_stop"
        private const val KEY_AUTOPLAY_NEXT = "autoplay_next"
        private const val KEY_SHUFFLE = "shuffle"
        private const val KEY_SEEK_STEP = "seek_step_seconds"
        const val DEFAULT_SEEK_STEP = 5
        const val MIN_SEEK_STEP = 1
        const val MAX_SEEK_STEP = 120
        /** As escolhas do passo de busca; o Windows aceita qualquer valor de 1 a 120. */
        val SEEK_STEP_CHOICES = listOf(1, 2, 3, 5, 10, 15, 30, 60, 120)
        private const val KEY_SHUFFLE_NEW_LISTS = "shuffle_new_playlists"
        private const val KEY_REPEAT_NEW_LISTS = "repeat_mode_new_playlists"
        private const val KEY_CROSSFADE = "crossfade_seconds"
        private const val KEY_CROSSFADE_MANUAL = "crossfade_on_manual_change"
        private const val KEY_LIBRARY_ROOT = "library_root"
        private const val KEY_RADIO_COUNTRY = "radio_country"
        private const val KEY_PODCAST_COUNTRY = "podcast_country_code"
        private const val KEY_EQ_ENABLED = "equalizer_enabled"
        private const val KEY_EQ_PRESET = "equalizer_preset"
        private const val KEY_PLAYLIST_EQ = "playlist_equalizer_"
        private const val KEY_PLAYLIST_MODES = "playlist_modes_"
        private const val KEY_LIBRARY_SORT = "library_sort_by"
        private const val KEY_LIBRARY_SORT_DESCENDING = "library_sort_descending"
        private const val KEY_COMPRESSOR = "audio_compressor_mode"
        private const val KEY_REPLAYGAIN = "audio_replaygain_mode"
        private const val KEY_EFFECT = "audio_effect"
        private const val KEY_NORMALIZATION = "audio_normalization_enabled"
        private const val KEY_AUTODJ = "autodj_enabled"
        private const val KEY_AUTODJ_PROFILE = "autodj_profile"
        private const val KEY_AUTODJ_BEATS = "autodj_beats"
        private const val KEY_AUTODJ_SOUNDS = "autodj_transition_sounds_enabled"
        private const val KEY_KEYTUBE_KIND = "keytube_search_kind"
        private const val KEY_UPDATE_CHANNEL = "update_channel"
        private const val KEY_YOUTUBE_AUDIO_LANGUAGE = "youtube_audio_language"
        private const val KEY_LYRICS_READ_LINE = "lyrics_read_current_line"
        private const val KEY_RESUME_MINUTES = "smart_library_resume_minimum_minutes"
        private const val KEY_RESUME_EDGE = "smart_library_resume_edge_seconds"
        private const val KEY_KEYTUBE_LANGUAGE = "youtube_content_language"
        private const val KEY_KEYTUBE_REGION = "youtube_content_region"
        private const val KEY_KEYTUBE_AUTOPLAY = "youtube_music_autoplay_related"
        private const val KEY_KEYTUBE_NOTIFY = "youtube_notification_check_minutes"
        private const val KEY_DOWNLOAD_NOTIFICATIONS_ASKED = "download_notifications_asked"
        const val DEFAULT_KEYTUBE_NOTIFY = 15
        val KEYTUBE_NOTIFY_CHOICES = listOf(0, 5, 15, 30, 60)
        private const val KEY_YOUTUBE_HISTORY = "youtube_save_history"
        private const val KEY_SPONSORBLOCK = "sponsorblock_enabled"
        private const val KEY_SPONSORBLOCK_MODE = "sponsorblock_mode"
        private const val KEY_SPONSORBLOCK_CATEGORIES = "sponsorblock_categories"
        private const val KEY_SPONSORBLOCK_CONTRIBUTE = "sponsorblock_contribute"
        private const val KEY_SPONSORBLOCK_USER = "sponsorblock_user_id"
        private const val KEY_RESTORE_QUEUE = "restore_queue_on_startup"
        private const val KEY_START_SCREEN = "start_screen"
        private const val KEY_LAST_TAB = "last_tab"
        private const val KEY_READ_SUBTITLES = "read_subtitles"
        private const val KEY_ANNOUNCEMENTS = "announcements_enabled"
        private const val KEY_ANNOUNCEMENTS_DISABLED = "announcements_disabled"
        private const val KEY_SOUNDS = "interface_sounds_enabled"
        private const val KEY_SOUND_VOLUME = "interface_sounds_volume"
        private const val KEY_SOUNDS_DISABLED = "interface_sounds_disabled"
        private const val KEY_SOUND_CUSTOM_PREFIX = "interface_sounds_custom_"
        private const val KEY_SHOW_VIDEO = "show_video"
        private const val KEY_ANNOUNCER = "announcer_mode_enabled"
        private const val KEY_ANNOUNCER_VOICE = "announcer_voice_id"
        private const val KEY_ANNOUNCER_RATE = "announcer_rate"
        private const val KEY_ANNOUNCER_VOLUME = "announcer_volume"
    }
}
