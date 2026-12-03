"""Locutor por cima do começo da faixa, quando a preferência está ligada."""

import wx

from ...announcer.output import prepare_voice
from ...announcer.service import Announcer
from ...i18n import get_active_language
from ...log import get_logger

_logger = get_logger(__name__)


def split_artist_and_title(label):
    """``"Artista - Faixa"`` vira ``("Faixa", "Artista")``; outro nome fica só como título."""
    label = " ".join(str(label or "").split())
    for separator in (" — ", " – ", " - "):
        artist, found, title = label.partition(separator)
        if found and artist.strip() and title.strip():
            return title.strip(), artist.strip()
    return label, ""


def voice_settings(settings):
    """As escolhas de voz das preferências, no formato da síntese."""
    return {
        "engine": settings.announcer_engine,
        "voice_id": settings.announcer_voice_id,
        "rate": settings.announcer_rate,
        "volume": settings.announcer_volume,
        "language": get_active_language(),
    }


def cut_track_announcement(frame):
    """Antes de um fade de pausa ou parada, que sai do volume em que a música está."""
    announcer = getattr(frame, "_track_announcer", None)
    if announcer is not None:
        frame._announcer_gain_held = True
        announcer.cut()


def reset_track_announcement(frame):
    announcer = getattr(frame, "_track_announcer", None)
    if announcer is not None:
        announcer.reset()
        frame._announcer_gain = 1.0
        frame._announcer_gain_serial = getattr(frame, "_announcer_gain_serial", 0) + 1
        frame._announcer_gain_held = False


class AnnouncerMixin:
    def _maybe_announce_track(self, request=None):
        """Fala título e artista. Pausado e reconexão ao vivo ficam em silêncio."""
        try:
            request = request or {}
            if request.get("crossfade"):
                # Durante o crossfade a música já está mudando de volume: a
                # fala espera a transição acabar (veja _announce_track_after_crossfade).
                self._hold_track_announcement()
                return
            # A faixa nova já entrou no volume cheio.
            reset_track_announcement(self)
            if request.get("pause_after_start") or request.get("live_reconnect"):
                return
            if not getattr(self.settings, "announcer_mode_enabled", False):
                return
            title = str(request.get("resolved_display_title", "") or "").strip()
            artist = str(request.get("resolved_display_artist", "") or "").strip()
            if not title:
                # Arquivo local: o título resolvido costuma vir vazio; vale o
                # nome que a playlist mostra.
                title, artist = split_artist_and_title(self._media_label(request.get("media_path", "")))
            if not title:
                return
            announcer = getattr(self, "_track_announcer", None)
            if announcer is None:
                announcer = self._track_announcer = Announcer(self._set_announcer_gain)
            announcer.announce(title, artist, self._announcer_speech())
        except Exception as exc:
            _logger.warning("Could not announce the track: %s", exc)

    def _hold_track_announcement(self):
        """Começo de uma transição: a fala de antes para e a música volta aos poucos."""
        announcer = getattr(self, "_track_announcer", None)
        if announcer is not None:
            announcer.cancel()

    def _announce_track_after_crossfade(self, crossfade_state):
        """O crossfade (ou a mistura do AutoDJ) acabou: a faixa nova está sozinha e no
        volume cheio, e só agora o locutor abaixa a música e fala."""
        try:
            media_path = crossfade_state.get("media_path")
            # A aba ativa, e não o número guardado: fechar uma aba à esquerda
            # durante a transição muda os números.
            state = self._get_active_playlist_state()
            if state is None or not media_path or not self._media_paths_match(state.current_media_path, media_path):
                return
            if not self.player.is_playing():
                return
        except Exception as exc:
            _logger.debug("Skipping the announcement after the crossfade: %s", exc)
            return
        self._maybe_announce_track(
            {
                "media_path": media_path,
                "resolved_display_title": crossfade_state.get("resolved_display_title", ""),
                "resolved_display_artist": crossfade_state.get("resolved_display_artist", ""),
            }
        )

    def _announcer_speech(self):
        """Quem fala, conforme as preferências de agora."""
        device_id = self._current_audio_output_device_id()
        voice = voice_settings(self.settings)
        return lambda text: prepare_voice(text, device_id, **voice)

    def _set_announcer_gain(self, gain):
        # Chamado da thread do locutor; o volume muda na da janela.
        wx.CallAfter(self._apply_announcer_gain, gain, getattr(self, "_announcer_gain_serial", 0))

    def _apply_announcer_gain(self, gain, serial):
        # Um degrau atrasado, de antes da pausa ou da faixa nova, não vale mais.
        if getattr(self, "_announcer_gain_held", False) or serial != getattr(self, "_announcer_gain_serial", 0):
            return
        self._announcer_gain = gain
        self._apply_current_volume()
