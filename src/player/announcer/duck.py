"""Abaixa e devolve a música aos poucos, enquanto o locutor fala.

Só calcula um ganho de 0 a 1, aplicado por cima do volume do usuário: mudar o
volume durante a fala continua funcionando.
"""

import threading

# O volume do MPV é cúbico: 0,65 dá cerca de -11 dB, e a música segue audível.
DUCK_GAIN = 0.65
LOWER_MS = 900
RESTORE_MS = 1800
STEP_MS = 30


def ramp_levels(start, end, duration_ms, step_ms=STEP_MS):
    """Os ganhos da rampa, que começa e termina devagar (smoothstep)."""
    steps = max(1, round(duration_ms / step_ms))
    levels = []
    for step in range(1, steps + 1):
        progress = step / steps
        eased = progress * progress * (3.0 - 2.0 * progress)
        levels.append(start + (end - start) * eased)
    levels[-1] = end
    return levels


class DuckRamp:
    """Uma rampa por vez: a nova parte de onde a anterior estava."""

    def __init__(self, set_gain, sleep):
        self._set_gain = set_gain
        self._sleep = sleep
        self._lock = threading.Lock()
        self._serial = 0
        self._frozen = False
        self.gain = 1.0

    def to(self, target, duration_ms):
        """Vai até *target*; para antes se outra rampa começar."""
        with self._lock:
            if self._frozen:
                return
            self._serial += 1
            serial = self._serial
            start = self.gain
        if start == target:
            return
        for level in ramp_levels(start, target, duration_ms):
            with self._lock:
                if serial != self._serial:
                    return
                self.gain = level
                self._set_gain(level)
            self._sleep(STEP_MS / 1000)

    def freeze(self):
        """Para onde está: quem mexe no volume agora é outro (um fade de pausa)."""
        with self._lock:
            self._serial += 1
            self._frozen = True

    def reset(self):
        """Volta ao ganho cheio de uma vez, sem avisar."""
        with self._lock:
            self._serial += 1
            self._frozen = False
            self.gain = 1.0
