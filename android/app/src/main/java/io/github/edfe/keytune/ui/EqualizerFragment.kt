package io.github.edfe.keytune.ui

import android.os.Bundle
import android.view.View
import androidx.core.os.bundleOf
import io.github.edfe.keytune.R
import io.github.edfe.keytune.core.AnnounceKind
import io.github.edfe.keytune.core.AudioDynamics
import io.github.edfe.keytune.core.AudioEffects
import io.github.edfe.keytune.core.EqualizerChoice
import io.github.edfe.keytune.core.EqualizerCurves.Preset
import io.github.edfe.keytune.data.Playlist
import io.github.edfe.keytune.playback.PlaybackCommands

/**
 * O equalizador, com os grupos e os nomes do Windows, na mesma lista das outras telas: o
 * preset ativo (ligar e escolher) e os efeitos (compressor, ReplayGain e pular silêncio).
 *
 * O que se faz com os presets fica num lugar só, o botão Ações ao lado de "Preset ativo",
 * com os botões do Windows na mesma ordem: Novo, Editar, Duplicar e Excluir. Os presets
 * embutidos não mudam, então para eles o menu tem só Novo e Salvar cópia, que cria uma
 * cópia e abre o editor nela, como o Editar do Windows num embutido.
 *
 * As bandas ficam no editor do preset ([EqualizerPresetFragment]), como a janela "Editar
 * preset" do Windows, para esta tela ficar curta.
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

    private val names by lazy { EqualizerPresetNames(requireContext()) { text, kind -> announce(text, kind) } }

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
        val focus = returnFocusId
        returnFocusId = null
        if (focus != null) {
            // De volta do editor: o foco fica no preset, que pode ter mudado (excluído, renomeado).
            showState(main.hub.state)
            showSettings(main.hub.state, focusId = focus)
        } else {
            showState(main.hub.state)
        }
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
        // O preset e a chave entram também: as teclas do preset (Ctrl+Alt+vírgula e ponto)
        // os trocam com a tela aberta, e as Ações dependem do preset ativo.
        val signature = listOf(connected, available, dynamics, skipSilence(state), target?.id, ownChoice(target) != null, choice())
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
        setActions(presetActions(preset))
        showFocused(presetRows(preset) + effectRows(state), focusId)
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
            detail = getString(R.string.equalizer_option_with_description, EqualizerLabels.presetName(requireContext(), preset), EqualizerLabels.presetDescription(requireContext(), preset)),
            clickLabel = getString(R.string.prefs_change),
            onClick = ::choosePreset,
        )
        return rows
    }

    /**
     * As ações do preset ativo, na ordem dos botões do Windows. Um embutido não muda: no
     * lugar de Editar fica Salvar cópia, e Duplicar e Excluir não aparecem.
     */
    private fun presetActions(preset: Preset): List<ScreenAction> {
        val new = ScreenAction(getString(R.string.equalizer_new)) { newPreset() }
        if (preset.isBuiltin) return listOf(new, ScreenAction(getString(R.string.equalizer_save_copy)) { duplicatePreset() })
        return listOf(
            new,
            // Cada ação lê o preset ativo na hora, como o Duplicar: o menu nunca age num preset antigo.
            ScreenAction(getString(R.string.equalizer_edit_action)) { current().takeUnless { it.isBuiltin }?.let(::openEditor) },
            ScreenAction(getString(R.string.equalizer_duplicate)) { duplicatePreset() },
            ScreenAction(getString(R.string.equalizer_delete)) { deletePreset(current()) },
        )
    }

    private fun openEditor(preset: Preset) {
        returnFocusId = "preset"
        main.push(EqualizerPresetFragment.newInstance(preset.id))
    }

    /** A linha que recebe o foco quando a tela volta do editor de preset. */
    private var returnFocusId: String? = null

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
            general.enabled -> getString(R.string.equalizer_playlist_follows, EqualizerLabels.presetName(requireContext(), app.equalizerPresets.resolve(general.presetId)))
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
                announce(if (now) getString(R.string.equalizer_on, EqualizerLabels.presetName(requireContext(), current())) else getString(R.string.equalizer_disabled), AnnounceKind.MODES)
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
                detail = getString(R.string.equalizer_option_with_description, EqualizerLabels.effectLabel(requireContext(), settings.audioEffect), EqualizerLabels.effectDescription(requireContext(), settings.audioEffect)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseEffect,
            ),
        )
        if (dynamics) {
            rows += Row(
                id = "compressor",
                title = getString(R.string.equalizer_compressor),
                detail = getString(R.string.equalizer_option_with_description, EqualizerLabels.compressorLabel(requireContext(), settings.audioCompressorMode), EqualizerLabels.compressorDescription(requireContext(), settings.audioCompressorMode)),
                clickLabel = getString(R.string.prefs_change),
                onClick = ::chooseCompressor,
            )
        }
        rows += normalizationRow(settings.audioNormalization)
        if (dynamics) {
            rows += Row(
                id = "replaygain",
                title = getString(R.string.equalizer_replaygain),
                detail = getString(R.string.equalizer_option_with_description, EqualizerLabels.replayGainLabel(requireContext(), settings.audioReplayGainMode), EqualizerLabels.replayGainDescription(requireContext(), settings.audioReplayGainMode)),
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

    private fun choosePreset() {
        val presets = names.all()
        val labels = presets.map { preset ->
            val name = EqualizerLabels.presetName(requireContext(), preset)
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
        val name = EqualizerLabels.presetName(requireContext(), preset)
        // Criar um preset é uma confirmação; trocar de preset, uma mudança de estado, como ligar.
        if (message != null) {
            announce(message, AnnounceKind.CONFIRMATIONS)
        } else {
            announce(if (wasOn) getString(R.string.equalizer_preset_applied, name) else getString(R.string.equalizer_on, name), AnnounceKind.MODES)
        }
    }

    /** Cria um preset plano e abre o editor nele, como a janela "Novo preset" do Windows. */
    private fun newPreset() {
        names.ask(getString(R.string.equalizer_new_title), names.suggest(getString(R.string.equalizer_custom_name))) { name ->
            val created = app.equalizerPresets.create(name, 0.0, emptyList())
            usePreset(created, getString(R.string.equalizer_created, name))
            openEditor(created)
        }
    }

    /**
     * Excluir, como o botão do Windows: o geral e as playlists que usavam o preset voltam ao
     * padrão. O foco vai ao Preset, que agora mostra o padrão, depois de a caixa fechar, para
     * o TalkBack não o devolver ao botão Ações por cima.
     */
    private fun deletePreset(preset: Preset) {
        names.confirmDelete(preset) {
            sendCommand(PlaybackCommands.EQ_APPLY)
            showSettings()
            view?.postDelayed({ if (isViewReady) showSettings(focusId = "preset") }, DIALOG_CLOSE_DELAY_MS)
        }
    }

    /** Duplicar, ou Salvar cópia num embutido: cria o preset com as bandas do ativo e abre o editor. */
    private fun duplicatePreset() {
        val preset = current()
        val base = EqualizerLabels.presetName(requireContext(), preset)
        val suggestion = names.suggest(if (preset.isBuiltin) getString(R.string.equalizer_custom_copy, base) else base)
        val title = getString(if (preset.isBuiltin) R.string.equalizer_save_copy_title else R.string.equalizer_duplicate_title, base)
        names.ask(title, suggestion) { name ->
            val created = app.equalizerPresets.create(name, preset.preampDb, preset.bandGainsDb)
            usePreset(created, getString(R.string.equalizer_created, name))
            openEditor(created)
        }
    }

    private fun chooseEffect() {
        val effects = AudioEffects.EFFECTS
        val labels = effects.map { getString(R.string.equalizer_option_with_description, EqualizerLabels.effectLabel(requireContext(), it), EqualizerLabels.effectDescription(requireContext(), it)) }
        Dialogs.choose(requireContext(), getString(R.string.effect_title), labels, effects.indexOf(app.settings.audioEffect)) { which ->
            val effect = effects[which]
            app.settings.audioEffect = effect
            apply()
            announce(getString(R.string.effect_changed, EqualizerLabels.effectLabel(requireContext(), effect), EqualizerLabels.effectDescription(requireContext(), effect)), AnnounceKind.MODES)
        }
    }

    private fun chooseCompressor() {
        val modes = AudioDynamics.COMPRESSOR_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, EqualizerLabels.compressorLabel(requireContext(), it), EqualizerLabels.compressorDescription(requireContext(), it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_compressor), labels, modes.indexOf(app.settings.audioCompressorMode)) { which ->
            val mode = modes[which]
            app.settings.audioCompressorMode = mode
            apply()
            announce(getString(R.string.equalizer_compressor_changed, EqualizerLabels.compressorLabel(requireContext(), mode), EqualizerLabels.compressorDescription(requireContext(), mode)), AnnounceKind.MODES)
        }
    }

    private fun chooseReplayGain() {
        val modes = AudioDynamics.REPLAYGAIN_MODES
        val labels = modes.map { getString(R.string.equalizer_option_with_description, EqualizerLabels.replayGainLabel(requireContext(), it), EqualizerLabels.replayGainDescription(requireContext(), it)) }
        Dialogs.choose(requireContext(), getString(R.string.equalizer_replaygain), labels, modes.indexOf(app.settings.audioReplayGainMode)) { which ->
            val mode = modes[which]
            app.settings.audioReplayGainMode = mode
            apply()
            announce(getString(R.string.equalizer_replaygain_changed, EqualizerLabels.replayGainLabel(requireContext(), mode), EqualizerLabels.replayGainDescription(requireContext(), mode)), AnnounceKind.MODES)
        }
    }

    /** Manda o serviço reler os ajustes; a tela se refaz com o estado que ele publica. */
    private fun apply() {
        sendCommand(PlaybackCommands.EQ_APPLY)
        showSettings()
    }

    companion object {
        private const val ARG_PLAYLIST = "playlist_id"

        /** O tempo da caixa de confirmação fechar, como o do Localizar nas telas de lista. */
        private const val DIALOG_CLOSE_DELAY_MS = 250L

        /** A tela mirando a playlist [playlistId], para dar a ela um equalizador só dela. */
        fun forPlaylist(playlistId: String) = EqualizerFragment().apply { arguments = bundleOf(ARG_PLAYLIST to playlistId) }
    }
}
