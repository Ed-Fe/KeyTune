"""Diálogo «Salvar cópia»: o tom, os efeitos que entram na cópia e a pasta de destino.

É a única parte de ``save_copy`` que usa o wx.
"""

from __future__ import annotations

import os

import wx

from ..i18n import _
from ..widgets import (
    ROW_BORDER,
    add_choice_row,
    add_directory_row,
    add_labeled_row,
    create_group,
    describe_control,
    equalize_row_controls,
)


_DESTINATION_SAME_FOLDER = 0
_DESTINATION_OTHER_FOLDER = 1
# Os mesmos limites do tom no player (Shift+[ e Shift+]).
PITCH_MIN_SEMITONES = -12
PITCH_MAX_SEMITONES = 12


class SaveCopyDialog(wx.Dialog):
    """O tom da cópia, uma caixa marcada para cada outro efeito ativo e a pasta onde a cópia fica.

    *choices* são pares ``(id do efeito, rótulo)``, sem o tom: ele tem o campo
    próprio, que começa em *pitch_semitones* (o tom do player).
    """

    def __init__(self, parent, source_path, choices, *, pitch_semitones=0, settings=None):
        super().__init__(
            parent,
            title=_("Salvar cópia"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )
        self._source_path = str(source_path)
        self._settings = settings
        self._effect_ids = [effect for effect, _label in choices]

        panel = wx.Panel(self)
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        intro_label = wx.StaticText(
            panel, label=_("Cópia de “{name}”").format(name=os.path.basename(self._source_path))
        )
        intro_label.Wrap(panel.FromDIP(520))
        root_sizer.Add(intro_label, 0, wx.ALL | wx.EXPAND, 10)

        effects_box, effects_sizer = create_group(panel, _("Efeitos da cópia"))
        pitch_name = _("Tom em semitons")
        pitch_label = wx.StaticText(effects_box, label=_("&Tom em semitons:"))
        self.pitch_ctrl = wx.SpinCtrl(
            effects_box,
            min=PITCH_MIN_SEMITONES,
            max=PITCH_MAX_SEMITONES,
            initial=_clamp_pitch(pitch_semitones),
            name=pitch_name,
        )
        describe_control(self.pitch_ctrl, pitch_name, _("Começa no tom do player; 0 mantém o tom original."))
        add_labeled_row(effects_sizer, pitch_label, self.pitch_ctrl)
        self.effect_checkboxes = []
        for _effect, label in choices:
            # Um "&" no nome de um preset não pode virar tecla de atalho.
            checkbox = wx.CheckBox(effects_box, label=str(label).replace("&", "&&"))
            checkbox.SetValue(True)
            effects_sizer.Add(checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
            self.effect_checkboxes.append(checkbox)
        root_sizer.Add(effects_sizer, 0, wx.LEFT | wx.RIGHT | wx.EXPAND, 10)

        destination_box, destination_sizer = create_group(panel, _("Destino"))
        self.destination_choice = add_choice_row(
            destination_box,
            destination_sizer,
            _("Salvar &em"),
            _("O arquivo original nunca é alterado."),
            [_("Mesma pasta da original"), _("Outra pasta...")],
        )
        self.directory_ctrl = add_directory_row(
            destination_box,
            destination_sizer,
            _("&Outra pasta"),
            _("Só vale com a opção Outra pasta."),
            _("Escolha a pasta da cópia"),
            _("Escolher a pasta da cópia"),
        )
        self.directory_ctrl.SetValue(str(self._remembered("save_copy_directory", "") or "").strip())
        # «Outra pasta» só volta selecionada se houver uma pasta lembrada para usar.
        other_folder = not self._remembered("save_copy_same_folder", True) and bool(self.directory_ctrl.GetValue())
        self.destination_choice.SetSelection(_DESTINATION_OTHER_FOLDER if other_folder else _DESTINATION_SAME_FOLDER)
        self.destination_choice.Bind(wx.EVT_CHOICE, self._on_destination_changed)
        root_sizer.Add(destination_sizer, 0, wx.ALL | wx.EXPAND, 10)

        button_sizer = wx.StdDialogButtonSizer()
        self.save_button = wx.Button(panel, wx.ID_OK, _("&Salvar"))
        self.cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        self.save_button.SetDefault()
        self.save_button.Bind(wx.EVT_BUTTON, self._on_confirm)
        button_sizer.AddButton(self.save_button)
        button_sizer.AddButton(self.cancel_button)
        button_sizer.Realize()
        root_sizer.Add(button_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.EXPAND, 10)

        panel.SetSizer(root_sizer)
        equalize_row_controls(panel)
        frame_sizer = wx.BoxSizer(wx.VERTICAL)
        frame_sizer.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame_sizer)
        self.SetMinSize((self.FromDIP(520), -1))
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()
        self._refresh_destination_controls()

    def _remembered(self, name, fallback):
        return getattr(self._settings, name, fallback) if self._settings is not None else fallback

    # -- Escolhas ----------------------------------------------------------------

    def selected_pitch(self) -> int:
        """O tom escolhido para a cópia, em semitons; 0 deixa o tom original."""
        return _clamp_pitch(self.pitch_ctrl.GetValue())

    def selected_effects(self) -> tuple[str, ...]:
        """Os efeitos marcados, na ordem da lista."""
        return tuple(
            effect for effect, checkbox in zip(self._effect_ids, self.effect_checkboxes) if checkbox.GetValue()
        )

    def _saves_in_other_folder(self) -> bool:
        return self.destination_choice.GetSelection() == _DESTINATION_OTHER_FOLDER

    def saves_in_same_folder(self) -> bool:
        return not self._saves_in_other_folder()

    def other_directory(self) -> str:
        """Pasta digitada ou escolhida em «Outra pasta», para lembrar depois."""
        return self.directory_ctrl.GetValue().strip()

    def output_directory(self) -> str:
        """Onde a cópia fica: a pasta da original ou a outra escolhida."""
        if self._saves_in_other_folder():
            return self.other_directory()
        return os.path.dirname(self._source_path)

    def store_choices(self, settings):
        """Guarda em *settings* o destino escolhido, para o próximo diálogo abrir igual."""
        settings.save_copy_same_folder = self.saves_in_same_folder()
        settings.save_copy_directory = self.other_directory() or settings.save_copy_directory

    # -- Eventos -----------------------------------------------------------------

    def _on_destination_changed(self, _event):
        self._refresh_destination_controls()

    def _refresh_destination_controls(self):
        # O campo de pasta só vale para «Outra pasta».
        other = self._saves_in_other_folder()
        self.directory_ctrl.Enable(other)
        self.directory_ctrl.browse_button.Enable(other)

    def _on_confirm(self, _event):
        if not self.selected_effects() and not self.selected_pitch():
            # Uma caixa, como a da pasta abaixo: um aviso só falado sumiria com
            # os avisos de erro desligados, e Salvar pareceria não fazer nada.
            wx.MessageBox(
                _("Mude o tom ou deixe pelo menos um efeito marcado para salvar a cópia."),
                _("Salvar cópia"),
                wx.OK | wx.ICON_WARNING,
                self,
            )
            self.pitch_ctrl.SetFocus()
            return
        if self._saves_in_other_folder() and not self.other_directory():
            wx.MessageBox(
                _("Escolha uma pasta de destino para a cópia."),
                _("Salvar cópia"),
                wx.OK | wx.ICON_WARNING,
                self,
            )
            self.directory_ctrl.SetFocus()
            return
        self.EndModal(wx.ID_OK)


def _clamp_pitch(value) -> int:
    try:
        semitones = int(value)
    except (TypeError, ValueError):
        return 0
    return max(PITCH_MIN_SEMITONES, min(PITCH_MAX_SEMITONES, semitones))
