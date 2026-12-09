"""Detecção dos easter eggs, independente da interface."""

from datetime import date
from random import choice
from typing import NamedTuple

from .i18n import _


# Entre uma tecla e outra do código; passou disso, as teclas voltam a ser atalhos.
CODE_KEY_TIMEOUT_SECONDS = 2.0
# Até aqui (↑ ↑ ↓ ↓ ← →) o código se parece com o uso normal, e o volume e a
# posição voltam para onde estavam. Dali em diante as teclas são só do código.
CODE_KEYS_PASSED_THROUGH = 6


class CodeKey(NamedTuple):
    consumed: bool = False
    completed: bool = False


class KonamiDetector:
    def __init__(self, up: int, down: int, left: int, right: int):
        self._sequence = (up, up, down, down, left, right, left, right, ord("B"), ord("A"))
        self._matched = 0
        self._last_time = 0.0

    def feed(self, key: int | None, now: float) -> CodeKey:
        if now - self._last_time > CODE_KEY_TIMEOUT_SECONDS:
            self._matched = 0
        self._last_time = now
        if key != self._sequence[self._matched]:
            # Uma seta para cima a mais ainda deixa as duas últimas valendo
            # como começo (↑ ↑ ↑ ↓ ↓ … completa a sequência).
            if key == self._sequence[0]:
                self._matched = 2 if self._matched == 2 else 1
            else:
                self._matched = 0
            return CodeKey()
        self._matched += 1
        consumed = self._matched > CODE_KEYS_PASSED_THROUGH
        if self._matched == len(self._sequence):
            self._matched = 0
            return CodeKey(consumed=True, completed=True)
        return CodeKey(consumed=consumed)


class MaxVolumeCounter:
    def __init__(self):
        self._attempts = 0

    def feed(self, volume: int, delta: int, maximum: int = 100) -> bool:
        if volume == maximum and delta > 0:
            self._attempts += 1
            return self._attempts == 5
        self._attempts = 0
        return False


def max_volume_message() -> str:
    return choice((
        _("O vizinho agradece."),
        _("Mais alto que isso, só o carro de som."),
        _("Os alto-falantes pediram arrego."),
    ))


def special_date_message(day: date) -> str | None:
    match day.month, day.day:
        case 12, 25:
            return _("Feliz Natal! O KeyTune deseja boas festas.")
        case 1, 1:
            return _("Feliz ano novo!")
        case 4, 1:
            return _("Hoje é 1º de abril. Cuidado com o que você ouve!")
    return None
