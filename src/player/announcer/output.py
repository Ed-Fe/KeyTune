"""Por onde a fala do locutor sai: um MPV próprio, no dispositivo do usuário."""

import os
import tempfile
import threading
import time

from ..log import get_logger
from .voices import synthesize

_logger = get_logger(__name__)

POLL_SECONDS = 0.05
# Um arquivo que não termina de tocar não pode deixar a música abaixada.
MAX_SPEECH_SECONDS = 60


def prepare_voice(text, device_id="", **voice):
    """A função que fala e só volta quando acaba (ou ``is_cancelled()``); ``None`` sem voz."""
    data = synthesize(text, **voice)
    if not data:
        return None
    return lambda is_cancelled: play_wav(data, is_cancelled, device_id)


def wait(seconds, is_done):
    deadline = time.monotonic() + seconds
    while not is_done() and time.monotonic() < deadline:
        time.sleep(POLL_SECONDS)


def play_wav(data, is_cancelled, device_id=""):
    """Toca o WAV num MPV próprio, no dispositivo *device_id* ("" é o padrão)."""
    from ..mpv_backend import PlayerEventType, create_player_instance

    path = ""
    player = None
    try:
        handle, path = tempfile.mkstemp(suffix=".wav", prefix="keytune-announcer-")
        with os.fdopen(handle, "wb") as file:
            file.write(data)
        instance = create_player_instance(video_output_enabled=False, audio_output_device_id=device_id)
        player = instance.media_player_new()
        finished = threading.Event()
        for event in (PlayerEventType.MEDIA_PLAYER_END_REACHED, PlayerEventType.MEDIA_PLAYER_ERROR):
            player.event_manager().event_attach(event, lambda *_args: finished.set())
        player.audio_set_volume(100)
        player.set_media(instance.media_new(path))
        player.play()
        wait(MAX_SPEECH_SECONDS, lambda: finished.is_set() or is_cancelled())
        if not is_cancelled():
            # O fim do arquivo chega antes do fim do som que já está na saída.
            wait(0.3, is_cancelled)
    except Exception as exc:
        _logger.warning("The announcer voice could not be played: %s", exc)
    finally:
        if player is not None:
            try:
                player.release()
            except Exception:
                pass
        if path:
            try:
                os.remove(path)
            except OSError:
                pass
