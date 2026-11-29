import wx

from .. import interface_sounds
from ..i18n import _
from ..equalizer.backend import (
    build_audio_processing_chain,
    build_mpv_equalizer_filter,
    load_equalizer_catalog,
)
from ..equalizer.dynamics import (
    compressor_mode_descriptions,
    compressor_mode_labels,
    normalize_compressor_mode,
)
from ..equalizer.effects import (
    effect_descriptions,
    effect_labels,
    normalize_effect,
)
from ..equalizer.loudness import volume_normalization_description
from ..replaygain import (
    REPLAYGAIN_OFF,
    next_replaygain_mode,
    normalize_replaygain_mode,
    replaygain_mode_descriptions,
    replaygain_mode_labels,
)
from ..equalizer.models import (
    SECRET_PRESET_KEYS,
    DEFAULT_EQUALIZER_PRESET_ID,
    DEFAULT_EQUALIZER_PRESET_KEY,
    EqualizerPreset,
    EQUALIZER_SCREEN_ID,
    build_builtin_preset_id,
    create_custom_preset,
    normalize_equalizer_preset_id,
    normalize_band_gains,
    normalize_custom_presets,
)
from ..playlists import PlaylistState, ScreenTabState
from ..announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_STATE


def _equalizer_preset_dialog_class():
    from ..equalizer.dialog import EqualizerPresetDialog

    return EqualizerPresetDialog


def _equalizer_tab_panel_class():
    from ..equalizer.panel import EqualizerTabPanel

    return EqualizerTabPanel


class FrameEqualizerMixin:
    def _initialize_equalizer_support(self):
        self.equalizer_catalog = load_equalizer_catalog()
        expected_band_count = len(self._equalizer_band_frequencies())
        self.settings.equalizer_custom_presets = normalize_custom_presets(
            getattr(self.settings, "equalizer_custom_presets", []),
            expected_band_count=expected_band_count,
        )

    def _equalizer_band_frequencies(self):
        if not hasattr(self, "equalizer_catalog"):
            return []
        return list(self.equalizer_catalog.band_frequencies_hz)

    def _equalizer_supported(self):
        return bool(getattr(self, "equalizer_catalog", None) and self.equalizer_catalog.supported)

    def _available_equalizer_presets(self):
        if not hasattr(self, "settings"):
            return []
        builtin_presets = list(getattr(self.equalizer_catalog, "builtin_presets", []))
        if not getattr(self.settings, "secret_presets_unlocked", False):
            builtin_presets = [preset for preset in builtin_presets if preset.builtin_key not in SECRET_PRESET_KEYS]
        custom_presets = list(getattr(self.settings, "equalizer_custom_presets", []))
        return builtin_presets + custom_presets

    def _default_equalizer_preset(self):
        default_preset_id = build_builtin_preset_id(DEFAULT_EQUALIZER_PRESET_KEY)
        for preset in self._available_equalizer_presets():
            if preset.preset_id == default_preset_id:
                return preset

        presets = self._available_equalizer_presets()
        return presets[0] if presets else None

    def _get_equalizer_preset(self, preset_id=None):
        available_presets = self._available_equalizer_presets()
        if not available_presets:
            return None

        target_preset_id = normalize_equalizer_preset_id(preset_id)
        for preset in available_presets:
            if preset.preset_id == target_preset_id:
                return preset

        return self._default_equalizer_preset()

    def _get_equalizer_target_state(self):
        state = self._get_active_playlist_state()
        if state:
            return state
        return self._get_playlist_state()

    def _equalizer_selection(self, state=None):
        """``(ligado, preset_id)`` que vale para *state*.

        O equalizador é um só, guardado nas preferências; uma aba só usa os
        valores dela quando foi marcada para ter um equalizador próprio.
        """
        if state is not None and getattr(state, "equalizer_custom", False):
            return bool(state.equalizer_enabled), state.equalizer_preset_id
        return (
            bool(getattr(self.settings, "equalizer_enabled", False)),
            getattr(self.settings, "equalizer_preset_id", DEFAULT_EQUALIZER_PRESET_ID),
        )

    def _equalizer_filter_chain_for_state(self, state=None):
        state = state or self._get_equalizer_target_state()
        enabled, preset_id = self._equalizer_selection(state)
        equalizer_chain = ""
        if self._equalizer_supported() and enabled:
            preset = self._get_equalizer_preset(preset_id)
            if preset is not None:
                equalizer_chain = build_mpv_equalizer_filter(
                    preset,
                    band_frequencies_hz=self._equalizer_band_frequencies(),
                )
        return equalizer_chain

    def _apply_equalizer_state_to_player(self, player, state=None):
        if player is None:
            return False

        extra_filters = ()
        autodj_enabled_for = getattr(self, "_autodj_enabled_for", None)
        autodj_enabled = (
            autodj_enabled_for(state or self._get_equalizer_target_state())
            if callable(autodj_enabled_for)
            else bool(getattr(self.settings, "autodj_enabled", False))
        )
        if autodj_enabled:
            from ..autodj import build_mix_lavfi_filters

            extra_filters = build_mix_lavfi_filters(0.0, 0.0)

        # Delegates the actual `af` write so the equalizer chain is combined
        # with any active pitch shift instead of one overwriting the other.
        return self._apply_audio_filter_chain_to_player(
            player,
            self._audio_processing_chain_for_state(state),
            extra_filters,
        )

    def _audio_processing_chain_for_state(self, state=None):
        """Equalizador, efeito, normalização e compressor; cada um pode estar desligado."""
        return build_audio_processing_chain(
            self.settings,
            equalizer_chain=self._equalizer_filter_chain_for_state(state),
        )

    def on_set_volume_normalization(self, enabled):
        enabled = bool(enabled)
        if enabled == bool(getattr(self.settings, "audio_normalization_enabled", False)):
            return
        self.settings.audio_normalization_enabled = enabled
        self._save_settings()
        self._apply_equalizer_state_to_current_playback()
        self._refresh_equalizer_screen()
        message = _("Normalização de volume ligada.") if enabled else _("Normalização de volume desligada.")
        self._announce(f"{message} {volume_normalization_description(enabled)}", ANNOUNCE_STATE)

    def on_toggle_volume_normalization(self, _event=None):
        self.on_set_volume_normalization(not bool(getattr(self.settings, "audio_normalization_enabled", False)))

    def on_select_replaygain_mode(self, mode):
        mode = normalize_replaygain_mode(mode)
        if mode == normalize_replaygain_mode(getattr(self.settings, "audio_replaygain_mode", "")):
            return
        self.settings.audio_replaygain_mode = mode
        self._save_settings()
        self._apply_equalizer_state_to_current_playback()
        self._refresh_equalizer_screen()
        message = _("ReplayGain: {mode}. {description}").format(
            mode=replaygain_mode_labels()[mode],
            description=replaygain_mode_descriptions()[mode],
        )
        if mode != REPLAYGAIN_OFF and bool(getattr(self.settings, "audio_normalization_enabled", False)):
            message += " " + _("A normalização de volume fica só para os arquivos sem ReplayGain.")
        self._announce(message, ANNOUNCE_STATE)

    def on_cycle_replaygain_mode(self, _event=None):
        self.on_select_replaygain_mode(next_replaygain_mode(getattr(self.settings, "audio_replaygain_mode", "")))

    def on_set_skip_silence(self, enabled):
        enabled = bool(enabled)
        if enabled == bool(getattr(self.settings, "audio_skip_silence_enabled", False)):
            return
        self.settings.audio_skip_silence_enabled = enabled
        self._save_settings()
        self._apply_equalizer_state_to_current_playback()
        self._refresh_equalizer_screen()
        if enabled:
            message = _("Pular silêncio ligado. As pausas longas passam rápido; rádios ao vivo tocam normal.")
        else:
            message = _("Pular silêncio desligado.")
        self._announce(message, ANNOUNCE_STATE)

    def on_toggle_skip_silence(self, _event=None):
        self.on_set_skip_silence(not bool(getattr(self.settings, "audio_skip_silence_enabled", False)))

    def on_select_audio_effect(self, effect):
        effect = normalize_effect(effect)
        if effect == normalize_effect(getattr(self.settings, "audio_effect", "")):
            return
        self.settings.audio_effect = effect
        self._save_settings()
        self._apply_equalizer_state_to_current_playback()
        self._refresh_equalizer_screen()
        self._announce(
            _("Efeito especial: {effect}. {description}").format(
                effect=effect_labels()[effect],
                description=effect_descriptions()[effect],
            ),
            ANNOUNCE_STATE,
        )

    def on_select_audio_compressor(self, mode):
        mode = normalize_compressor_mode(mode)
        if mode == normalize_compressor_mode(getattr(self.settings, "audio_compressor_mode", "")):
            return
        self.settings.audio_compressor_mode = mode
        self._save_settings()
        self._apply_equalizer_state_to_current_playback()
        self._refresh_equalizer_screen()
        self._announce(
            _("Compressor: {mode}. {description}").format(
                mode=compressor_mode_labels()[mode],
                description=compressor_mode_descriptions()[mode],
            ),
            ANNOUNCE_STATE,
        )

    @staticmethod
    def _update_autodj_mix_filter_on_player(player, bass_gain_db, mid_gain_db):
        if abs(float(bass_gain_db)) < 0.01 and abs(float(mid_gain_db)) < 0.01:
            return True
        command_filter = getattr(player, "command_audio_filter", None)
        if not callable(command_filter):
            return False
        updates = (
            ("equalizer@autodj_bass_80", bass_gain_db),
            ("equalizer@autodj_bass_180", bass_gain_db * 0.7),
            ("equalizer@autodj_mid", mid_gain_db),
        )
        return all(
            command_filter("autodj_mix", "gain", f"{gain_db:.2f}", target)
            for target, gain_db in updates
        )

    def _apply_equalizer_state(self, state=None):
        if not hasattr(self, "player"):
            return False

        return self._apply_equalizer_state_to_player(self.player, state)

    def _apply_equalizer_state_to_current_playback(self, state=None):
        applied = self._apply_equalizer_state(state)

        crossfade_state = getattr(self, "_crossfade_state", None)
        managed_player = getattr(self, "_managed_player", None)
        if not crossfade_state or not callable(managed_player):
            return applied

        for player_key in (crossfade_state.get("incoming_key"), crossfade_state.get("outgoing_key")):
            player = managed_player(player_key)
            if player is None or player is getattr(self, "player", None):
                continue
            applied = self._apply_equalizer_state_to_player(player, state) or applied

        return applied

    def _set_equalizer_selection(self, *, enabled=None, preset_id=None, announce=True):
        """Muda o equalizador que está valendo: o da aba alvo, se ela tem um próprio, ou o padrão."""
        state = self._get_equalizer_target_state()
        uses_own = bool(state and state.equalizer_custom)
        current_enabled, current_preset_id = self._equalizer_selection(state)

        preset = self._get_equalizer_preset(preset_id or current_preset_id)
        if preset is None:
            if announce:
                self._announce(_("Nenhum preset de equalizador está disponível."), ANNOUNCE_ERRORS)
            return False

        if enabled is not None:
            new_enabled = bool(enabled)
        else:
            new_enabled = True if preset_id is not None else current_enabled

        if uses_own:
            state.equalizer_preset_id = preset.preset_id
            state.equalizer_enabled = new_enabled
        else:
            self.settings.equalizer_preset_id = preset.preset_id
            self.settings.equalizer_enabled = new_enabled
            self._save_settings()

        applied = self._apply_equalizer_state_to_current_playback(state)
        self._refresh_equalizer_screen()
        if not announce:
            return applied

        if new_enabled:
            self._announce(
                self._equalizer_enabled_message(
                    state if uses_own else None, preset, include_description=bool(preset_id is not None)
                ),
                ANNOUNCE_STATE
            )
            if hasattr(self, "_set_status_message"):
                self._set_status_message(_("Equalizador: {name}.").format(name=preset.name))
        else:
            if uses_own:
                self._announce(_("Equalizador desativado na aba {tab}.").format(tab=state.title), ANNOUNCE_STATE)
            else:
                self._announce(_("Equalizador desativado."), ANNOUNCE_STATE)
            if hasattr(self, "_set_status_message"):
                self._set_status_message(_("Equalizador desativado."))
        return applied

    def _equalizer_enabled_message(self, own_state, preset, *, include_description=False):
        if own_state is not None:
            message = _("Equalizador na aba {tab}: {name}.").format(tab=own_state.title, name=preset.name)
        else:
            message = _("Equalizador: {name}.").format(name=preset.name)
        if not include_description:
            return message

        description = str(getattr(preset, "description", "") or "").strip()
        if description:
            return f"{message} {description}"

        if preset.is_builtin:
            return f"{message} " + _("Preset embutido do equalizador.")

        return f"{message} " + _("Preset personalizado.")

    def _create_equalizer_page(self, parent):
        panel_class = _equalizer_tab_panel_class()
        cached_page = getattr(self, "_equalizer_tab_page_cache", None)
        if isinstance(cached_page, panel_class) and cached_page.GetParent() == parent:
            self._equalizer_tab_page_cache = None
            return cached_page

        return panel_class(
            parent,
            on_toggle_own=self.on_toggle_equalizer_own,
            on_toggle_enabled=self.on_toggle_equalizer_enabled,
            on_select_preset=self.on_select_equalizer_preset,
            on_create_preset=self.on_create_equalizer_preset,
            on_edit_preset=self.on_edit_equalizer_preset,
            on_duplicate_preset=self.on_duplicate_equalizer_preset,
            on_delete_preset=self.on_delete_equalizer_preset,
            on_select_compressor=self.on_select_audio_compressor,
            on_select_effect=self.on_select_audio_effect,
            on_toggle_normalization=self.on_set_volume_normalization,
            on_toggle_skip_silence=self.on_set_skip_silence,
            on_select_replaygain=self.on_select_replaygain_mode,
        )

    def _prime_equalizer_ui(self):
        if getattr(self, "_equalizer_ui_primed", False):
            return

        self._equalizer_ui_primed = True
        if not self._equalizer_supported():
            return

        self._refresh_equalizer_screen_later()

    def _dispose_equalizer_ui_cache(self):
        dialog_class = _equalizer_preset_dialog_class()
        dialog = getattr(self, "_equalizer_preset_dialog", None)
        self._equalizer_preset_dialog = None
        if isinstance(dialog, dialog_class):
            try:
                dialog.Destroy()
            except Exception:
                pass

        panel_class = _equalizer_tab_panel_class()
        cached_page = getattr(self, "_equalizer_tab_page_cache", None)
        self._equalizer_tab_page_cache = None
        if isinstance(cached_page, panel_class):
            try:
                cached_page.Destroy()
            except Exception:
                pass

    def _refresh_equalizer_screen_later(self):
        wx.CallAfter(self._refresh_equalizer_screen)

    def _get_equalizer_panel(self):
        if not hasattr(self, "playlists") or not hasattr(self, "notebook"):
            return None

        panel_class = _equalizer_tab_panel_class()

        for index, state in enumerate(self.playlists):
            if isinstance(state, ScreenTabState) and state.screen_id == EQUALIZER_SCREEN_ID:
                page = self.notebook.GetPage(index)
                if isinstance(page, panel_class):
                    return page

        return None

    def _refresh_equalizer_screen(self):
        panel = self._get_equalizer_panel()
        if panel is None:
            return

        state = self._get_equalizer_target_state()
        enabled, preset_id = self._equalizer_selection(state)
        selected_preset = self._get_equalizer_preset(preset_id)

        panel.update_view(
            target_tab_title=state.title if state else _("nenhuma aba de mídia"),
            uses_own=bool(state and state.equalizer_custom),
            can_use_own=state is not None,
            equalizer_enabled=enabled,
            presets=self._available_equalizer_presets(),
            selected_preset_id=selected_preset.preset_id if selected_preset else DEFAULT_EQUALIZER_PRESET_ID,
            selected_preset=selected_preset,
            band_frequencies_hz=self._equalizer_band_frequencies(),
            compressor_mode=normalize_compressor_mode(getattr(self.settings, "audio_compressor_mode", "")),
            effect=normalize_effect(getattr(self.settings, "audio_effect", "")),
            normalization_enabled=bool(getattr(self.settings, "audio_normalization_enabled", False)),
            skip_silence_enabled=bool(getattr(self.settings, "audio_skip_silence_enabled", False)),
            replaygain_mode=normalize_replaygain_mode(getattr(self.settings, "audio_replaygain_mode", "")),
        )

    def _ensure_equalizer_available(self):
        if self._equalizer_supported():
            return True

        self._announce(_("O equalizador não está disponível nesta instalação."), ANNOUNCE_ERRORS)
        return False

    def on_open_equalizer(self, _event):
        if not self._ensure_equalizer_available():
            return

        self._open_screen_tab(
            EQUALIZER_SCREEN_ID,
            _("Equalizador"),
            self._create_equalizer_page,
            select=True,
            activation_message=_("Aba Equalizador."),
            on_activate=self._refresh_equalizer_screen_later,
        )

    def on_toggle_equalizer_enabled(self, enabled):
        self._set_equalizer_selection(enabled=enabled, announce=True)

    def on_select_equalizer_preset(self, preset_id):
        self._set_equalizer_selection(preset_id=preset_id, announce=True)

    def _unlock_secret_equalizer_presets(self):
        """Libera o preset 8 bits e já liga o equalizador nele."""
        if not self._equalizer_supported():
            return False
        first_time = not getattr(self.settings, "secret_presets_unlocked", False)
        self.settings.secret_presets_unlocked = True
        if first_time:
            self._save_settings()
        self._set_equalizer_selection(preset_id=build_builtin_preset_id("8bit"), enabled=True, announce=False)
        return first_time

    def on_next_equalizer_preset(self, _event=None):
        self._turn_equalizer_dial(1)

    def on_previous_equalizer_preset(self, _event=None):
        self._turn_equalizer_dial(-1)

    def _turn_equalizer_dial(self, step):
        """Passa ao preset vizinho, como quem gira o dial de um rádio; liga o equalizador se preciso."""
        if not self._ensure_equalizer_available():
            return
        presets = self._available_equalizer_presets()
        if not presets:
            return
        enabled, preset_id = self._equalizer_selection(self._get_equalizer_target_state())
        preset_ids = [preset.preset_id for preset in presets]
        current_id = normalize_equalizer_preset_id(preset_id)
        if not enabled:
            # Desligado, o primeiro giro só liga no preset que já estava escolhido.
            index = preset_ids.index(current_id) if current_id in preset_ids else 0
        elif current_id in preset_ids:
            index = (preset_ids.index(current_id) + step) % len(preset_ids)
        else:
            index = 0
        preset = presets[index]
        self._set_equalizer_selection(preset_id=preset.preset_id, enabled=True, announce=False)
        self._announce(
            _("{name}, {position} de {total}.").format(name=preset.name, position=index + 1, total=len(presets)),
            ANNOUNCE_STATE,
        )

    def on_toggle_equalizer_own(self, uses_own):
        state = self._get_equalizer_target_state()
        if not state:
            self._announce(_("Nenhuma aba de mídia ativa para configurar o equalizador."), ANNOUNCE_ERRORS)
            self._refresh_equalizer_screen()
            return

        if uses_own:
            # A aba parte do que está valendo, então marcar a caixa não muda o som.
            state.equalizer_enabled, state.equalizer_preset_id = self._equalizer_selection(None)
        state.equalizer_custom = bool(uses_own)

        self._apply_equalizer_state_to_current_playback(state)
        self._refresh_equalizer_screen()
        if uses_own:
            self._announce(_("A aba {tab} agora tem um equalizador só dela.").format(tab=state.title), ANNOUNCE_STATE)
        else:
            self._announce(
                _("A aba {tab} voltou a seguir o equalizador de todas as abas.").format(tab=state.title),
                ANNOUNCE_STATE,
            )

    def _validate_equalizer_preset_name(self, name, *, excluding_preset_id=None):
        normalized_name = str(name or "").strip().casefold()
        if not normalized_name:
            return _("Digite um nome para o preset.")

        for preset in self._available_equalizer_presets():
            if preset.preset_id == excluding_preset_id:
                continue
            if preset.name.strip().casefold() == normalized_name:
                return _("Já existe um preset com esse nome. Escolha outro nome.")

        return None

    def _suggest_equalizer_preset_name(self, base_name):
        base_label = str(base_name or _("Preset personalizado")).strip() or _("Preset personalizado")
        candidate = base_label
        sequence = 2
        while self._validate_equalizer_preset_name(candidate) is not None:
            candidate = f"{base_label} {sequence}"
            sequence += 1
        return candidate

    def _ensure_equalizer_preset_dialog(self):
        dialog_class = _equalizer_preset_dialog_class()
        dialog = getattr(self, "_equalizer_preset_dialog", None)
        if isinstance(dialog, dialog_class):
            return dialog

        seed_preset = self._default_equalizer_preset()
        if seed_preset is None:
            return None

        band_frequencies_hz = self._equalizer_band_frequencies()
        dialog = dialog_class(
            self,
            title=_("Novo preset do equalizador"),
            intro_text=_(
                "Crie um preset personalizado. Ele fica salvo nas preferências."
            ),
            band_frequencies_hz=band_frequencies_hz,
            preset_name=self._suggest_equalizer_preset_name(_("Preset personalizado")),
            preamp_db=seed_preset.preamp_db,
            band_gains_db=normalize_band_gains(
                seed_preset.band_gains_db,
                expected_count=len(band_frequencies_hz),
            ),
            validate_name=lambda name: self._validate_equalizer_preset_name(name),
        )
        self._equalizer_preset_dialog = dialog
        return dialog

    def _show_equalizer_preset_dialog(
        self,
        *,
        title,
        intro_text,
        seed_preset,
        preset_name,
        excluding_preset_id=None,
    ):
        band_frequencies_hz = self._equalizer_band_frequencies()
        dialog = self._ensure_equalizer_preset_dialog()
        if dialog is None:
            return None

        expected_band_count = len(band_frequencies_hz)

        dialog.configure_dialog(
            title=title,
            intro_text=intro_text,
            preset_name=preset_name,
            preamp_db=seed_preset.preamp_db,
            band_gains_db=normalize_band_gains(
                seed_preset.band_gains_db,
                expected_count=expected_band_count,
            ),
            validate_name=lambda name: self._validate_equalizer_preset_name(
                name,
                excluding_preset_id=excluding_preset_id,
            ),
            band_frequencies_hz=band_frequencies_hz,
        )
        if dialog.ShowModal() != wx.ID_OK:
            return None
        return dialog.get_preset_payload()

    def _append_custom_equalizer_preset(self, preset, *, refresh=True):
        self.settings.equalizer_custom_presets.append(preset)
        self._save_settings()
        if refresh:
            self._refresh_equalizer_screen()

    def on_create_equalizer_preset(self):
        if not self._ensure_equalizer_available():
            return

        seed_preset = self._default_equalizer_preset()
        if seed_preset is None:
            self._announce(_("Nenhum preset base está disponível para criar um preset novo."), ANNOUNCE_ERRORS)
            return

        payload = self._show_equalizer_preset_dialog(
            title=_("Novo preset do equalizador"),
            intro_text=_(
                "Crie um preset personalizado. Ele fica salvo nas preferências."
            ),
            seed_preset=seed_preset,
            preset_name=self._suggest_equalizer_preset_name(_("Preset personalizado")),
        )
        if payload is None:
            return

        new_preset = create_custom_preset(
            payload["name"],
            payload["preamp_db"],
            normalize_band_gains(
                payload["band_gains_db"],
                expected_count=len(self._equalizer_band_frequencies()),
            ),
        )
        self._append_custom_equalizer_preset(new_preset, refresh=False)
        self._set_equalizer_selection(preset_id=new_preset.preset_id, enabled=True, announce=False)
        self._announce(_("Preset criado e aplicado: {name}.").format(name=new_preset.name), ANNOUNCE_CONFIRMATIONS)

    def _current_equalizer_preset(self):
        _enabled, preset_id = self._equalizer_selection(self._get_equalizer_target_state())
        return self._get_equalizer_preset(preset_id)

    def _replace_custom_equalizer_preset(self, updated_preset, *, refresh=True):
        replaced = False
        updated_presets = []
        for preset in self.settings.equalizer_custom_presets:
            if preset.preset_id == updated_preset.preset_id:
                updated_presets.append(updated_preset)
                replaced = True
            else:
                updated_presets.append(preset)

        if not replaced:
            updated_presets.append(updated_preset)

        self.settings.equalizer_custom_presets = updated_presets
        self._save_settings()
        if refresh:
            self._refresh_equalizer_screen()

    def on_edit_equalizer_preset(self):
        if not self._ensure_equalizer_available():
            return

        preset = self._current_equalizer_preset()
        if preset is None:
            self._announce(_("Nenhum preset selecionado para editar."), ANNOUNCE_ERRORS)
            return

        if preset.is_builtin:
            self._duplicate_equalizer_preset(
                preset,
                title=_("Salvar cópia do preset embutido"),
                intro_text=_(
                    "Presets embutidos são somente leitura. Ajuste os valores abaixo e salve uma cópia personalizada."
                ),
            )
            return

        payload = self._show_equalizer_preset_dialog(
            title=_("Editar preset: {name}").format(name=preset.name),
            intro_text=_("Altere o nome, a pré-amplificação e as bandas do preset personalizado."),
            seed_preset=preset,
            preset_name=preset.name,
            excluding_preset_id=preset.preset_id,
        )
        if payload is None:
            return

        updated_preset = create_custom_preset(
            payload["name"],
            payload["preamp_db"],
            normalize_band_gains(
                payload["band_gains_db"],
                expected_count=len(self._equalizer_band_frequencies()),
            ),
            preset_id=preset.preset_id,
        )
        self._replace_custom_equalizer_preset(updated_preset, refresh=False)
        self._apply_equalizer_state_to_current_playback(self._get_equalizer_target_state())
        self._refresh_equalizer_screen()
        self._announce(_("Preset atualizado: {name}.").format(name=updated_preset.name), ANNOUNCE_CONFIRMATIONS)

    def _duplicate_equalizer_preset(self, preset, *, title, intro_text):
        payload = self._show_equalizer_preset_dialog(
            title=title,
            intro_text=intro_text,
            seed_preset=preset,
            preset_name=self._suggest_equalizer_preset_name(_("{name} personalizado").format(name=preset.name)),
        )
        if payload is None:
            return False

        duplicated_preset = create_custom_preset(
            payload["name"],
            payload["preamp_db"],
            normalize_band_gains(
                payload["band_gains_db"],
                expected_count=len(self._equalizer_band_frequencies()),
            ),
        )
        self._append_custom_equalizer_preset(duplicated_preset, refresh=False)
        self._set_equalizer_selection(preset_id=duplicated_preset.preset_id, enabled=True, announce=False)
        self._announce(
            _("Preset criado e aplicado: {name}.").format(name=duplicated_preset.name),
            ANNOUNCE_CONFIRMATIONS,
        )
        return True

    def on_duplicate_equalizer_preset(self):
        if not self._ensure_equalizer_available():
            return

        preset = self._current_equalizer_preset()
        if preset is None:
            self._announce(_("Nenhum preset selecionado para duplicar."), ANNOUNCE_ERRORS)
            return

        self._duplicate_equalizer_preset(
            preset,
            title=_("Duplicar preset: {name}").format(name=preset.name),
            intro_text=_("Crie uma cópia editável do preset selecionado."),
        )

    def on_delete_equalizer_preset(self):
        if not self._ensure_equalizer_available():
            return

        preset = self._current_equalizer_preset()
        if preset is None:
            self._announce(_("Nenhum preset selecionado para excluir."), ANNOUNCE_ERRORS)
            return

        if preset.is_builtin:
            self._announce(_("Presets embutidos não podem ser excluídos."), ANNOUNCE_ERRORS)
            return

        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        with wx.MessageDialog(
            self,
            _("Deseja realmente excluir o preset {name}?").format(name=preset.name),
            _("Excluir preset do equalizador"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_YES:
                return

        self.settings.equalizer_custom_presets = [
            existing_preset
            for existing_preset in self.settings.equalizer_custom_presets
            if existing_preset.preset_id != preset.preset_id
        ]

        fallback_preset = self._default_equalizer_preset()
        fallback_preset_id = fallback_preset.preset_id if fallback_preset else DEFAULT_EQUALIZER_PRESET_ID
        for state in self.playlists:
            if isinstance(state, PlaylistState) and state.equalizer_preset_id == preset.preset_id:
                state.equalizer_preset_id = fallback_preset_id
        if self.settings.equalizer_preset_id == preset.preset_id:
            self.settings.equalizer_preset_id = fallback_preset_id

        self._save_settings()
        self._apply_equalizer_state_to_current_playback(self._get_equalizer_target_state())
        self._refresh_equalizer_screen()
        self._announce(_("Preset excluído: {name}.").format(name=preset.name), ANNOUNCE_CONFIRMATIONS)
