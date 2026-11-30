package io.github.edfe.keytune.data

import android.content.Context
import androidx.core.content.edit
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.CrossfadeCurve
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.LibraryMarks
import io.github.edfe.keytune.core.UpdateChannels

/** Os ajustes que duram entre uma vez e outra que o app é aberto. */
class Settings(context: Context) {
    private val prefs = context.getSharedPreferences("keytune", Context.MODE_PRIVATE)

    var skipSilence: Boolean
        get() = prefs.getBoolean(KEY_SKIP_SILENCE, false)
        set(value) = prefs.edit { putBoolean(KEY_SKIP_SILENCE, value) }

    var resumeLongMedia: Boolean
        get() = prefs.getBoolean(KEY_RESUME, true)
        set(value) = prefs.edit { putBoolean(KEY_RESUME, value) }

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

    var repeatMode: Int
        get() = prefs.getInt(KEY_REPEAT, 0)
        set(value) = prefs.edit { putInt(KEY_REPEAT, value) }

    var shuffle: Boolean
        get() = prefs.getBoolean(KEY_SHUFFLE, false)
        set(value) = prefs.edit { putBoolean(KEY_SHUFFLE, value) }

    var seekStepSeconds: Int
        get() = prefs.getInt(KEY_SEEK_STEP, 10).coerceIn(1, 600)
        set(value) = prefs.edit { putInt(KEY_SEEK_STEP, value.coerceIn(1, 600)) }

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

    var radioCountry: String?
        get() = prefs.getString(KEY_RADIO_COUNTRY, null)
        set(value) = prefs.edit { putString(KEY_RADIO_COUNTRY, value) }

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

    /** O tipo da busca do KeyTube: um nome de [io.github.edfe.keytune.keytube.KeyTubeExtractor.SearchKind]. */
    var keyTubeSearchKind: String
        get() = prefs.getString(KEY_KEYTUBE_KIND, null) ?: "SONGS"
        set(value) = prefs.edit { putString(KEY_KEYTUBE_KIND, value) }

    /** O canal das atualizações: "stable" ou "alpha", como `update_channel` no Windows. */
    var updateChannel: String
        get() = UpdateChannels.normalizeChannel(prefs.getString(KEY_UPDATE_CHANNEL, null))
        set(value) = prefs.edit { putString(KEY_UPDATE_CHANNEL, UpdateChannels.normalizeChannel(value)) }

    companion object {
        const val MIN_SPEED = 0.25f
        const val MAX_SPEED = 4f
        private const val KEY_SKIP_SILENCE = "skip_silence"
        private const val KEY_RESUME = "resume_long_media"
        private const val KEY_HISTORY_ENABLED = "history_enabled"
        private const val KEY_HISTORY_LIMIT = "history_limit"
        private const val KEY_SPEED = "speed"
        private const val KEY_REPEAT = "repeat_mode"
        private const val KEY_SHUFFLE = "shuffle"
        private const val KEY_SEEK_STEP = "seek_step_seconds"
        private const val KEY_CROSSFADE = "crossfade_seconds"
        private const val KEY_CROSSFADE_MANUAL = "crossfade_on_manual_change"
        private const val KEY_LIBRARY_ROOT = "library_root"
        private const val KEY_RADIO_COUNTRY = "radio_country"
        private const val KEY_EQ_ENABLED = "equalizer_enabled"
        private const val KEY_EQ_PRESET = "equalizer_preset"
        private const val KEY_COMPRESSOR = "audio_compressor_mode"
        private const val KEY_REPLAYGAIN = "audio_replaygain_mode"
        private const val KEY_KEYTUBE_KIND = "keytube_search_kind"
        private const val KEY_UPDATE_CHANNEL = "update_channel"
    }
}
