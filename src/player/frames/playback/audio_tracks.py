"""Seleção de áudio de arquivos locais e diálogos de escolha de faixa."""

import wx

from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_STATE
from ...i18n import _


def _audio_track_label(track):
    language = str(track.get("lang") or "").strip()
    code = language.casefold()
    if code in ("en", "eng"):
        language = _("Inglês")
    elif code in ("pt", "por"):
        language = _("Português")
    elif code in ("es", "spa"):
        language = _("Espanhol")
    title = str(track.get("title") or "").strip()
    parts = list(dict.fromkeys(part for part in (title, language) if part and part != "und"))
    if not parts:
        parts.append(_("Faixa {number}").format(number=track["id"]))
    layout = str(track.get("demux-channels") or "")
    if layout and not layout.startswith("unknown"):
        parts.append({"mono": "1.0", "stereo": "2.0"}.get(layout, layout))
    elif count := track.get("demux-channel-count") or track.get("audio-channels"):
        parts.append(_("{count} canais").format(count=count))
    return " · ".join(parts)


class PlaybackAudioTracksMixin:
    def _show_audio_track_choice(self, labels, current_index):
        with wx.SingleChoiceDialog(
            self, _("Faixa de áudio desta mídia:"), _("Faixa de áudio"), labels
        ) as dialog:
            if current_index is not None:
                dialog.SetSelection(current_index)
            if dialog.ShowModal() == wx.ID_OK:
                index = dialog.GetSelection()
                if 0 <= index < len(labels) and index != current_index:
                    return index
        return None

    def _choose_local_audio_track(self, media_path):
        state = self._get_active_playlist_state()
        player = self.player
        if getattr(state, "is_loading", False) or not self._media_paths_match(
            media_path, self._player_loaded_media_path()
        ):
            self._announce(_("Aguarde o carregamento da mídia."), ANNOUNCE_ERRORS)
            return False
        media = player.get_media()
        tracks = player.list_audio_tracks()
        if len(tracks) < 2:
            message = _("Esta mídia tem só uma faixa de áudio.") if tracks else _("A mídia não contém uma faixa de áudio.")
            self._announce(message, ANNOUNCE_ERRORS)
            return False

        labels = [_audio_track_label(track) for track in tracks]
        labels = [
            _("Faixa {number}: {name}").format(number=track["id"], name=label)
            if labels.count(label) > 1 else label
            for track, label in zip(tracks, labels)
        ]
        current = next((index for index, track in enumerate(tracks) if track.get("selected")), None)
        chosen = self._show_audio_track_choice(labels, current)
        if (
            chosen is None or player is not self.player or player.get_media() is not media
            or self._get_active_playlist_state() is not state
            or not self._media_paths_match(media_path, self._player_loaded_media_path())
        ):
            return False
        try:
            player.set_audio_track(tracks[chosen]["id"])
        except Exception:
            self._announce(_("Não foi possível trocar a faixa de áudio."), ANNOUNCE_ERRORS)
            return False
        if not hasattr(self, "_media_audio_choices"):
            self._media_audio_choices = {}
        self._media_audio_choices[self._normalize_media_comparison_path(media_path)] = tracks[chosen]["id"]
        self._announce(_("Faixa de áudio: {name}.").format(name=labels[chosen]), ANNOUNCE_STATE)
        return True
