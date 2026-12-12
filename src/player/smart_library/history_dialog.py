"""Caixa do histórico local de reprodução (Ctrl+Shift+H).

Três modos de visualização, escolhidos no campo **Ver**:

- **Recentes** (padrão): uma linha por mídia, a ouvida por último no topo;
  ouvir de novo leva o item para o topo em vez de repetir a linha.
- **Todas as reproduções**: uma linha por vez que a mídia tocou.
- **Mais tocadas**: uma linha por mídia, ordenada pela contagem.

As colunas mudam junto com o modo, para que o leitor de tela sempre anuncie o
que aquela coluna realmente contém. Os textos de cada coluna vêm de
``history_format.py``; esta caixa só monta a lista.
"""

import time

import wx

from ..accessibility import attach_named_accessible
from ..i18n import _, ngettext
from .history import HISTORY_VIEW_ALL, HISTORY_VIEW_MOST_PLAYED, HISTORY_VIEW_RECENT
from .history_format import (
    format_marks,
    format_media_type,
    format_play_count,
    format_played_when,
    format_position,
)


PLAYBACK_HISTORY_DIALOG_TITLE = _("Histórico de reprodução")

HISTORY_ACTION_PLAY = "play"
HISTORY_ACTION_ENQUEUE = "enqueue"

# Modos na ordem do campo "Ver"; o primeiro é o que a caixa abre.
_VIEW_ORDER = (HISTORY_VIEW_RECENT, HISTORY_VIEW_ALL, HISTORY_VIEW_MOST_PLAYED)
# Modos em que cada linha representa uma mídia (e não uma reprodução).
_PER_MEDIA_VIEWS = (HISTORY_VIEW_RECENT, HISTORY_VIEW_MOST_PLAYED)


def _view_label(view):
    labels = {
        HISTORY_VIEW_RECENT: _("Recentes"),
        HISTORY_VIEW_ALL: _("Todas as reproduções"),
        HISTORY_VIEW_MOST_PLAYED: _("Mais tocadas"),
    }
    return labels[view]


def _view_columns(view):
    """Títulos e larguras das colunas de cada modo, na ordem da lista."""
    if view == HISTORY_VIEW_RECENT:
        return (
            (_("Item"), 260),
            (_("Quando"), 160),
            (_("Tipo"), 130),
            (_("Reproduções"), 100),
        )
    if view == HISTORY_VIEW_ALL:
        return (
            (_("Item"), 260),
            (_("Quando"), 160),
            (_("Parou em"), 110),
            (_("Tipo"), 130),
        )
    return (
        (_("Item"), 260),
        (_("Reproduções"), 100),
        (_("Última vez"), 160),
        (_("Marcadores"), 140),
    )


def _row_cells(view, entry, now):
    """Textos das colunas depois de "Item" para uma linha do modo."""
    if view == HISTORY_VIEW_RECENT:
        return (
            format_played_when(entry.last_played_epoch, now),
            format_media_type(entry.media_path),
            format_play_count(entry.play_count),
        )
    if view == HISTORY_VIEW_ALL:
        return (
            format_played_when(entry.played_epoch, now),
            format_position(entry.position_ms, entry.duration_ms),
            format_media_type(entry.media_path),
        )
    return (
        format_play_count(entry.play_count),
        format_played_when(entry.last_played_epoch, now),
        format_marks(entry.favorite, entry.rating),
    )


def _view_description(view):
    if view == HISTORY_VIEW_ALL:
        return _("Cada reprodução em uma linha, da mais nova para a mais antiga.")
    if view == HISTORY_VIEW_MOST_PLAYED:
        return _("Uma linha por item, do mais tocado para o menos tocado.")
    return _("Uma linha por item, do mais recente para o mais antigo. Ouvir de novo leva o item para o topo.")


def _status_text(view, count):
    if view == HISTORY_VIEW_ALL:
        return ngettext(
            "{count} reprodução no histórico.",
            "{count} reproduções no histórico.",
            count,
        ).format(count=count)
    return ngettext(
        "{count} item no histórico.",
        "{count} itens no histórico.",
        count,
    ).format(count=count)


class PlaybackHistoryDialog(wx.Dialog):
    def __init__(self, parent, history_provider, on_remove=None, on_clear=None, announce=None):
        super().__init__(
            parent,
            title=PLAYBACK_HISTORY_DIALOG_TITLE,
            style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER,
        )

        self._history_provider = history_provider
        self._on_remove = on_remove
        self._on_clear = on_clear
        self._announce = announce
        self._entries = []
        self._chosen_action = HISTORY_ACTION_PLAY
        self._rendered_view = None

        root_sizer = wx.BoxSizer(wx.VERTICAL)

        self.description_label = wx.StaticText(self, label=_view_description(_VIEW_ORDER[0]))
        self.description_label.Wrap(520)

        view_label = wx.StaticText(self, label=_("&Ver"))
        self.view_choice = wx.Choice(self, choices=[_view_label(view) for view in _VIEW_ORDER])
        self.view_choice.SetSelection(0)
        self.view_choice.SetName(_("Modo de visualização do histórico"))

        filter_label = wx.StaticText(self, label=_("&Filtrar por texto"))
        self.filter_text = wx.TextCtrl(self, style=wx.TE_PROCESS_ENTER)
        self.filter_text.SetName(_("Filtro do histórico"))

        self.history_list = wx.ListCtrl(self, style=wx.LC_REPORT | wx.LC_SINGLE_SEL)
        self.history_list.SetName(_("Histórico de reprodução"))
        attach_named_accessible(
            self.history_list,
            name=_("Histórico de reprodução"),
        )

        self.status_label = wx.StaticText(self, label="")
        self.status_label.SetName(_("Situação do histórico"))
        attach_named_accessible(
            self.status_label,
            name=_("Situação do histórico"),
            value_provider=lambda: self.status_label.GetLabel(),
        )

        button_sizer = wx.BoxSizer(wx.HORIZONTAL)
        self.play_button = wx.Button(self, wx.ID_OK, _("&Reproduzir"))
        self.enqueue_button = wx.Button(self, wx.ID_ANY, _("&Adicionar à fila"))
        self.remove_button = wx.Button(self, wx.ID_ANY, _("Re&mover do histórico"))
        self.clear_button = wx.Button(self, wx.ID_ANY, _("&Limpar histórico"))
        self.close_button = wx.Button(self, wx.ID_CANCEL, _("F&echar"))
        button_sizer.Add(self.play_button, 0, wx.RIGHT, 8)
        button_sizer.Add(self.enqueue_button, 0, wx.RIGHT, 8)
        button_sizer.Add(self.remove_button, 0, wx.RIGHT, 8)
        button_sizer.Add(self.clear_button, 0, wx.RIGHT, 8)
        button_sizer.Add(self.close_button, 0)

        root_sizer.Add(self.description_label, 0, wx.ALL | wx.EXPAND, 12)
        root_sizer.Add(view_label, 0, wx.LEFT | wx.RIGHT, 12)
        root_sizer.Add(self.view_choice, 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        root_sizer.Add(filter_label, 0, wx.LEFT | wx.RIGHT | wx.TOP, 12)
        root_sizer.Add(self.filter_text, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.EXPAND, 12)
        root_sizer.Add(self.history_list, 1, wx.ALL | wx.EXPAND, 12)
        root_sizer.Add(self.status_label, 0, wx.LEFT | wx.RIGHT | wx.EXPAND, 12)
        root_sizer.Add(button_sizer, 0, wx.ALL | wx.ALIGN_RIGHT, 12)

        self.SetSizer(root_sizer)
        self.SetMinSize((700, 500))
        self.SetSize((780, 560))
        self.SetEscapeId(wx.ID_CANCEL)
        self.SetAffirmativeId(wx.ID_OK)
        self.CentreOnParent()

        self.filter_text.Bind(wx.EVT_TEXT_ENTER, lambda _event: self.refresh())
        self.view_choice.Bind(wx.EVT_CHOICE, self._on_view_changed)
        self.play_button.Bind(wx.EVT_BUTTON, self._on_play)
        self.enqueue_button.Bind(wx.EVT_BUTTON, self._on_enqueue)
        self.remove_button.Bind(wx.EVT_BUTTON, self._on_remove_entry)
        self.clear_button.Bind(wx.EVT_BUTTON, self._on_clear_history)
        self.history_list.Bind(wx.EVT_LIST_ITEM_ACTIVATED, self._on_play)
        self.history_list.Bind(wx.EVT_LIST_ITEM_SELECTED, self._on_selection_changed)
        self.history_list.Bind(wx.EVT_LIST_ITEM_DESELECTED, self._on_selection_changed)

        self.refresh()
        self.history_list.SetFocus()

    # ------------------------------------------------------------------
    def selected_view(self):
        selection = self.view_choice.GetSelection()
        if not 0 <= selection < len(_VIEW_ORDER):
            return _VIEW_ORDER[0]
        return _VIEW_ORDER[selection]

    def get_selected_entry(self):
        selection = self.history_list.GetFirstSelected()
        if not 0 <= selection < len(self._entries):
            return None
        return self._entries[selection]

    def get_chosen_action(self):
        return self._chosen_action

    def _is_per_media_view(self):
        return self.selected_view() in _PER_MEDIA_VIEWS

    # ------------------------------------------------------------------
    def _rebuild_columns(self, view):
        if self._rendered_view == view:
            return

        self._rendered_view = view
        self.history_list.ClearAll()
        for column, (title, width) in enumerate(_view_columns(view)):
            self.history_list.InsertColumn(column, title, width=self.FromDIP(width))

    def _on_view_changed(self, _event):
        self.description_label.SetLabel(_view_description(self.selected_view()))
        self.description_label.Wrap(520)
        self.Layout()
        # O foco fica no campo Ver: com as setas, a pessoa passa pelas vistas sem
        # ser levada para a lista a cada uma. Tab chega à lista.
        self.refresh()

    def refresh(self, preserve_position=None):
        view = self.selected_view()
        query = str(self.filter_text.GetValue() or "").strip()
        try:
            self._entries = list(self._history_provider(view, query) or [])
        except Exception:
            self._entries = []

        self._rebuild_columns(view)
        self.history_list.DeleteAllItems()

        # Um "agora" só para a lista inteira: todas as linhas contam "hoje" e
        # "ontem" a partir do mesmo instante.
        now = time.time()
        for row_index, entry in enumerate(self._entries):
            self.history_list.InsertItem(row_index, entry.display_label)
            for column, text in enumerate(_row_cells(view, entry, now), start=1):
                self.history_list.SetItem(row_index, column, text)

        if self._entries:
            target_row = 0
            if preserve_position is not None:
                target_row = max(0, min(int(preserve_position), len(self._entries) - 1))
            self.history_list.Select(target_row)
            self.history_list.Focus(target_row)
            self.status_label.SetLabel(_status_text(view, len(self._entries)))
        else:
            self.status_label.SetLabel(_("O histórico está vazio."))

        self._refresh_action_buttons()

    def _refresh_action_buttons(self):
        has_selection = self.get_selected_entry() is not None
        self.play_button.Enable(has_selection)
        self.enqueue_button.Enable(has_selection)
        self.remove_button.Enable(has_selection and callable(self._on_remove))
        self.remove_button.SetLabel(
            _("Re&mover do histórico") if self._is_per_media_view() else _("Re&mover entrada")
        )
        self.clear_button.Enable(bool(self._entries) and callable(self._on_clear))

    def _on_selection_changed(self, event):
        self._refresh_action_buttons()
        event.Skip()

    def _speak(self, message):
        if callable(self._announce) and message:
            self._announce(message)

    def _finish(self, action):
        if self.get_selected_entry() is None:
            return

        self._chosen_action = action
        if self.IsModal():
            self.EndModal(wx.ID_OK)
            return
        self.SetReturnCode(wx.ID_OK)
        self.Show(False)

    def _on_play(self, _event):
        self._finish(HISTORY_ACTION_PLAY)

    def _on_enqueue(self, _event):
        self._finish(HISTORY_ACTION_ENQUEUE)

    def _on_remove_entry(self, _event):
        entry = self.get_selected_entry()
        if entry is None or not callable(self._on_remove):
            return

        selected_row = self.history_list.GetFirstSelected()
        per_media = self._is_per_media_view()
        # Em Recentes e Mais tocadas, cada linha representa todas as reproduções
        # daquela mídia, e é isso que sai; na lista completa, sai só a
        # reprodução selecionada.
        if not self._on_remove(entry, per_media):
            self._speak(_("Não foi possível remover esta entrada do histórico."))
            return

        self._speak(_("{item} removido do histórico.").format(item=entry.display_label))
        self.refresh(preserve_position=selected_row)
        self.history_list.SetFocus()

    def _on_clear_history(self, _event):
        if not callable(self._on_clear) or not self._entries:
            return

        with wx.MessageDialog(
            self,
            _("Deseja apagar todo o histórico de reprodução?"),
            _("Limpar histórico"),
            wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
        ) as confirmation:
            if confirmation.ShowModal() != wx.ID_YES:
                return

        if not self._on_clear():
            self._speak(_("Não foi possível limpar o histórico."))
            return

        self._speak(_("Histórico de reprodução apagado."))
        self.refresh()
        self.history_list.SetFocus()
