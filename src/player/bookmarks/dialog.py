"""A lista de marcadores da mídia atual: ir, criar, renomear e apagar."""

import wx

from ..i18n import _


class BookmarkListDialog(wx.Dialog):
    """Gerencia os marcadores da mídia que está tocando.

    Cada ação passa pelos callbacks do frame e a lista é relida em seguida, então
    ela sempre mostra o que está gravado. ``Ir para o marcador`` fecha o diálogo
    com ``wx.ID_OK`` e ``get_chosen_bookmark_id()`` diz qual foi escolhido.

    - ``get_entries()`` devolve ``[(id, rótulo da linha)]`` em ordem na faixa;
    - ``get_name(id)`` devolve o nome gravado (vazio quando não tem);
    - ``on_add()`` cria um marcador na posição atual e devolve o id, ou ``None``;
    - ``on_rename(id, nome)`` e ``on_remove(id)`` devolvem se deu certo.
    """

    def __init__(
        self,
        parent,
        *,
        get_entries,
        get_name=None,
        on_add=None,
        on_rename=None,
        on_remove=None,
        announce=None,
        media_title="",
        selected_id=None,
    ):
        title = (
            _("Marcadores de {title}").format(title=media_title) if media_title else _("Marcadores da mídia atual")
        )
        super().__init__(parent, title=title, style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)

        self._get_entries = get_entries
        self._get_name = get_name
        self._on_add = on_add
        self._on_rename = on_rename
        self._on_remove = on_remove
        self._announce = announce
        self._entries = []
        self._chosen_id = None

        root_sizer = wx.BoxSizer(wx.VERTICAL)

        list_label = wx.StaticText(self, label=_("&Marcadores:"))
        self.bookmarks_list = wx.ListBox(self, style=wx.LB_SINGLE)
        root_sizer.Add(list_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, 10)
        root_sizer.Add(self.bookmarks_list, 1, wx.ALL | wx.EXPAND, 10)

        action_sizer = wx.BoxSizer(wx.HORIZONTAL)
        self.go_button = wx.Button(self, wx.ID_OK, _("&Ir para o marcador"))
        self.add_button = wx.Button(self, wx.ID_ANY, _("&Novo marcador aqui"))
        self.rename_button = wx.Button(self, wx.ID_ANY, _("&Renomear..."))
        self.remove_button = wx.Button(self, wx.ID_ANY, _("&Apagar"))
        self.close_button = wx.Button(self, wx.ID_CANCEL, _("&Fechar"))
        self.go_button.SetDefault()
        for button in (self.go_button, self.add_button, self.rename_button, self.remove_button):
            action_sizer.Add(button, 0, wx.RIGHT, 8)
        action_sizer.Add(self.close_button, 0)
        root_sizer.Add(action_sizer, 0, wx.ALL | wx.ALIGN_RIGHT, 10)

        self.SetSizer(root_sizer)
        self.SetMinSize(self.FromDIP(wx.Size(560, 380)))
        self.Fit()
        self.SetEscapeId(wx.ID_CANCEL)
        self.SetAffirmativeId(wx.ID_OK)
        self.CentreOnParent()

        self.add_button.Enable(callable(on_add))
        self.bookmarks_list.Bind(wx.EVT_LISTBOX_DCLICK, lambda _event: self._go_to_selected())
        self.bookmarks_list.Bind(wx.EVT_KEY_DOWN, self._on_list_key_down)
        self.go_button.Bind(wx.EVT_BUTTON, lambda _event: self._go_to_selected())
        self.add_button.Bind(wx.EVT_BUTTON, lambda _event: self._add_here())
        self.rename_button.Bind(wx.EVT_BUTTON, lambda _event: self._rename_selected())
        self.remove_button.Bind(wx.EVT_BUTTON, lambda _event: self._remove_selected())

        self._reload(select_id=selected_id)

    # ------------------------------------------------------------------
    def get_chosen_bookmark_id(self):
        return self._chosen_id

    # ------------------------------------------------------------------
    def _say(self, message):
        if message and callable(self._announce):
            self._announce(message)

    def _reload(self, select_id=None, select_position=None):
        self._entries = list(self._get_entries() or [])
        self.bookmarks_list.Set([label for _bookmark_id, label in self._entries])
        has_items = bool(self._entries)
        for button in (self.go_button, self.rename_button, self.remove_button):
            button.Enable(has_items)
        if not has_items:
            return
        position = 0
        if select_id is not None:
            for index, (bookmark_id, _label) in enumerate(self._entries):
                if bookmark_id == select_id:
                    position = index
                    break
        elif select_position is not None:
            position = max(0, min(select_position, len(self._entries) - 1))
        self.bookmarks_list.SetSelection(position)

    def _selected(self):
        selection = self.bookmarks_list.GetSelection()
        if selection == wx.NOT_FOUND or not 0 <= selection < len(self._entries):
            return None, None
        return selection, self._entries[selection][0]

    def _go_to_selected(self):
        _position, bookmark_id = self._selected()
        if bookmark_id is None:
            return
        self._chosen_id = bookmark_id
        self.EndModal(wx.ID_OK)

    def _add_here(self):
        if not callable(self._on_add):
            return
        bookmark_id = self._on_add()
        if bookmark_id is None:
            return
        self._reload(select_id=bookmark_id)
        self.bookmarks_list.SetFocus()

    def _rename_selected(self):
        position, bookmark_id = self._selected()
        if bookmark_id is None or not callable(self._on_rename):
            return
        current_name = self._get_name(bookmark_id) if callable(self._get_name) else ""
        with wx.TextEntryDialog(
            self,
            _("Nome do marcador (deixe vazio para voltar ao nome automático):"),
            _("Renomear marcador"),
            value=current_name or "",
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return
            new_name = dialog.GetValue()
        if self._on_rename(bookmark_id, new_name):
            self._reload(select_id=bookmark_id)
            selection = self.bookmarks_list.GetSelection()
            if selection != wx.NOT_FOUND:
                self._say(_("Marcador renomeado: {label}.").format(label=self.bookmarks_list.GetString(selection)))
        self.bookmarks_list.SetFocus()

    def _remove_selected(self):
        position, bookmark_id = self._selected()
        if bookmark_id is None or not callable(self._on_remove):
            return
        removed_label = self._entries[position][1]
        if not self._on_remove(bookmark_id):
            return
        self._reload(select_position=position)
        if self._entries:
            self._say(_("Marcador apagado: {label}.").format(label=removed_label))
        else:
            self._say(_("Marcador apagado: {label}. Não há mais marcadores nesta mídia.").format(label=removed_label))
        self.bookmarks_list.SetFocus()

    def _on_list_key_down(self, event):
        key_code = event.GetKeyCode()
        if event.HasAnyModifiers():
            event.Skip()
            return
        if key_code in (wx.WXK_RETURN, wx.WXK_NUMPAD_ENTER):
            self._go_to_selected()
            return
        if key_code in (wx.WXK_DELETE, wx.WXK_NUMPAD_DELETE):
            self._remove_selected()
            return
        if key_code == wx.WXK_F2:
            self._rename_selected()
            return
        event.Skip()
