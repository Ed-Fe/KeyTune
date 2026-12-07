"""Diálogo mostrado ao baixar a mídia atual (Ctrl+Shift+B)."""

from __future__ import annotations

from dataclasses import replace

import wx

from ..i18n import _
from ..reading_dialog import add_reading_field
from ..widgets import ROW_BORDER, create_group, describe_control, equalize_row_controls
from .names import MAX_PATTERN_LENGTH, InvalidNamePattern, default_pattern, parse_pattern, preferred_stem
from .options import AUDIO_QUALITY_SPECS, DOWNLOAD_KIND_VIDEO
from .panel import DownloadOptionsPanel
from .plan import DownloadItem, download_file_stem


class DownloadDialog(wx.Dialog):
    def __init__(self, parent, settings, *, media_title="", item_count=1, sample=None, number_by_default=False):
        super().__init__(
            parent,
            title=_("Baixar mídia"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )

        panel = wx.Panel(self)
        root_sizer = wx.BoxSizer(wx.VERTICAL)

        if item_count > 1:
            intro = _("Baixar {count} itens").format(count=item_count)
        elif media_title:
            intro = _("Baixar “{title}”").format(title=media_title)
        else:
            intro = ""
        if intro:
            intro_label = wx.StaticText(panel, label=intro)
            intro_label.Wrap(520)
            root_sizer.Add(intro_label, 0, wx.ALL | wx.EXPAND, 10)

        self.options_panel = DownloadOptionsPanel(panel, kind_label=_("&O que baixar"))
        self.options_panel.set_values(
            kind=settings.download_kind,
            audio_quality=settings.download_audio_quality,
            video_quality=settings.download_video_quality,
            sample_rate=settings.download_sample_rate,
            directory=settings.download_directory,
        )
        root_sizer.Add(self.options_panel, 1, wx.LEFT | wx.RIGHT | wx.EXPAND, 4)

        self._sample = sample or DownloadItem("", media_title)
        self._build_naming_controls(panel, root_sizer, number_by_default, settings.download_name_pattern)
        self._refresh_preview()
        self.options_panel.Bind(wx.EVT_CHOICE, self._on_naming_changed)

        self.always_ask_checkbox = wx.CheckBox(panel, label=_("Sempre &mostrar este diálogo ao baixar"))
        self.always_ask_checkbox.SetName(_("Sempre mostrar este diálogo ao baixar"))
        self.always_ask_checkbox.SetToolTip(
            _(
                "Desmarcado, o download começa direto com as opções da guia Download das Preferências, "
                "sem perguntar."
            )
        )
        self.always_ask_checkbox.SetValue(settings.download_always_ask)
        root_sizer.Add(self.always_ask_checkbox, 0, wx.ALL | wx.EXPAND, 10)

        button_sizer = wx.StdDialogButtonSizer()
        self.download_button = wx.Button(panel, wx.ID_OK, _("&Baixar"))
        self.cancel_button = wx.Button(panel, wx.ID_CANCEL, _("&Cancelar"))
        self.download_button.SetDefault()
        self.download_button.Bind(wx.EVT_BUTTON, self._on_confirm)
        button_sizer.AddButton(self.download_button)
        button_sizer.AddButton(self.cancel_button)
        button_sizer.Realize()
        root_sizer.Add(button_sizer, 0, wx.ALL | wx.EXPAND, 10)

        equalize_row_controls(self)
        panel.SetSizer(root_sizer)
        frame_sizer = wx.BoxSizer(wx.VERTICAL)
        frame_sizer.Add(panel, 1, wx.EXPAND)
        self.SetSizerAndFit(frame_sizer)
        self.SetMinSize((560, 0))
        self.SetEscapeId(wx.ID_CANCEL)
        self.CentreOnParent()

    def _build_naming_controls(self, parent, root_sizer, number_by_default, name_pattern):
        group, sizer = create_group(parent, _("Nome do arquivo"))
        self.number_checkbox = wx.CheckBox(group, label=_("Numerar na ordem da playlist"))
        self.number_checkbox.Enable(bool(self._sample.position))
        self.number_checkbox.SetValue(bool(self._sample.position and number_by_default))
        sizer.Add(self.number_checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)
        self.personalize_checkbox = wx.CheckBox(group, label=_("Personalizar nome do arquivo"))
        self.personalize_checkbox.SetValue(bool(name_pattern))
        sizer.Add(self.personalize_checkbox, 0, wx.ALL | wx.EXPAND, ROW_BORDER)

        label = _("Modelo do nome do arquivo")
        model_label = wx.StaticText(group, label=f"{label}:")
        self.pattern_ctrl = wx.TextCtrl(group, value=name_pattern or default_pattern())
        self.pattern_ctrl.SetMaxLength(MAX_PATTERN_LENGTH)
        describe_control(self.pattern_ctrl, label, _("A extensão do arquivo é escolhida automaticamente."))
        sizer.Add(model_label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, ROW_BORDER)
        sizer.Add(self.pattern_ctrl, 0, wx.ALL | wx.EXPAND, ROW_BORDER)

        self.insert_button = wx.Button(group, label=_("Inserir campo"))
        sizer.Add(self.insert_button, 0, wx.ALL, ROW_BORDER)
        self.preview_ctrl = add_reading_field(group, sizer, _("Prévia"), "", border=ROW_BORDER)
        self.preview_ctrl.SetMinSize(self.FromDIP((320, 43)))
        root_sizer.Add(sizer, 0, wx.ALL | wx.EXPAND, 8)

        self.number_checkbox.Bind(wx.EVT_CHECKBOX, self._on_naming_changed)
        self.personalize_checkbox.Bind(wx.EVT_CHECKBOX, self._on_naming_changed)
        self.pattern_ctrl.Bind(wx.EVT_TEXT, self._on_naming_changed)
        self.insert_button.Bind(wx.EVT_BUTTON, self._on_insert_field)

    def _on_insert_field(self, _event):
        fields = []
        if self._sample.position:
            fields.append((_("Número"), _("número")))
        fields.extend(((_("Artista"), _("artista")), (_("Título"), _("título"))))
        if self._sample.playlist:
            fields.append((_("Playlist"), "playlist"))

        menu = wx.Menu()
        try:
            for label, field in fields:
                menu_item = menu.Append(wx.ID_ANY, label)

                def insert(_event, token=field):
                    self.pattern_ctrl.WriteText("{" + token + "}")
                    self.pattern_ctrl.SetFocus()
                menu.Bind(wx.EVT_MENU, insert, menu_item)
            self.insert_button.PopupMenu(menu)
        finally:
            menu.Destroy()

    def _on_naming_changed(self, event):
        self._refresh_preview()
        event.Skip()

    def _refresh_preview(self):
        enabled = self.personalize_checkbox.GetValue()
        self.pattern_ctrl.Enable(enabled)
        self.insert_button.Enable(enabled)
        choice = self.get_choice()
        try:
            stem = preferred_stem(self._sample, choice, download_file_stem(self._sample.title))
        except InvalidNamePattern as exc:
            preview = str(exc)
        else:
            if not stem:
                stem = _("Título da mídia")
            extension = "mp4" if choice.kind == DOWNLOAD_KIND_VIDEO else AUDIO_QUALITY_SPECS[choice.audio_quality].codec
            preview = f"{stem}.{extension}" if extension else _("{name} (extensão do original)").format(name=stem)
        if self.preview_ctrl.GetValue() != preview:
            self.preview_ctrl.ChangeValue(preview)
            self.preview_ctrl.SetInsertionPoint(0)

    def get_choice(self):
        return replace(
            self.options_panel.get_choice(),
            number_playlist=self.number_checkbox.GetValue(),
            name_pattern=self.pattern_ctrl.GetValue() if self.personalize_checkbox.GetValue() else "",
        )

    def get_directory_setting(self):
        return self.options_panel.get_directory_setting()

    def always_ask(self):
        return self.always_ask_checkbox.GetValue()

    def _on_confirm(self, _event):
        if not self.options_panel.get_choice().directory:
            wx.MessageBox(
                _("Escolha uma pasta de destino para o download."),
                _("Baixar mídia"),
                wx.OK | wx.ICON_WARNING,
                self,
            )
            self.options_panel.directory_ctrl.SetFocus()
            return
        if self.personalize_checkbox.GetValue():
            try:
                parse_pattern(self.pattern_ctrl.GetValue())
            except InvalidNamePattern as exc:
                wx.MessageBox(str(exc), _("Baixar mídia"), wx.OK | wx.ICON_WARNING, self)
                self.pattern_ctrl.SetFocus()
                return
        self.EndModal(wx.ID_OK)
