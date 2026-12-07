"""Árvore nativa e campo de leitura das notas de atualização e do histórico."""
from __future__ import annotations

import wx

from .i18n import _
from .reading_dialog import add_reading_field
from .changelog_topics import Topic


class TopicReader:
    def __init__(self, parent, sizer, empty_text: str):
        self.empty_text = empty_text
        body_sizer = wx.BoxSizer(wx.HORIZONTAL)
        index_sizer = wx.BoxSizer(wx.VERTICAL)

        label = wx.StaticText(parent, label=_("&Conteúdo:"))
        self.tree = wx.TreeCtrl(
            parent, style=wx.TR_HAS_BUTTONS | wx.TR_LINES_AT_ROOT | wx.TR_HIDE_ROOT | wx.TR_SINGLE
        )
        self.tree.SetName(_("Conteúdo"))
        self.tree.SetMinSize(parent.FromDIP(wx.Size(240, 230)))
        index_sizer.Add(label, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 10)
        index_sizer.Add(self.tree, 1, wx.ALL | wx.EXPAND, 10)
        body_sizer.Add(index_sizer, 1, wx.EXPAND)

        text_sizer = wx.BoxSizer(wx.VERTICAL)
        self.text = add_reading_field(parent, text_sizer, _("&Texto"), empty_text)
        self.text.SetMinSize(parent.FromDIP(wx.Size(380, 230)))
        body_sizer.Add(text_sizer, 2, wx.EXPAND)
        sizer.Add(body_sizer, 1, wx.EXPAND)

        self.tree.Bind(wx.EVT_TREE_SEL_CHANGED, self._select_topic)
        self.tree.Bind(wx.EVT_TREE_ITEM_ACTIVATED, lambda _event: self.text.SetFocus())

    def set_topics(self, topics: list[Topic]):
        self.tree.DeleteAllItems()
        root = self.tree.AddRoot("")
        first = None
        for topic in topics:
            item = self._append(root, topic)
            if first is None:
                first = item
        if first is not None:
            self.tree.SelectItem(first)
            self._show_topic(self.tree.GetItemData(first))
        else:
            self._show_topic(None)

    def _append(self, parent, topic: Topic):
        from .update.service import release_notes_to_plain_text

        title = release_notes_to_plain_text(topic.title) or topic.title
        item = self.tree.AppendItem(parent, title, data=topic)
        for child in topic.children:
            self._append(item, child)
        return item

    def _select_topic(self, event):
        item = event.GetItem()
        if self.tree and self.text and not self.tree.IsBeingDeleted() and item.IsOk():
            self._show_topic(self.tree.GetItemData(item))

    def _show_topic(self, topic: Topic | None):
        from .update.service import release_notes_to_plain_text

        text = release_notes_to_plain_text(topic.body) if topic else ""
        if not text and topic and topic.children:
            text = _("Abra este item na árvore e escolha um tópico para ler as mudanças.")
        self.text.ChangeValue(text or self.empty_text)
        self.text.SetInsertionPoint(0)
