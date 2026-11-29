import wx

from ..i18n import _
from ..widgets import add_choice_row, equalize_row_controls
from .autodj_settings import PlaylistAutoDJSettings, playlist_autodj_choices, resolve_autodj_settings


class PlaylistAutoDJDialog(wx.Dialog):
    """AutoDJ e crossfade de uma playlist só.

    Cada campo começa em «Seguir as preferências», que diz o valor de agora;
    só o que for mudado aqui fica guardado na playlist.
    """

    def __init__(self, parent, playlist_title, app_settings, playlist_settings=None):
        super().__init__(
            parent,
            title=_("AutoDJ da playlist {title}").format(title=playlist_title),
            style=wx.DEFAULT_DIALOG_STYLE,
        )
        self._app_settings = app_settings
        self._choices = playlist_autodj_choices(app_settings)
        current = playlist_settings if isinstance(playlist_settings, PlaylistAutoDJSettings) else PlaylistAutoDJSettings()

        root_sizer = wx.BoxSizer(wx.VERTICAL)
        # Cinco linhas curtas: sem grupos, para não pôr um grupo em volta de um campo só.
        fields_sizer = wx.BoxSizer(wx.VERTICAL)
        self.enabled_choice = self._add_field(
            fields_sizer, "enabled", _("&AutoDJ"), _("Liga ou desliga o AutoDJ só nesta playlist.")
        )
        self.profile_choice = self._add_field(
            fields_sizer, "profile", _("&Perfil"), _("Estilo da sequência e das transições.")
        )
        self.beats_choice = self._add_field(
            fields_sizer, "beats", _("Duração da &transição"), _("Batidas de sobreposição entre duas faixas.")
        )
        self.transition_sounds_choice = self._add_field(
            fields_sizer,
            "transition_sounds",
            _("&Efeitos de DJ"),
            _("Um efeito curto no início de cada transição."),
        )
        self.crossfade_choice = self._add_field(
            fields_sizer,
            "crossfade_seconds",
            _("&Crossfade"),
            _("Sobreposição entre duas faixas quando o AutoDJ não prepara a transição."),
        )
        root_sizer.Add(fields_sizer, 0, wx.ALL | wx.EXPAND, 12)

        button_sizer = self.CreateStdDialogButtonSizer(wx.OK | wx.CANCEL)
        if button_sizer is not None:
            ok_button = self.FindWindow(wx.ID_OK)
            if ok_button is not None:
                ok_button.SetLabel(_("&Salvar"))
            cancel_button = self.FindWindow(wx.ID_CANCEL)
            if cancel_button is not None:
                cancel_button.SetLabel(_("Cancela&r"))
            root_sizer.Add(button_sizer, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 12)

        self._controls = {
            "enabled": self.enabled_choice,
            "profile": self.profile_choice,
            "beats": self.beats_choice,
            "transition_sounds": self.transition_sounds_choice,
            "crossfade_seconds": self.crossfade_choice,
        }
        for field_name, control in self._controls.items():
            self._select_value(field_name, control, getattr(current, field_name))

        self.SetSizer(root_sizer)
        equalize_row_controls(self)
        self.Fit()
        self.SetEscapeId(wx.ID_CANCEL)
        self.SetAffirmativeId(wx.ID_OK)
        self.CentreOnParent()

        self.enabled_choice.Bind(wx.EVT_CHOICE, self._on_enabled_changed)
        self._refresh_enabled_state()
        self.enabled_choice.SetFocus()

    def _add_field(self, sizer, field_name, label, help_text):
        labels = [option_label for _value, option_label in self._choices[field_name]]
        return add_choice_row(self, sizer, label, help_text, labels)

    def _select_value(self, field_name, control, value):
        values = [option_value for option_value, _label in self._choices[field_name]]
        control.SetSelection(values.index(value) if value in values else 0)

    def _value(self, field_name):
        options = self._choices[field_name]
        selection = self._controls[field_name].GetSelection()
        if not 0 <= selection < len(options):
            return None
        return options[selection][0]

    def get_settings(self):
        """O que a playlist guarda: ``None`` em cada campo que segue as preferências."""
        return PlaylistAutoDJSettings(**{field_name: self._value(field_name) for field_name in self._controls})

    def _on_enabled_changed(self, _event):
        was_enabled = self.profile_choice.IsEnabled()
        self._refresh_enabled_state()
        enabled = self.profile_choice.IsEnabled()
        if enabled != was_enabled:
            if enabled:
                self._announce_from_parent(_("AutoDJ ligado nesta playlist. Perfil, transição e efeitos disponíveis."))
            else:
                self._announce_from_parent(_("AutoDJ desligado nesta playlist."))

    def _refresh_enabled_state(self):
        # Perfil, batidas e efeitos só valem com o AutoDJ ligado; o crossfade vale sempre.
        enabled = resolve_autodj_settings(self._app_settings, self.get_settings()).enabled
        for control in (self.profile_choice, self.beats_choice, self.transition_sounds_choice):
            control.Enable(enabled)

    def _announce_from_parent(self, message):
        announce = getattr(self.GetParent(), "_announce", None)
        if callable(announce):
            announce(message)
