package io.github.edfe.keytune.ui

import android.content.Context
import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.AudioEffects
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.PlaybackCommands
import java.text.NumberFormat
import kotlin.math.roundToInt

/**
 * O equalizador, com os grupos e os nomes do Windows, na mesma lista das outras telas: o
 * preset ativo (ligar e escolher; criar, duplicar, renomear e excluir ficam no botão Ações
 * ao lado do nome da tela), os efeitos (compressor, ReplayGain e pular silêncio) e as
 * bandas, com a pré-amplificação e as 10 bandas do Windows.
 *
 * Os presets embutidos não mudam; as barras só mexem num preset personalizado, e o que
 * muda fica salvo nele na hora. Cada barra anda meio decibel por gesto do TalkBack
 * (deslizar para cima ou para baixo) e diz o nome e o ganho.
 *
 * Como a aba alvo do Windows, a tela mira uma playlist: a do argumento, ou a do item que
 * está tocando. Uma playlist pode ter um equalizador só dela (ligado e preset); sem ele,
 * ligar e escolher o preset mexem no equalizador geral, que ela segue. Aberta para uma
 * playlist (Equalizador desta playlist), a tela só mostra a chave enquanto a playlist segue
 * o geral: nada ali muda o equalizador geral sem querer.
 */
class EqualizerFragment : ListScreen() {
    private var available = false
    private var dynamics = false
    private var connected = false
    /** O que a lista mostrou da última vez que o serviço publicou o estado. */
    private var shownState: List<Any?> = emptyList()
    private var cachedTarget: Pair<String?, Playlist?>? = null

    /** Aberta para uma playlist (pela tela dela), não para o que está tocando. */
    private val forPlaylist: Boolean get() = arguments?.getString(ARG_PLAYLIST) != null

    override val screenTitle: String
        get() {
            val name = if (forPlaylist) target()?.name else null
            return if (name != null) getString(R.string.equalizer_playlist_title, name) else getString(R.string.equalizer_title)
        }

    private val stateListener: (Bundle) -> Unit = { showState(it) }

    /** A playlist que a tela mira: a pedida ao abrir, ou a do item que toca (se ela ainda existe). */
    private fun target(state: Bundle = main.hub.state): Playlist? {
        val id = arguments?.getString(ARG_PLAYLIST) ?: state.getString(PlaybackCommands.EXTRA_EQ_PLAYLIST)
        // Lida uma vez por playlist: o arquivo dela não precisa ser relido a cada linha.
        cachedTarget?.let { (cachedId, playlist) -> if (cachedId == id) return playlist }
        val playlist = id?.let(app.playlists::get)
        cachedTarget = id to playlist
        return playlist
    }

    /** Se a playlist alvo tem um equalizador só dela. */
    private fun ownChoice(target: Playlist?): EqualizerChoice? = target?.let { app.settings.playlistEqualizer(it.id) }

    /** O equalizador que a tela mostra e muda: o próprio da playlist alvo, ou o geral. */
    private fun choice(): EqualizerChoice = ownChoice(target()) ?: app.settings.globalEqualizer

    private fun saveChoice(choice: EqualizerChoice) {
        val target = target()
        if (ownChoice(target) != null) {
            app.settings.setPlaylistEqualizer(target!!.id, choice)
        } else {
            app.settings.equalizerEnabled = choice.enabled
            app.settings.equalizerPresetId = choice.presetId
        }
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        showState(main.hub.state)
        main.hub.addStateListener(stateListener)
    }

    override fun onDestroyView() {
        main.hub.removeStateListener(stateListener)
        super.onDestroyView()
    }

    override fun onHiddenChanged(hidden: Boolean) {
        super.onHiddenChanged(hidden)
        if (hidden || !isViewReady) return
        // De volta à tela: a playlist pode ter mudado de nome ou deixado de existir.
        cachedTarget = null
        shownState = emptyList()
        showState(main.hub.state)
        main.refreshTitleNow()
    }

    private fun showState(state: Bundle) {
        if (!isViewReady) return
        if (state.containsKey(PlaybackCommands.EXTRA_EQ_AVAILABLE)) {
            connected = true
            available = state.getBoolean(PlaybackCommands.EXTRA_EQ_AVAILABLE)
            dynamics = state.getBoolean(PlaybackCommands.EXTRA_EQ_DYNAMICS)
        }
        // A lista só se refaz quando algo dela mudou: o serviço publica o estado várias
        // vezes, e refazer a lista no meio de um arrasto da barra a atrapalharia.
        val target = target(state)
        val signature = listOf(connected, available, dynamics, skipSilence(state), target?.id, ownChoice(target) != null)
        if (signature == shownState) return
        shownState = signature
        showSettings(state)
    }

    private fun skipSilence(state: Bundle = main.hub.state): Boolean =
        state.getBoolean(PlaybackCommands.EXTRA_SKIP_SILENCE, app.settings.skipSilence)

    private fun current(): Preset = app.equalizerPresets.resolve(choice().presetId)

    /** Refaz a lista e o botão Ações com o que está guardado; com [focusId], o foco fica naquela linha. */
    private fun showSettings(state: Bundle = main.hub.state, focusId: String? = null) {
        if (!isViewReady) return
        val target = target(state)
        if (forPlaylist && target == null) {
            setHeading("")
            setActions(emptyList())
            showRows(emptyList(), getString(R.string.playlist_missing_file))
            return
        }
        // Para uma playlist que segue o geral, só a chave: ligar, preset, bandas e efeitos ficam de fora.
        if (forPlaylist && ownChoice(target) == null) {
            setHeading("")
            setActions(emptyList())
            showFocused(messageRows() + ownRow(target!!), focusId)
            return
        }
        setHeading(getString(R.string.equalizer_active_group))
        val preset = current()
        val actions = mutableListOf(
            ScreenAction(getString(R.string.equalizer_new)) { newPreset() },
            ScreenAction(getString(R.string.equalizer_duplicate)) { duplicatePreset() },
        )
        if (!preset.isBuiltin) {
            actions += ScreenAction(getString(R.string.equalizer_rename)) { renamePreset() }
            actions += ScreenAction(getString(R.string.equalizer_delete)) { deletePreset() }
        }
        setActions(actions)
        showFocused(presetRows(preset) + effectRows(state) + bandRows(preset), focusId)
    }

    private fun showFocused(rows: List<Row>, focusId: String?) {
        val focusIndex = focusId?.let { id -> rows.indexOfFirst { it.id == id }.takeIf { it >= 0 } }
        showRows(rows, "", focusIndex)
    }

    /** O aviso de quando o equalizador ainda não respondeu ou não existe no aparelho. */
    private fun messageRows(): List<Row> {
        val message = when {
            !connected -> getString(R.string.equalizer_waiting)
            !available -> getString(R.string.equalizer_unavailable)
            else -> null
        }
        return listOfNotNull(message?.let { Row(id = "message", title = it) })
    }

    private fun presetRows(preset: Preset): List<Row> {
        val rows = messageRows().toMutableList()
        target()?.let { rows += ownRow(it) }
        rows += enableRow()
        rows += Row(
            id = "preset",
            title = getString(R.string.equalizer_preset_title),
            detail = getString(R.string.equalizer_option_with_description, presetName(requireContext(), preset), presetDescription(requireContext(), preset)),
            clickLabel = getString(R.string.prefs_change),
            onClick = ::choosePreset,
        )
        return rows
    }

    /**
     * "Usar um equalizador só para esta playlist", como a caixa da aba no Windows: ligar
     * copia o equalizador geral para ela; desligar a faz voltar a seguir o geral.
     */
    private fun ownRow(playlist: Playlist): Row {
        val own = ownChoice(playlist) != null
        return Row(
            id = "own",
            title = getString(R.string.equalizer_playlist_own),
            detail = ownDetail(playlist, own),
            clickLabel = getString(R.string.prefs_switch),
            checked = own,
            onClick = {
                val now = ownChoice(playlist) == null
                app.settings.setPlaylistEqualizer(playlist.id, if (now) app.settings.globalEqualizer else null)
                sendCommand(PlaybackCommands.EQ_APPLY)
                // Aberta para a playlist, as linhas de baixo entram ou saem: o foco fica na chave.
                showSettings(focusId = if (forPlaylist) "own" else null)
                announce(
                    getString(if (now) R.string.equalizer_playlist_own_on else R.string.equalizer_playlist_own_off, playlist.name),
                    AnnounceKind.MODES,
                )
            },
        )
    }

    /**
     * Ligada, o que desligar faz; desligada, que equalizador geral a playlist está seguindo.
     * Mirando a playlist que toca, o nome dela vem antes, para dizer de qual se trata.
     */
    private fun ownDetail(playlist: Playlist, own: Boolean): String {
        val general = app.settings.globalEqualizer
        val text = when {
            own -> getString(R.string.equalizer_playlist_own_detail)
            general.enabled -> getString(R.string.equalizer_playlist_follows, presetName(requireContext(), app.equalizerPresets.resolve(general.presetId)))
            else -> getString(R.string.equalizer_playlist_follows_off)
        }
        return if (forPlaylist) text else getString(R.string.equalizer_option_with_description, playlist.name, text)
    }

    private fun enableRow(): Row {
        val enabled = choice().enabled
        return Row(
            id = "enable",
            title = getString(R.string.equalizer_enable),
            clickLabel = getString(R.string.prefs_switch),
            checked = enabled,
            onClick = {
                val now = !choice().enabled
                saveChoice(choice().copy(enabled = now))
                sendCommand(PlaybackCommands.EQ_APPLY)
                replaceRow(enableRow())
                announce(if (now) getString(R.string.equalizer_on, presetName(requireContext(), current())) else getString(R.string.equalizer_disabled), AnnounceKind.MODES)
            },
        )
    }

    /** Os efeitos, como o grupo Efeitos do Windows. */
    private fun effectRows(state: Bundle): List<Row> {
        val settings = app.settings
        val rows = mutableListOf(
            Row(id = "effects_heading", title = getString(R.string.equalizer_effects_group), heading = true),
            Row(
                id = "effect",
                title = getString(R.string.effect_title),
                detail = getString(R.string.equalizer_option_with_description, effectLabel(settings.audioEffect), effectDescription(settings.audioEffect)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseEffect,
            ),
        )
        if (dynamics) {
            rows += Row(
                id = "compressor",
                title = getString(R.string.equalizer_compressor),
                detail = getString(R.string.equalizer_option_with_description, compressorLabel(settings.audioCompressorMode), compressorDescription(settings.audioCompressorMode)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseCompressor,
            )
        }
        rows += normalizationRow(settings.audioNormalization)
        if (dynamics) {
            rows += Row(
                id = "replaygain",
                title = getString(R.string.equalizer_replaygain),
                detail = getString(R.string.equalizer_option_with_description, replayGainLabel(settings.audioReplayGainMode), replayGainDescription(settings.audioReplayGainMode)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseReplayGain,
            )
        } else if (available) {
            rows += Row(id = "effects_note", title = getString(R.string.equalizer_needs_android9))
        }
        rows += skipSilenceRow(skipSilence(state))
        return rows
    }

    private fun normalizationRow(enabled: Boolean): Row = Row(
        id = "normalization",
        title = getString(R.string.normalization_title),
        detail = getString(if (enabled) R.string.normalization_on_desc else R.string.normalization_off_desc),
        clickLabel = getString(R.string.prefs_switch),
        checked = enabled,
        onClick = {
            val now = !enabled
            app.settings.audioNormalization = now
            sendCommand(PlaybackCommands.EQ_APPLY)
            replaceRow(normalizationRow(now))
        },
    )

    private fun skipSilenceRow(enabled: Boolean): Row = Row(
        id = "skip_silence",
        title = getString(R.string.skip_silence),
        clickLabel = getString(R.string.prefs_switch),
        checked = enabled,
        onClick = {
            val now = !enabled
            app.settings.skipSilence = now
            sendCommand(PlaybackCommands.SET_SKIP_SILENCE, bundleOf(PlaybackCommands.ARG_ENABLED to now), onMessage = ::announce)
            replaceRow(skipSilenceRow(now))
        },
    )

    /** A pré-amplificação e as bandas, cada uma uma barra, como no Windows. */
    private fun bandRows(preset: Preset): List<Row> {
        val rows = mutableListOf(
            Row(id = "bands_heading", title = getString(R.string.equalizer_bands_heading), heading = true),
            // A dica fica numa linha comum: no cabeçalho, o TalkBack a leria a cada salto entre grupos.
            Row(
                id = "bands_hint",
                title = getString(if (preset.isBuiltin) R.string.equalizer_bands_builtin_hint else R.string.equalizer_bands_custom_hint),
            ),
        )
        val values = listOf(preset.preampDb) + EqualizerCurves.normalizeGains(preset.bandGainsDb)
        values.forEachIndexed { index, db -> rows += bandRow(index, db, !preset.isBuiltin) }
        return rows
    }

    private fun bandName(index: Int): String =
        if (index == 0) getString(R.string.equalizer_preamp) else frequencyText(EqualizerCurves.BANDS_HZ[index - 1])

    private fun bandRow(index: Int, db: Double, editable: Boolean): Row = Row(
        id = "band_$index",
        title = bandName(index),
        slider = RowSlider(
            steps = STEPS,
            value = ((db - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).roundToInt().coerceIn(0, STEPS),
            state = gainText(db),
            enabled = editable,
        ) { progress -> changeValue(index, progressToDb(progress)) },
    )

    private fun progressToDb(progress: Int): Double = EqualizerCurves.GAIN_MIN_DB + progress * STEP_DB

    /** [index] 0 é a pré-amplificação; os outros, as bandas. Fica salvo no preset personalizado. */
    private fun changeValue(index: Int, db: Double) {
        val preset = current()
        if (preset.isBuiltin) return
        val gains = EqualizerCurves.normalizeGains(preset.bandGainsDb).toMutableList()
        val changed = if (index == 0) {
            preset.copy(preampDb = db)
        } else {
            gains[index - 1] = db
            preset.copy(bandGainsDb = gains)
        }
        app.equalizerPresets.update(changed)
        sendCommand(PlaybackCommands.EQ_APPLY)
        replaceRow(bandRow(index, db, editable = true))
    }

    private fun allPresets(): List<Preset> = EqualizerCurves.BUILTIN + app.equalizerPresets.all()

    private fun choosePreset() {
        val presets = allPresets()
        val labels = presets.map { preset ->
            val name = presetName(requireContext(), preset)
            if (preset.isBuiltin) getString(R.string.equalizer_builtin_suffix, name) else name
        }
        val checked = presets.indexOfFirst { it.id == current().id }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_preset_title), labels, checked.coerceAtLeast(0)) { which ->
            usePreset(presets[which])
        }
    }

    /** Escolher um preset já liga o equalizador: é para ouvir o preset. */
    private fun usePreset(preset: Preset, message: String? = null) {
        val wasOn = choice().enabled
        saveChoice(EqualizerChoice(enabled = true, presetId = preset.id))
        apply()
        val name = presetName(requireContext(), preset)
        announce(message ?: if (wasOn) getString(R.string.equalizer_preset_applied, name) else getString(R.string.equalizer_on, name))
    }

    private fun newPreset() {
        askName(getString(R.string.equalizer_new_title), suggestName(getString(R.string.equalizer_custom_name))) { name ->
            val created = app.equalizerPresets.create(name, 0.0, emptyList())
            usePreset(created, getString(R.string.equalizer_created, name))
        }
    }

    private fun duplicatePreset() {
        val preset = current()
        val base = presetName(requireContext(), preset)
        val suggestion = suggestName(if (preset.isBuiltin) getString(R.string.equalizer_custom_copy, base) else base)
        askName(getString(R.string.equalizer_duplicate_title, base), suggestion) { name ->
            val created = app.equalizerPresets.create(name, preset.preampDb, preset.bandGainsDb)
            usePreset(created, getString(R.string.equalizer_created, name))
        }
    }

    private fun renamePreset() {
        val preset = current()
        if (preset.isBuiltin) return
        askName(getString(R.string.equalizer_rename_title), preset.name.orEmpty(), except = preset.id) { name ->
            app.equalizerPresets.update(preset.copy(name = name))
            showSettings()
            announce(getString(R.string.equalizer_updated, name))
        }
    }

    private fun deletePreset() {
        val preset = current()
        if (preset.isBuiltin) return
        val name = presetName(requireContext(), preset)
        Dialogs.confirm(
            requireContext(),
            getString(R.string.equalizer_delete_title),
            getString(R.string.equalizer_delete_question, name),
            getString(R.string.equalizer_delete),
        ) {
            app.equalizerPresets.remove(preset.id)
            // Quem usava o preset (o geral e as playlists) volta ao padrão, como no Windows.
            val settings = app.settings
            val deleted = EqualizerCurves.normalizeId(preset.id)
            if (EqualizerCurves.normalizeId(settings.equalizerPresetId) == deleted) {
                settings.equalizerPresetId = EqualizerCurves.DEFAULT_PRESET_ID
            }
            settings.resetPlaylistEqualizers({ EqualizerCurves.normalizeId(it) == deleted }, EqualizerCurves.DEFAULT_PRESET_ID)
            apply()
            announce(getString(R.string.equalizer_deleted, name))
        }
    }

    /** Pede um nome que nenhum outro preset use, como no Windows. */
    private fun askName(title: String, initial: String, except: String? = null, onName: (String) -> Unit) {
        Dialogs.askText(requireContext(), title, getString(R.string.equalizer_preset_name), initial) { name ->
            val taken = allPresets().any { it.id != except && presetName(requireContext(), it).equals(name, ignoreCase = true) }
            if (taken) {
                announce(getString(R.string.equalizer_name_taken))
                askName(title, name, except, onName)
            } else {
                onName(name)
            }
        }
    }

    /** "Preset personalizado", ou "Preset personalizado 2" se já existir. */
    private fun suggestName(base: String): String {
        val names = allPresets().map { presetName(requireContext(), it).lowercase() }.toSet()
        if (base.lowercase() !in names) return base
        return (2..999).map { "$base $it" }.firstOrNull { it.lowercase() !in names } ?: base
    }

    private fun chooseEffect() {
        val effects = AudioEffects.EFFECTS
        val labels = effects.map { getString(R.string.equalizer_option_with_description, effectLabel(it), effectDescription(it)) }
        Dialogs.choose(requireContext(), getString(R.string.effect_title), labels, effects.indexOf(app.settings.audioEffect)) { which ->
            val effect = effects[which]
            app.settings.audioEffect = effect
            apply()
            announce(getString(R.string.effect_changed, effectLabel(effect), effectDescription(effect)))
        }
    }

    private fun effectLabel(effect: String) = getString(
        when (effect) {
            AudioEffects.EIGHT_D -> R.string.effect_8d
            AudioEffects.CONCERT_HALL -> R.string.effect_hall
            AudioEffects.CINEMA -> R.string.effect_cinema
            else -> R.string.effect_none
        },
    )

    private fun effectDescription(effect: String) = getString(
        when (effect) {
            AudioEffects.EIGHT_D -> R.string.effect_8d_desc
            AudioEffects.CONCERT_HALL -> R.string.effect_hall_desc
            AudioEffects.CINEMA -> R.string.effect_cinema_desc
            else -> R.string.effect_none_desc
        },
    )

    private fun chooseCompressor() {
        val modes = AudioDynamics.COMPRESSOR_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, compressorLabel(it), compressorDescription(it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_compressor), labels, modes.indexOf(app.settings.audioCompressorMode)) { which ->
            val mode = modes[which]
            app.settings.audioCompressorMode = mode
            apply()
            announce(getString(R.string.equalizer_compressor_changed, compressorLabel(mode), compressorDescription(mode)))
        }
    }

    private fun chooseReplayGain() {
        val modes = AudioDynamics.REPLAYGAIN_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, replayGainLabel(it), replayGainDescription(it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_replaygain), labels, modes.indexOf(app.settings.audioReplayGainMode)) { which ->
            val mode = modes[which]
            app.settings.audioReplayGainMode = mode
            apply()
            announce(getString(R.string.equalizer_replaygain_changed, replayGainLabel(mode), replayGainDescription(mode)))
        }
    }

    private fun compressorLabel(mode: String) = getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night
            else -> R.string.audio_mode_off
        },
    )

    private fun compressorDescription(mode: String) = getString(
        when (mode) {
            AudioDynamics.COMPRESSOR_LIGHT -> R.string.compressor_light_desc
            AudioDynamics.COMPRESSOR_STRONG -> R.string.compressor_strong_desc
            AudioDynamics.COMPRESSOR_NIGHT -> R.string.compressor_night_desc
            else -> R.string.compressor_off_desc
        },
    )

    private fun replayGainLabel(mode: String) = getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album
            else -> R.string.audio_mode_off
        },
    )

    private fun replayGainDescription(mode: String) = getString(
        when (mode) {
            AudioDynamics.REPLAYGAIN_TRACK -> R.string.replaygain_track_desc
            AudioDynamics.REPLAYGAIN_ALBUM -> R.string.replaygain_album_desc
            else -> R.string.replaygain_off_desc
        },
    )

    /** Manda o serviço reler os ajustes; a tela se refaz com o estado que ele publica. */
    private fun apply() {
        sendCommand(PlaybackCommands.EQ_APPLY)
        showSettings()
    }

    private fun frequencyText(hz: Double): String {
        val format = NumberFormat.getNumberInstance()
        return if (hz < 1000) {
            format.maximumFractionDigits = 0
            getString(R.string.equalizer_hz, format.format(hz))
        } else {
            format.maximumFractionDigits = 1
            getString(R.string.equalizer_khz, format.format(hz / 1000))
        }
    }

    private fun gainText(db: Double): String {
        val format = NumberFormat.getNumberInstance()
        format.maximumFractionDigits = 1
        val number = format.format(db)
        return getString(R.string.equalizer_db, if (db > 0) "+$number" else number)
    }

    companion object {
        private const val ARG_PLAYLIST = "playlist_id"

        /** A tela mirando a playlist [playlistId], para dar a ela um equalizador só dela. */
        fun forPlaylist(playlistId: String) = EqualizerFragment().apply { arguments = bundleOf(ARG_PLAYLIST to playlistId) }

        /** Meio decibel por passo da barra, de −12 a +12 dB. */
        private const val STEP_DB = 0.5
        private val STEPS = ((EqualizerCurves.GAIN_MAX_DB - EqualizerCurves.GAIN_MIN_DB) / STEP_DB).toInt()

        /** O nome que a lista mostra: o do Windows para um embutido, o que a pessoa deu para um personalizado. */
        fun presetName(context: Context, preset: Preset): String {
            val key = preset.key ?: return preset.name ?: context.getString(R.string.equalizer_custom_name)
            return context.getString(
                when (key) {
                    "classical" -> R.string.eq_preset_classical
                    "club" -> R.string.eq_preset_club
                    "dance" -> R.string.eq_preset_dance
                    "fullbass" -> R.string.eq_preset_fullbass
                    "fullbasstreble" -> R.string.eq_preset_fullbasstreble
                    "fulltreble" -> R.string.eq_preset_fulltreble
                    "headphones" -> R.string.eq_preset_headphones
                    "largehall" -> R.string.eq_preset_largehall
                    "live" -> R.string.eq_preset_live
                    "party" -> R.string.eq_preset_party
                    "pop" -> R.string.eq_preset_pop
                    "reggae" -> R.string.eq_preset_reggae
                    "rock" -> R.string.eq_preset_rock
                    "ska" -> R.string.eq_preset_ska
                    "soft" -> R.string.eq_preset_soft
                    "softrock" -> R.string.eq_preset_softrock
                    "techno" -> R.string.eq_preset_techno
                    "fmradio" -> R.string.eq_preset_fmradio
                    "fmradiowarm" -> R.string.eq_preset_fmradiowarm
                    "amradio" -> R.string.eq_preset_amradio
                    "telephone" -> R.string.eq_preset_telephone
                    "vinyl" -> R.string.eq_preset_vinyl
                    "neighborparty" -> R.string.eq_preset_neighborparty
                    "carsound" -> R.string.eq_preset_carsound
                    else -> R.string.eq_preset_flat
                },
            )
        }

        fun presetDescription(context: Context, preset: Preset): String {
            val key = preset.key ?: return context.getString(R.string.equalizer_custom_description)
            return context.getString(
                when (key) {
                    "classical" -> R.string.eq_desc_classical
                    "club" -> R.string.eq_desc_club
                    "dance" -> R.string.eq_desc_dance
                    "fullbass" -> R.string.eq_desc_fullbass
                    "fullbasstreble" -> R.string.eq_desc_fullbasstreble
                    "fulltreble" -> R.string.eq_desc_fulltreble
                    "headphones" -> R.string.eq_desc_headphones
                    "largehall" -> R.string.eq_desc_largehall
                    "live" -> R.string.eq_desc_live
                    "party" -> R.string.eq_desc_party
                    "pop" -> R.string.eq_desc_pop
                    "reggae" -> R.string.eq_desc_reggae
                    "rock" -> R.string.eq_desc_rock
                    "ska" -> R.string.eq_desc_ska
                    "soft" -> R.string.eq_desc_soft
                    "softrock" -> R.string.eq_desc_softrock
                    "techno" -> R.string.eq_desc_techno
                    "fmradio" -> R.string.eq_desc_fmradio
                    "fmradiowarm" -> R.string.eq_desc_fmradiowarm
                    "amradio" -> R.string.eq_desc_amradio
                    "telephone" -> R.string.eq_desc_telephone
                    "vinyl" -> R.string.eq_desc_vinyl
                    "neighborparty" -> R.string.eq_desc_neighborparty
                    "carsound" -> R.string.eq_desc_carsound
                    else -> R.string.eq_desc_flat
                },
            )
        }
    }
}
