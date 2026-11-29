"""Leitura em voz alta das legendas de um arquivo local.

O MPV entrega o texto em ``sub-text``. Este mixin só decide quando falar,
para o player ativo e a mídia atual. YouTube, rádio e o player rápido ficam
de fora: este módulo nem é composto na janela rápida.
"""

from __future__ import annotations

import os

import wx

from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_STATE
from ...i18n import _
from ...mpv_backend import PlayerEventType
from ...radio.media import is_radio_media
from ...subtitle_text import (
    SubtitleSpeech,
    is_image_subtitle,
    note_seek,
    same_local_path,
    take_line,
)
from ...youtube_links import is_youtube_link
from .helpers import is_youtube_music_media


_SUBTITLE_WILDCARD_EXTENSIONS = "*.srt;*.ass;*.ssa;*.vtt"


class SubtitlesMixin:
    def _subtitle_state(self) -> SubtitleSpeech:
        state = getattr(self, "_subtitle_speech", None)
        if state is None:
            state = self._subtitle_speech = SubtitleSpeech()
        return state

    def _on_subtitle_text(self, payload, player_key):
        epoch, text = payload if isinstance(payload, tuple) else (0, payload)
        wx.CallAfter(self._deliver_subtitle, player_key, int(epoch), text)

    def _deliver_subtitle(self, player_key, epoch, text):
        """Fala a linha, se for do player ativo e ainda não tiver sido dita."""
        if player_key != getattr(self, "_active_player_key", None):
            return
        player = self._managed_player(player_key)
        if player is None or not self._subtitle_player_matches_current_media(player):
            return
        line = take_line(self._subtitle_state(), text, player_key=str(player_key), epoch=int(epoch))
        if not line or not self._subtitle_reading_enabled():
            return
        announcer = getattr(self, "announcer", None)
        if announcer is None:
            return
        announcer.speak(
            line,
            interrupt=bool(getattr(self.settings, "subtitle_speech_interrupt", True)),
        )

    def _subtitle_reading_enabled(self) -> bool:
        settings = getattr(self, "settings", None)
        if settings is None or not getattr(settings, "announcements_enabled", True):
            return False
        return bool(getattr(settings, "read_subtitles", True))

    def _subtitle_player_matches_current_media(self, player) -> bool:
        media = player.get_media()
        path = str(getattr(media, "path", "") or "").strip()
        if _subtitle_source_kind(path) != "local":
            return False
        state = self._get_active_playlist_state()
        current = str(getattr(state, "current_media_path", "") or "").strip()
        return bool(current) and same_local_path(path, current)

    def _note_subtitle_seek(self):
        """Depois de um salto, pede a fala do ponto novo."""
        note_seek(self._subtitle_state())
        wx.CallLater(250, self._poll_subtitle_after_seek)

    def _poll_subtitle_after_seek(self):
        player_key = getattr(self, "_active_player_key", None)
        player = self._managed_player(player_key) if player_key is not None else None
        if player is None:
            return
        try:
            epoch = player.subtitle_epoch()
            text = player.get_subtitle_text()
        except Exception:
            return
        self._deliver_subtitle(player_key, epoch, text)

    def _current_local_subtitle_player(self):
        """O player ativo quando a mídia atual é um arquivo local; senão, o motivo."""
        state = self._get_active_playlist_state()
        current = str(getattr(state, "current_media_path", "") or "").strip()
        kind = _subtitle_source_kind(current)
        if kind != "local":
            self._announce(_subtitle_unavailable_message(kind), ANNOUNCE_ERRORS)
            return None
        player = getattr(self, "player", None)
        media = player.get_media() if player is not None else None
        loaded = str(getattr(media, "path", "") or "").strip()
        if player is None or not loaded or not same_local_path(loaded, current):
            self._announce(_("Nenhuma mídia local está em reprodução."), ANNOUNCE_ERRORS)
            return None
        return player

    def _subtitle_tracks(self, player):
        try:
            return list(player.list_subtitle_tracks())
        except Exception:
            return []

    def _warn_image_subtitle_once(self, player_key):
        """Avisa uma vez por carga quando a legenda ativa é imagem."""
        if not self._subtitle_reading_enabled():
            return
        player = self._managed_player(player_key)
        if player is None or not self._subtitle_player_matches_current_media(player):
            return
        try:
            epoch = player.subtitle_epoch()
        except Exception:
            return
        selected = next((track for track in self._subtitle_tracks(player) if track.get("selected")), None)
        if selected is None or not is_image_subtitle(selected):
            return
        key = (str(player_key), epoch, selected.get("id"))
        if key == getattr(self, "_image_subtitle_warned", None):
            return
        self._image_subtitle_warned = key
        self._announce(_("Esta legenda é de imagem e não tem texto para ler."), ANNOUNCE_ERRORS)

    def _warn_if_selected_subtitle_is_image(self, player):
        selected = next((track for track in self._subtitle_tracks(player) if track.get("selected")), None)
        if selected is None or not is_image_subtitle(selected):
            return False
        self._announce(
            _("Esta legenda é de imagem e não tem texto para ler."),
            ANNOUNCE_ERRORS,
        )
        return True

    def on_toggle_read_subtitles(self, _event=None):
        enabled = not bool(getattr(self.settings, "read_subtitles", True))
        self.settings.read_subtitles = enabled
        self._sync_read_subtitles_menu()
        self._save_settings()
        if not enabled:
            self._announce(_("Leitura de legendas desligada."), ANNOUNCE_STATE)
            return
        player = getattr(self, "player", None)
        media = player.get_media() if player is not None else None
        path = str(getattr(media, "path", "") or "").strip()
        state = self._get_active_playlist_state()
        current = str(getattr(state, "current_media_path", "") or "").strip()
        kind = _subtitle_source_kind(current or path)
        self._announce(_("Leitura de legendas ligada."), ANNOUNCE_STATE)
        if kind != "local" or not path or not same_local_path(path, current):
            self._announce(_subtitle_unavailable_message(kind if current else "none"), ANNOUNCE_ERRORS)
            return
        tracks = self._subtitle_tracks(player)
        if not tracks:
            self._announce(_("Esta mídia não tem legendas."), ANNOUNCE_ERRORS)
            return
        if self._warn_if_selected_subtitle_is_image(player):
            return
        self._note_subtitle_seek()

    def on_load_subtitle_file(self, _event=None):
        player = self._current_local_subtitle_player()
        if player is None:
            return
        with wx.FileDialog(
            self,
            _("Escolha o arquivo de legenda"),
            defaultDir=self._subtitle_dialog_directory(),
            wildcard=_("Arquivos de legenda ({extensions})|{extensions}").format(
                extensions=_SUBTITLE_WILDCARD_EXTENSIONS
            ),
            style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST,
        ) as dialog:
            if dialog.ShowModal() == wx.ID_CANCEL:
                return
            path = dialog.GetPath()
        if not path or not os.path.isfile(path):
            self._announce(_("O arquivo de legenda não foi encontrado."), ANNOUNCE_ERRORS)
            return
        try:
            player.add_subtitle_file(path)
        except Exception:
            self._announce(_("Não foi possível carregar o arquivo de legenda."), ANNOUNCE_ERRORS)
            return
        self._announce(
            _("Legenda carregada: {name}.").format(name=os.path.basename(path)),
            ANNOUNCE_CONFIRMATIONS,
        )
        if not self._warn_if_selected_subtitle_is_image(player):
            self._note_subtitle_seek()

    def on_choose_subtitle_track(self, _event=None):
        player = self._current_local_subtitle_player()
        if player is None:
            return
        tracks = self._subtitle_tracks(player)
        if not tracks:
            self._announce(_("Não há legendas nesta mídia."), ANNOUNCE_ERRORS)
            return
        labels = [_("Nenhuma")] + [self._subtitle_track_label(track) for track in tracks]
        selected_index = 0
        for index, track in enumerate(tracks, start=1):
            if track.get("selected"):
                selected_index = index
                break
        dialog = wx.SingleChoiceDialog(
            self,
            _("Legenda desta mídia:"),
            _("Escolher legenda"),
            labels,
        )
        try:
            dialog.SetSelection(selected_index)
            if dialog.ShowModal() != wx.ID_OK:
                return
            choice = dialog.GetSelection()
        finally:
            dialog.Destroy()
        if choice <= 0:
            try:
                player.set_subtitle_track(None)
            except Exception:
                self._announce(_("Não foi possível trocar a legenda."), ANNOUNCE_ERRORS)
                return
            self._announce(_("Nenhuma legenda selecionada."), ANNOUNCE_CONFIRMATIONS)
            return
        track = tracks[choice - 1]
        try:
            player.set_subtitle_track(track.get("id"))
        except Exception:
            self._announce(_("Não foi possível trocar a legenda."), ANNOUNCE_ERRORS)
            return
        self._announce(
            _("Legenda: {name}.").format(name=self._subtitle_track_label(track)),
            ANNOUNCE_CONFIRMATIONS,
        )
        if is_image_subtitle(track):
            self._warn_if_selected_subtitle_is_image(player)
            return
        self._note_subtitle_seek()

    def _subtitle_track_label(self, track) -> str:
        title = str(track.get("title") or "").strip()
        lang = str(track.get("lang") or "").strip()
        if title and lang and lang.casefold() not in title.casefold():
            name = _("{title} ({lang})").format(title=title, lang=lang)
        else:
            name = title or lang or _("Legenda {number}").format(number=track.get("id"))
        where = _("arquivo") if track.get("external") else _("embutida")
        if is_image_subtitle(track):
            return _("{name}, {where}, imagem").format(name=name, where=where)
        return _("{name}, {where}").format(name=name, where=where)

    def _subtitle_dialog_directory(self) -> str:
        state = self._get_active_playlist_state()
        current = str(getattr(state, "current_media_path", "") or "").strip()
        folder = os.path.dirname(current)
        if folder and os.path.isdir(folder):
            return folder
        default_directory = getattr(self, "_default_dialog_directory", None)
        if callable(default_directory):
            return default_directory()
        return ""

    def _sync_read_subtitles_menu(self):
        item = getattr(self, "menu_toggle_read_subtitles_item", None)
        if item is not None:
            item.Check(bool(getattr(self.settings, "read_subtitles", True)))

    def _handle_subtitle_preferences_change(self, previous_settings):
        self._sync_read_subtitles_menu()
        was_enabled = bool(getattr(previous_settings, "read_subtitles", True))
        if self._subtitle_reading_enabled() and not was_enabled:
            self._note_subtitle_seek()


def _subtitle_source_kind(media_path) -> str:
    path = str(media_path or "").strip()
    if not path:
        return "none"
    if is_radio_media(path):
        return "radio"
    if is_youtube_music_media(path) or is_youtube_link(path):
        return "youtube"
    if path.lower().startswith(("http://", "https://", "mms://", "rtsp://", "rtmp://")):
        return "stream"
    return "local"


def _subtitle_unavailable_message(kind) -> str:
    if kind == "youtube":
        return _("A leitura de legendas vale para um arquivo local. Este item é do YouTube.")
    if kind == "radio":
        return _("A leitura de legendas vale para um arquivo local. Esta é uma rádio.")
    if kind == "stream":
        return _("A leitura de legendas vale para um arquivo local.")
    return _("Nenhuma mídia local está em reprodução.")
