"""Pausa o YouTube.js por um tempo quando ele só tem falhado.

Quando o YouTube barra o modo anônimo, ou o processo do YouTube.js não abre,
toda faixa perde tempo e processador tentando o YouTube.js antes de ir ao
yt-dlp. Depois de algumas falhas seguidas desse tipo, o KeyTune vai direto ao
yt-dlp por alguns minutos e então volta a tentar o YouTube.js.

Só contam as falhas que não dependem do vídeo (bloqueio, tempo esgotado,
processo ausente, conexão). Live e restrição de idade são do vídeo, e um
vídeo que deu certo zera a contagem.
"""

from __future__ import annotations

import threading
import time

from ..log import get_logger

_logger = get_logger(__name__)

FAILURES_BEFORE_PAUSE = 3
PAUSE_SECONDS = 300.0
# Motivos de falha que dizem respeito ao YouTube.js, e não ao vídeo.
COUNTED_REASONS = frozenset({"blocked", "timeout", "unavailable", "connection"})


class YouTubeJSHealth:
    def __init__(self, *, failures_before_pause=FAILURES_BEFORE_PAUSE, pause_seconds=PAUSE_SECONDS, clock=time.monotonic):
        self._failures_before_pause = int(failures_before_pause)
        self._pause_seconds = float(pause_seconds)
        self._clock = clock
        self._lock = threading.Lock()
        self._failures = 0
        self._paused_until = 0.0

    def is_paused(self) -> bool:
        with self._lock:
            return self._clock() < self._paused_until

    def record_success(self) -> None:
        with self._lock:
            self._failures = 0
            self._paused_until = 0.0

    def record_failure(self, reason: str) -> None:
        if reason not in COUNTED_REASONS:
            return
        with self._lock:
            self._failures += 1
            if self._failures < self._failures_before_pause:
                return
            self._failures = 0
            self._paused_until = self._clock() + self._pause_seconds
        _logger.warning(
            "YouTube.js failed %d time(s) in a row (%s); using yt-dlp only for %.0f second(s)",
            self._failures_before_pause,
            reason,
            self._pause_seconds,
        )

    def reset(self) -> None:
        self.record_success()


youtubejs_health = YouTubeJSHealth()
