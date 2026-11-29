"""A lista de capítulos da mídia atual: escolher um e ir direto para ele."""

import wx

from ..i18n import _


class ChapterListDialog(wx.Dialog):
    """Mostra os capítulos com o atual selecionado; ``Enter`` vai ao escolhido.

    O diálogo só escolhe: quem o abriu lê ``get_selected_index()`` depois de
    ``ShowModal() == wx.ID_OK`` e faz o salto.
    """

    def __init__(self, parent, labels=(), selected_index=0, media_title=""):
        title = (
            _("Capítulos de {title}").format(title=media_title) if media_title else _("Capítulos da mídia atual")
        )
        super().__init__(parent, title=title, style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)

        root_sizer = wx.BoxSizer(wx.VERTICAL)

        # O rótulo vem logo antes da lista: é ele que dá o nome dela ao leitor de tela.
        list_label = wx.StaticText(self, label=_("&Capítulos:"))
        self.chapters_list = wx.ListBox(self, choices=list(labels), style=wx.LB_SINGLE)
        root_sizer.Add(list_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, 10)
        root_sizer.Add(self.chapters_list, 1, wx.ALL | wx.EXPAND, 10)

        button_sizer = wx.BoxSizer(wx.HORIZONTAL)
        self.go_button = wx.Button(self, wx.ID_OK, _("&Ir para o capítulo"))
        self.close_button = wx.Button(self, wx.ID_CANCEL, _("&Fechar"))
        self.go_button.SetDefault()
        button_sizer.Add(self.go_button, 0, wx.RIGHT, 8)
        button_sizer.Add(self.close_button, 0)
        root_sizer.Add(button_sizer, 0, wx.ALL | wx.ALIGN_RIGHT, 10)

        self.SetSizer(root_sizer)
        self.SetMinSize(self.FromDIP(wx.Size(460, 360)))
        self.Fit()
        self.SetEscapeId(wx.ID_CANCEL)
        self.SetAffirmativeId(wx.ID_OK)
        self.CentreOnParent()

        count = self.chapters_list.GetCount()
        self.go_button.Enable(count > 0)
        if count:
            self.chapters_list.SetSelection(max(0, min(int(selected_index or 0), count - 1)))
        self.chapters_list.Bind(wx.EVT_LISTBOX_DCLICK, self._on_activate)
        self.chapters_list.Bind(wx.EVT_KEY_DOWN, self._on_list_key_down)

    def get_selected_index(self):
        selection = self.chapters_list.GetSelection()
        return None if selection == wx.NOT_FOUND else selection

    def _on_activate(self, _event):
        if self.get_selected_index() is not None:
            self.EndModal(wx.ID_OK)

    def _on_list_key_down(self, event):
        if event.GetKeyCode() in (wx.WXK_RETURN, wx.WXK_NUMPAD_ENTER) and not event.HasAnyModifiers():
            self._on_activate(event)
            return
        event.Skip()
