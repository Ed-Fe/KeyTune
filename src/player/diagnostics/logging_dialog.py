"""Preferências de registro, abertas em Ajuda > Diagnóstico."""

import os

import wx

from ..constants import LOGGING_LEVEL_LABELS, LOGGING_LEVELS
from ..i18n import _
from ..log import get_log_dir
from ..widgets import ROW_BORDER, add_labeled_row, create_group, describe_control, equalize_row_controls


class DiagnosticLoggingDialog(wx.Dialog):
    def __init__(self, parent, *, enabled, level, announce=None):
        super().__init__(parent, title=_("Registro de logs"), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        self._announce = announce
        root = wx.BoxSizer(wx.VERTICAL)

        box, group = create_group(self, _("Registro de logs"))
        self.enabled = wx.CheckBox(box, label=_("Registrar &logs de diagnóstico"))
        describe_control(self.enabled, self.enabled.GetLabelText(), _("Grava um arquivo de log, útil para relatar problemas."))
        self.enabled.SetValue(enabled)
        self.enabled.Bind(wx.EVT_CHECKBOX, self._on_toggle)
        group.Add(self.enabled, 0, wx.ALL | wx.EXPAND, ROW_BORDER)

        level_label = wx.StaticText(box, label=_("&Nível de detalhe") + ":")
        self.level = wx.Choice(box, choices=[LOGGING_LEVEL_LABELS[item] for item in LOGGING_LEVELS])
        describe_control(self.level, _("Nível de detalhe"), _("Quanto mais detalhado, maior o arquivo."))
        self.level.SetSelection(LOGGING_LEVELS.index(level) if level in LOGGING_LEVELS else LOGGING_LEVELS.index("WARNING"))
        self.level.Enable(enabled)
        add_labeled_row(group, level_label, self.level)

        open_folder = wx.Button(box, label=_("Abrir &pasta de logs"))
        open_folder.Bind(wx.EVT_BUTTON, self._on_open_folder)
        group.Add(open_folder, 0, wx.ALL, ROW_BORDER)
        root.Add(group, 0, wx.ALL | wx.EXPAND, 10)

        buttons = self.CreateStdDialogButtonSizer(wx.OK | wx.CANCEL)
        self.FindWindowById(wx.ID_OK).SetLabel(_("&Salvar"))
        self.FindWindowById(wx.ID_CANCEL).SetLabel(_("Cancelar"))
        root.Add(buttons, 0, wx.ALL | wx.EXPAND, 10)

        self.SetSizer(root)
        equalize_row_controls(self)
        self.Fit()
        self.SetMinSize(self.GetSize())
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

    def get_options(self):
        return self.enabled.GetValue(), LOGGING_LEVELS[self.level.GetSelection()]

    def _on_toggle(self, _event):
        enabled = self.enabled.GetValue()
        self.level.Enable(enabled)
        if callable(self._announce):
            self._announce(
                _("Registro de logs ativado. Nível de detalhe disponível.")
                if enabled else _("Registro de logs desativado. Nível de detalhe indisponível.")
            )

    def _on_open_folder(self, _event):
        path = get_log_dir()
        try:
            os.makedirs(path, exist_ok=True)
            if wx.LaunchDefaultApplication(path):
                return
        except OSError:
            pass
        wx.MessageBox(_("Não foi possível abrir a pasta de logs."), _("Registro de logs"), wx.OK | wx.ICON_WARNING, self)
