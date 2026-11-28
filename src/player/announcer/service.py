"""Prepara a fala e abaixa a música enquanto ela dura.

Uma faixa nova cancela a fala anterior. O volume salvo do usuário não muda.
"""

import threading
import time

from .duck import DUCK_GAIN, LOWER_MS, RESTORE_MS, DuckRamp
from .phrases import announcement_text

# A música entra primeiro; só depois ela abaixa e a voz fala.
START_DELAY_SECONDS = 1.2


class Announcer:
    """Uma fala por vez."""

    def __init__(self, set_gain, sleep=time.sleep):
        self._sleep = sleep
        self._ramp = DuckRamp(set_gain, sleep)
        self._lock = threading.Lock()
        self._generation = 0
        self._variant = 0

    def announce(self, title, artist, prepare):
        """*prepare(texto)* devolve a função que fala, ou ``None`` (veja ``output``)."""
        text = announcement_text(title, artist, self._variant)
        if not text:
            return
        self._variant += 1
        generation = self._next_generation()
        self._start(self._run, text, prepare, generation)

    def cancel(self):
        """Corta a fala; a música volta aos poucos."""
        self._next_generation()
        if self._ramp.gain < 1.0:
            self._start(self._ramp.to, 1.0, RESTORE_MS)

    def cut(self):
        """Corta a fala e deixa o volume como está, até o :meth:`reset`."""
        self._next_generation()
        self._ramp.freeze()

    def reset(self):
        """Corta a fala e volta ao volume cheio de uma vez."""
        self._next_generation()
        self._ramp.reset()

    def _next_generation(self):
        with self._lock:
            self._generation += 1
            return self._generation

    @staticmethod
    def _start(target, *args):
        threading.Thread(target=target, args=args, name="keytune-track-announcer", daemon=True).start()

    def _stale(self, generation):
        with self._lock:
            return generation != self._generation

    def _run(self, text, prepare, generation):
        speak = prepare(text)
        if speak is None:
            return
        self._sleep(START_DELAY_SECONDS)
        if self._stale(generation):
            return
        try:
            self._ramp.to(DUCK_GAIN, LOWER_MS)
            if not self._stale(generation):
                speak(lambda: self._stale(generation))
        finally:
            # Cancelada bem no começo da descida, é esta thread que devolve o volume.
            self._ramp.to(1.0, RESTORE_MS)
