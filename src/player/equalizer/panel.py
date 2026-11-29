import wx

from ..accessibility import attach_named_accessible
from ..i18n import _
from ..reading_dialog import create_reading_field
from ..widgets import ROW_BORDER, add_choice_row, create_group, describe_control
from ..replaygain import REPLAYGAIN_MODES, normalize_replaygain_mode, replaygain_mode_labels
from .dynamics import COMPRESSOR_MODES, compressor_mode_labels
from .effects import EFFECTS, effect_labels
from .models import format_frequency_label


class EqualizerTabPanel(wx.Panel):
    def __init__(
        self,
        parent,
        *,
        on_toggle_own,
        on_toggle_enabled,
        on_select_preset,
        on_create_preset,
        on_edit_preset,
        on_duplicate_preset,
        on_delete_preset,
        on_select_compressor,
        on_select_effect=None,
        on_toggle_normalization=None,
        on_toggle_skip_silence=None,
        on_select_replaygain=None,
    ):
        super().__init__(parent, style=wx.TAB_TRAVERSAL)

        self._choice_preset_ids = []
        self._updating_controls = False
        self._on_toggle_own = on_toggle_own
        self._on_toggle_enabled = on_toggle_enabled
        self._on_select_preset = on_select_preset
        self._on_create_preset = on_create_preset
        self._on_edit_preset = on_edit_preset
        self._on_duplicate_preset = on_duplicate_preset
        self._on_delete_preset = on_delete_preset
        self._on_select_compressor = on_select_compressor
        self._on_select_effect = on_select_effect
        self._on_toggle_normalization = on_toggle_normalization
        self._on_toggle_skip_silence = on_toggle_skip_silence
        self._on_select_replaygain = on_select_replaygain
        self._band_value_labels = []

        root_sizer = wx.BoxSizer(wx.VERTICAL)

        intro_label = wx.StaticText(
            self,
            label=_(
                "O equalizador vale para todas as abas. "
                "Uma aba só tem um ajuste diferente se você marcar a caixa para usar um equalizador só nela."
            ),
        )
        intro_label.Wrap(620)
        root_sizer.Add(intro_label, 0, wx.ALL | wx.EXPAND, 10)

        box, context_box = create_group(self, _("Onde vale"))
        self.target_tab_label = wx.StaticText(box, label=_("Aba alvo: nenhuma"))
        self.target_tab_label.SetName(_("Aba de mídia alvo do equalizador"))
        context_box.Add(self.target_tab_label, 0, wx.ALL | wx.EXPAND, 6)
        root_sizer.Add(context_box, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        attach_named_accessible(
            self.target_tab_label,
            name=_("Aba de mídia alvo do equalizador"),
            value_provider=lambda: self.target_tab_label.GetLabel(),
        )

        self.own_checkbox = wx.CheckBox(box, label=_("Usar um equalizador só para esta a&ba"))
        describe_control(
            self.own_checkbox,
            _("Usar um equalizador só para esta aba"),
            _("Desmarcada, a aba segue o equalizador de todas as abas."),
        )
        context_box.Add(self.own_checkbox, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 6)

        box, controls_box = create_group(self, _("Preset ativo"))
        self.enable_checkbox = wx.CheckBox(box, label=_("Ativar &equalizador"))
        self.enable_checkbox.SetName(_("Ativar equalizador"))
        self.enable_checkbox.SetToolTip(_("Liga ou desliga o equalizador."))

        preset_label = wx.StaticText(box, label=_("Prese&t:"))
        self.preset_choice = wx.Choice(box)
        self.preset_choice.SetName(_("Preset do equalizador"))
        self.preset_choice.SetToolTip(_("Escolha o preset do equalizador."))

        preset_description_label = wx.StaticText(box, label=_("Descr&ição do preset:"))
        self.preset_description_ctrl = create_reading_field(box, _("Descrição do preset atual"))
        self.preset_description_ctrl.SetMinSize((-1, 72))
        self.preset_description_ctrl.SetToolTip(
            _("Mostra a descrição do preset atualmente selecionado. Campo somente leitura.")
        )

        button_sizer = wx.BoxSizer(wx.HORIZONTAL)
        self.new_button = wx.Button(box, label=_("&Novo..."))
        self.edit_button = wx.Button(box, label=_("&Editar..."))
        self.duplicate_button = wx.Button(box, label=_("&Duplicar..."))
        self.delete_button = wx.Button(box, label=_("E&xcluir"))

        self._configure_action_button(
            self.new_button,
            name=_("Novo preset do equalizador"),
        )
        self._configure_action_button(
            self.edit_button,
            name=_("Editar preset do equalizador"),
        )
        self._configure_action_button(
            self.duplicate_button,
            name=_("Duplicar preset do equalizador"),
        )
        self._configure_action_button(
            self.delete_button,
            name=_("Excluir preset do equalizador"),
        )

        for button in (self.new_button, self.edit_button, self.duplicate_button, self.delete_button):
            button_sizer.Add(button, 0, wx.RIGHT, 8)

        controls_box.Add(self.enable_checkbox, 0, wx.ALL | wx.EXPAND, 6)
        controls_box.Add(preset_label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 6)
        controls_box.Add(self.preset_choice, 0, wx.ALL | wx.EXPAND, 6)
        controls_box.Add(preset_description_label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 6)
        controls_box.Add(self.preset_description_ctrl, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 6)
        controls_box.Add(button_sizer, 0, wx.ALL | wx.EXPAND, 6)
        root_sizer.Add(controls_box, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        box, effects_box = create_group(self, _("Efeitos"))
        labels = effect_labels()
        self.effect_choice = add_choice_row(
            box,
            effects_box,
            _("Efeito es&pecial"),
            _("Vale para todas as abas, com ou sem equalizador."),
            [labels[effect] for effect in EFFECTS],
        )
        labels = compressor_mode_labels()
        self.compressor_choice = add_choice_row(
            box,
            effects_box,
            _("&Compressor"),
            _("Vale para todas as abas, com ou sem equalizador."),
            [labels[mode] for mode in COMPRESSOR_MODES],
        )
        self.normalization_checkbox = wx.CheckBox(box, label=_("Nor&malizar volume"))
        describe_control(
            self.normalization_checkbox,
            _("Normalizar volume"),
            _("Mídias gravadas baixo e alto tocam com volume parecido, em todas as abas."),
        )
        effects_box.Add(self.normalization_checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        labels = replaygain_mode_labels()
        self.replaygain_choice = add_choice_row(
            box,
            effects_box,
            _("&ReplayGain"),
            _("Usa o ganho gravado nas tags dos arquivos; neles, a normalização fica de fora."),
            [labels[mode] for mode in REPLAYGAIN_MODES],
        )
        self.skip_silence_checkbox = wx.CheckBox(box, label=_("P&ular silêncio"))
        describe_control(
            self.skip_silence_checkbox,
            _("Pular silêncio"),
            _("As pausas longas passam rápido, bom para podcasts e audiolivros. Rádios ao vivo tocam normal."),
        )
        effects_box.Add(self.skip_silence_checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        root_sizer.Add(effects_box, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        box, values_box = create_group(self, _("Resumo do preset"))
        self._values_parent = box
        values_help = wx.StaticText(
            box,
            label=_("Os valores abaixo mostram a curva do preset atualmente selecionado."),
        )
        values_help.Wrap(600)
        values_box.Add(values_help, 0, wx.ALL | wx.EXPAND, 6)

        values_grid = wx.FlexGridSizer(cols=2, hgap=10, vgap=8)
        values_grid.AddGrowableCol(1, 1)
        values_grid.Add(wx.StaticText(box, label=_("Pré-amplificação:")), 0, wx.ALIGN_CENTER_VERTICAL)
        self.preamp_value_label = wx.StaticText(box, label="0.0 dB")
        self.preamp_value_label.SetName(_("Pré-amplificação atual do preset"))
        values_grid.Add(self.preamp_value_label, 0, wx.ALIGN_CENTER_VERTICAL)
        values_box.Add(values_grid, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 6)

        attach_named_accessible(
            self.preamp_value_label,
            name=_("Pré-amplificação atual do preset"),
            value_provider=lambda: self.preamp_value_label.GetLabel(),
        )

        self._values_grid = values_grid
        root_sizer.Add(values_box, 1, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        self.SetSizer(root_sizer)

        self.own_checkbox.Bind(wx.EVT_CHECKBOX, self.on_toggle_own)
        self.enable_checkbox.Bind(wx.EVT_CHECKBOX, self.on_toggle_enabled)
        self.preset_choice.Bind(wx.EVT_CHOICE, self.on_select_preset)
        self.new_button.Bind(wx.EVT_BUTTON, lambda _event: self._on_create_preset())
        self.edit_button.Bind(wx.EVT_BUTTON, lambda _event: self._on_edit_preset())
        self.duplicate_button.Bind(wx.EVT_BUTTON, lambda _event: self._on_duplicate_preset())
        self.delete_button.Bind(wx.EVT_BUTTON, lambda _event: self._on_delete_preset())
        self.compressor_choice.Bind(wx.EVT_CHOICE, self.on_select_compressor)
        self.effect_choice.Bind(wx.EVT_CHOICE, self.on_select_effect)
        self.normalization_checkbox.Bind(wx.EVT_CHECKBOX, self.on_toggle_normalization)
        self.skip_silence_checkbox.Bind(wx.EVT_CHECKBOX, self.on_toggle_skip_silence)
        self.replaygain_choice.Bind(wx.EVT_CHOICE, self.on_select_replaygain)

    def _configure_action_button(self, button, *, name):
        button.SetName(name)

    def _update_action_buttons(self, selected_preset):
        has_selection = selected_preset is not None
        is_builtin = bool(has_selection and selected_preset.is_builtin)

        if is_builtin:
            self.edit_button.SetLabel(_("&Salvar cópia..."))
            self._configure_action_button(
                self.edit_button,
                name=_("Salvar cópia do preset do equalizador"),
            )
        else:
            self.edit_button.SetLabel(_("&Editar..."))
            self._configure_action_button(
                self.edit_button,
                name=_("Editar preset do equalizador"),
            )

        self._configure_action_button(
            self.duplicate_button,
            name=_("Duplicar preset do equalizador"),
        )

        self.edit_button.Enable(has_selection)
        self.duplicate_button.Enable(bool(has_selection and not is_builtin))
        self.delete_button.Enable(bool(has_selection and not is_builtin))

    def _preset_description_text(self, selected_preset):
        if selected_preset is None:
            return _("Nenhum preset selecionado.")

        description = str(getattr(selected_preset, "description", "") or "").strip()
        if description:
            return description

        if selected_preset.is_builtin:
            return _("Preset embutido sem descrição adicional.")

        return _("Preset personalizado sem descrição adicional.")

    def _preset_choice_help_text(self, selected_preset):
        description = self._preset_description_text(selected_preset)
        return _("Escolha o preset do equalizador. Descrição do preset atual: {desc}").format(desc=description)

    def update_view(
        self,
        *,
        target_tab_title,
        uses_own,
        can_use_own,
        equalizer_enabled,
        presets,
        selected_preset_id,
        selected_preset,
        band_frequencies_hz,
        compressor_mode=COMPRESSOR_MODES[0],
        effect=EFFECTS[0],
        normalization_enabled=False,
        skip_silence_enabled=False,
        replaygain_mode=REPLAYGAIN_MODES[0],
    ):
        self.Freeze()
        self._updating_controls = True
        try:
            self.target_tab_label.SetLabel(_("Aba alvo: {title}").format(title=target_tab_title))
            self.own_checkbox.SetValue(bool(uses_own))
            self.own_checkbox.Enable(bool(can_use_own))
            self.enable_checkbox.SetValue(bool(equalizer_enabled))

            self.preset_choice.Clear()
            self._choice_preset_ids = []
            for preset in presets:
                suffix = _(" (embutido)") if preset.is_builtin else ""
                self.preset_choice.Append(f"{preset.name}{suffix}")
                self._choice_preset_ids.append(preset.preset_id)

            selection_index = 0
            if selected_preset_id in self._choice_preset_ids:
                selection_index = self._choice_preset_ids.index(selected_preset_id)
            elif selected_preset and selected_preset.preset_id in self._choice_preset_ids:
                selection_index = self._choice_preset_ids.index(selected_preset.preset_id)

            if self._choice_preset_ids:
                self.preset_choice.SetSelection(selection_index)

            rows_added = self._refresh_value_rows(band_frequencies_hz)
            preset_description = self._preset_description_text(selected_preset)
            self.preset_description_ctrl.ChangeValue(preset_description)
            self.preset_description_ctrl.SetInsertionPoint(0)
            preset_choice_help_text = self._preset_choice_help_text(selected_preset)
            self.preset_choice.SetToolTip(preset_choice_help_text)
            self.preamp_value_label.SetLabel(
                f"{selected_preset.preamp_db:+.1f} dB" if selected_preset else "0.0 dB"
            )

            selected_band_gains = list(selected_preset.band_gains_db) if selected_preset else []
            for label, gain_db in zip(self._band_value_labels, selected_band_gains):
                label.SetLabel(f"{gain_db:+.1f} dB")

            if len(selected_band_gains) < len(self._band_value_labels):
                for label in self._band_value_labels[len(selected_band_gains):]:
                    label.SetLabel("0.0 dB")

            self._update_action_buttons(selected_preset)
            if compressor_mode in COMPRESSOR_MODES:
                self.compressor_choice.SetSelection(COMPRESSOR_MODES.index(compressor_mode))
            if effect in EFFECTS:
                self.effect_choice.SetSelection(EFFECTS.index(effect))
            self.normalization_checkbox.SetValue(bool(normalization_enabled))
            self.skip_silence_checkbox.SetValue(bool(skip_silence_enabled))
            self.replaygain_choice.SetSelection(REPLAYGAIN_MODES.index(normalize_replaygain_mode(replaygain_mode)))
            if rows_added:
                self.Layout()
        finally:
            self._updating_controls = False
            self.Thaw()

    def _refresh_value_rows(self, band_frequencies_hz):
        rows_added = False
        while len(self._band_value_labels) < len(band_frequencies_hz):
            frequency_index = len(self._band_value_labels)
            frequency_label = wx.StaticText(self._values_parent, label=f"{format_frequency_label(band_frequencies_hz[frequency_index])}:")
            value_label = wx.StaticText(self._values_parent, label="0.0 dB")
            self._values_grid.Add(frequency_label, 0, wx.ALIGN_CENTER_VERTICAL)
            self._values_grid.Add(value_label, 0, wx.ALIGN_CENTER_VERTICAL)
            self._band_value_labels.append(value_label)
            rows_added = True

        return rows_added

    def on_toggle_own(self, event):
        if self._updating_controls:
            event.Skip()
            return

        self._on_toggle_own(self.own_checkbox.GetValue())

    def on_toggle_enabled(self, event):
        if self._updating_controls:
            event.Skip()
            return

        self._on_toggle_enabled(self.enable_checkbox.GetValue())

    def on_select_effect(self, event):
        if self._updating_controls or self._on_select_effect is None:
            event.Skip()
            return

        selection = self.effect_choice.GetSelection()
        if 0 <= selection < len(EFFECTS):
            self._on_select_effect(EFFECTS[selection])

    def on_toggle_normalization(self, event):
        if self._updating_controls or self._on_toggle_normalization is None:
            event.Skip()
            return

        self._on_toggle_normalization(self.normalization_checkbox.GetValue())

    def on_select_replaygain(self, event):
        if self._updating_controls or self._on_select_replaygain is None:
            event.Skip()
            return

        selection = self.replaygain_choice.GetSelection()
        if 0 <= selection < len(REPLAYGAIN_MODES):
            self._on_select_replaygain(REPLAYGAIN_MODES[selection])

    def on_toggle_skip_silence(self, event):
        if self._updating_controls or self._on_toggle_skip_silence is None:
            event.Skip()
            return

        self._on_toggle_skip_silence(self.skip_silence_checkbox.GetValue())

    def on_select_compressor(self, event):
        if self._updating_controls:
            event.Skip()
            return

        selection = self.compressor_choice.GetSelection()
        if 0 <= selection < len(COMPRESSOR_MODES):
            self._on_select_compressor(COMPRESSOR_MODES[selection])

    def on_select_preset(self, event):
        if self._updating_controls:
            event.Skip()
            return

        selection = self.preset_choice.GetSelection()
        if not 0 <= selection < len(self._choice_preset_ids):
            return

        self._on_select_preset(self._choice_preset_ids[selection])
