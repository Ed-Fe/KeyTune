"""Marcadores dentro da faixa: criar na posição atual, andar entre eles e a lista.

Os marcadores ficam gravados por mídia (arquivo ou link) em ``bookmarks.json``,
pelo :class:`~player.bookmarks.store.BookmarkStore`. Transmissões ao vivo não
aceitam marcadores, porque não dá para voltar a um ponto delas.
"""

import wx

from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_NAVIGATION, ANNOUNCE_PLAYBACK
from ...bookmarks.store import (
    BookmarkStore,
    bookmark_list_label,
    bookmark_near,
    next_bookmark,
    previous_bookmark,
)
from ...i18n import _
from ...position_text import format_position
from .live import is_live_media


class BookmarksMixin:
    def _bookmarks_store(self):
        store = getattr(self, "_bookmark_store", None)
        if store is None:
            store = BookmarkStore()
            self._bookmark_store = store
        return store

    def _bookmarks_target(self):
        """``(caminho da mídia, posição em ms)`` para os marcadores, ou ``(None, None)`` com o aviso dado."""
        player = getattr(self, "player", None)
        media = player.get_media() if player is not None else None
        media_path = self._player_loaded_media_path() if media is not None else None
        if media is None or not media_path:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return None, None
        if is_live_media(media):
            self._announce(_("Transmissões ao vivo não aceitam marcadores."), ANNOUNCE_ERRORS)
            return None, None
        position = player.get_time()
        if position is None or position < 0:
            position = 0
        return media_path, int(position)

    # ------------------------------------------------------------------
    def add_bookmark_here(self):
        media_path, position = self._bookmarks_target()
        if media_path is None:
            return None
        return self._add_bookmark(media_path, position)

    def _add_bookmark(self, media_path, position):
        """Cria o marcador e avisa; devolve o id do marcador (o que já existia, se for o caso)."""
        store = self._bookmarks_store()
        bookmarks = store.bookmarks_for(media_path)
        existing = bookmark_near(bookmarks, position)
        if existing is not None:
            self._announce(
                _("Já existe um marcador aqui: {label}.").format(label=bookmark_list_label(bookmarks, existing)),
                ANNOUNCE_ERRORS,
            )
            return existing.bookmark_id
        bookmark, saved = store.add(media_path, position, label=self._media_label(media_path))
        if bookmark is None:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return None
        position_text = format_position(bookmark.position_ms)
        if saved:
            self._announce(_("Marcador criado em {position}.").format(position=position_text), ANNOUNCE_CONFIRMATIONS)
        else:
            self._announce(
                _("Marcador criado em {position}, mas não foi possível gravá-lo. Ele some ao fechar o KeyTune.").format(
                    position=position_text
                ),
                ANNOUNCE_ERRORS,
            )
        return bookmark.bookmark_id

    # ------------------------------------------------------------------
    def go_to_next_bookmark(self):
        return self._step_bookmark(forward=True)

    def go_to_previous_bookmark(self):
        return self._step_bookmark(forward=False)

    def _step_bookmark(self, *, forward):
        media_path, position = self._bookmarks_target()
        if media_path is None:
            return False
        bookmarks = self._bookmarks_store().bookmarks_for(media_path)
        if not bookmarks:
            self._announce(_("Esta mídia não tem marcadores."), ANNOUNCE_ERRORS)
            return False
        target = next_bookmark(bookmarks, position) if forward else previous_bookmark(bookmarks, position)
        if target is None:
            message = (
                _("Não há marcador depois deste ponto.") if forward else _("Não há marcador antes deste ponto.")
            )
            self._announce(message, ANNOUNCE_NAVIGATION)
            return False
        return self._seek_to_bookmark(media_path, bookmarks, target)

    def _seek_to_bookmark(self, media_path, bookmarks, bookmark):
        self._settle_crossfade_before_seek()
        if self._player_loaded_media_path() != media_path:
            return False
        self.player.set_time(bookmark.position_ms)
        mark_chapter = getattr(self, "_mark_chapter_announced_at", None)
        if callable(mark_chapter):
            mark_chapter(bookmark.position_ms)
        self._update_time_bar()
        self._announce(bookmark_list_label(bookmarks, bookmark) + ".", ANNOUNCE_PLAYBACK)
        return True

    # ------------------------------------------------------------------
    def show_bookmark_list(self):
        media_path, position = self._bookmarks_target()
        if media_path is None:
            return False
        from ...bookmarks.dialog import BookmarkListDialog

        store = self._bookmarks_store()

        def entries():
            bookmarks = store.bookmarks_for(media_path)
            return [(bookmark.bookmark_id, bookmark_list_label(bookmarks, bookmark)) for bookmark in bookmarks]

        def name_of(bookmark_id):
            for bookmark in store.bookmarks_for(media_path):
                if bookmark.bookmark_id == bookmark_id:
                    return bookmark.name
            return ""

        def add_here():
            if self._player_loaded_media_path() != media_path:
                self._announce(_("A mídia mudou: feche a lista e abra de novo."), ANNOUNCE_ERRORS)
                return None
            current = self.player.get_time()
            return self._add_bookmark(media_path, max(0, int(current or 0)))

        # A lista abre no último marcador antes da posição atual (ou no primeiro).
        bookmarks = store.bookmarks_for(media_path)
        selected = previous_bookmark(bookmarks, position + 1500) or (bookmarks[0] if bookmarks else None)

        with BookmarkListDialog(
            self,
            get_entries=entries,
            get_name=name_of,
            on_add=add_here,
            on_rename=lambda bookmark_id, name: store.rename(media_path, bookmark_id, name) is not None,
            on_remove=lambda bookmark_id: store.remove(media_path, bookmark_id),
            announce=lambda message: self._announce(message, ANNOUNCE_CONFIRMATIONS),
            media_title=self._media_label(media_path),
            selected_id=selected.bookmark_id if selected is not None else None,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_OK:
                return False
            chosen_id = dialog.get_chosen_bookmark_id()
        if chosen_id is None or self._player_loaded_media_path() != media_path:
            return False
        bookmarks = store.bookmarks_for(media_path)
        for bookmark in bookmarks:
            if bookmark.bookmark_id == chosen_id:
                return self._seek_to_bookmark(media_path, bookmarks, bookmark)
        return False

