"""Histórico de mudanças: escolha uma versão e um tópico."""

from __future__ import annotations

import wx

from ..i18n import _
from .service import ChangelogEntry, list_changelog_entries
from ..changelog_reader import TopicReader
from ..changelog_topics import Topic, parse_topics


class ChangelogDialog(wx.Dialog):
    def __init__(self, parent, entries: list[ChangelogEntry] | None = None):
        super().__init__(
            parent,
            title=_("Histórico de mudanças"),
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )

        empty_text = _("Nenhum histórico de mudanças foi encontrado nesta instalação.")
        root_sizer = wx.BoxSizer(wx.VERTICAL)
        self.reader = TopicReader(self, root_sizer, empty_text)
        topics = []
        for entry in entries if entries is not None else list_changelog_entries():
            title = self._entry_label(entry)
            try:
                topic = parse_topics(entry.path.read_text(encoding="utf-8"))
            except (OSError, UnicodeError):
                topic = Topic(title, [empty_text])
            topic.title = title
            topics.append(topic)
        self.reader.set_topics(topics)

        close_button = wx.Button(self, wx.ID_CLOSE, _("&Fechar"))
        close_button.SetDefault()
        close_button.Bind(wx.EVT_BUTTON, lambda _event: self.EndModal(wx.ID_CLOSE))
        root_sizer.Add(close_button, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM | wx.ALIGN_RIGHT, 10)

        self.SetEscapeId(wx.ID_CLOSE)
        self.SetSizerAndFit(root_sizer)
        self.SetMinSize(self.GetSize())
        self.CentreOnParent()

    @staticmethod
    def _entry_label(entry: ChangelogEntry) -> str:
        if entry.is_unreleased:
            return _("Não lançado")
        if entry.date:
            return _("{version} ({date})").format(version=entry.version, date=entry.date)
        return entry.version
