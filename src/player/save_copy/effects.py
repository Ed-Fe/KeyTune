"""Os efeitos de som ativos no player, num retrato imutável.

O retrato é tirado pela janela na hora em que a cópia é pedida; daqui em diante
nada depende do player nem do wx. Só funções puras.
"""

from __future__ import annotations

from dataclasses import dataclass

from ..equalizer.dynamics import COMPRESSOR_OFF, normalize_compressor_mode
from ..equalizer.effects import EFFECT_NONE, normalize_effect
from ..replaygain import REPLAYGAIN_OFF, normalize_replaygain_mode


EFFECT_PITCH = "pitch"
EFFECT_SPEED = "speed"
EFFECT_EQUALIZER = "equalizer"
EFFECT_SPECIAL = "special"
EFFECT_NORMALIZATION = "normalization"
EFFECT_COMPRESSOR = "compressor"
EFFECT_REPLAYGAIN = "replaygain"
# Ordem estável, usada nas listas da interface e nos nomes dos arquivos.
EFFECT_IDS = (
    EFFECT_PITCH,
    EFFECT_SPEED,
    EFFECT_EQUALIZER,
    EFFECT_SPECIAL,
    EFFECT_NORMALIZATION,
    EFFECT_COMPRESSOR,
    EFFECT_REPLAYGAIN,
)
# Efeitos que mexem no tempo ou na afinação; os demais só mudam o timbre e o volume.
TIME_PITCH_EFFECTS = frozenset({EFFECT_PITCH, EFFECT_SPEED})


@dataclass(frozen=True, slots=True)
class EffectSnapshot:
    pitch_semitones: int = 0
    speed: float = 1.0
    # Cadeia do MPV do equalizador da aba (``lavfi=[...]``); vazia sem equalizador.
    equalizer_chain: str = ""
    # Nome do preset do equalizador, só para os rótulos.
    equalizer_name: str = ""
    special_effect: str = EFFECT_NONE
    normalization: bool = False
    compressor_mode: str = COMPRESSOR_OFF
    replaygain_mode: str = REPLAYGAIN_OFF


def _speed_changes(speed) -> bool:
    try:
        return abs(float(speed) - 1.0) > 1e-6
    except (TypeError, ValueError):
        return False


def active_effects(snapshot: EffectSnapshot) -> tuple[str, ...]:
    """Os efeitos do retrato que de fato mudam o som, na ordem de ``EFFECT_IDS``.

    O ReplayGain entra quando o modo está ligado; se o arquivo tem o ganho
    gravado só se sabe ao lê-lo.
    """
    active = set()
    try:
        if int(snapshot.pitch_semitones):
            active.add(EFFECT_PITCH)
    except (TypeError, ValueError):
        pass
    if _speed_changes(snapshot.speed):
        active.add(EFFECT_SPEED)
    if str(snapshot.equalizer_chain or "").strip():
        active.add(EFFECT_EQUALIZER)
    if normalize_effect(snapshot.special_effect) != EFFECT_NONE:
        active.add(EFFECT_SPECIAL)
    if snapshot.normalization:
        active.add(EFFECT_NORMALIZATION)
    if normalize_compressor_mode(snapshot.compressor_mode) != COMPRESSOR_OFF:
        active.add(EFFECT_COMPRESSOR)
    if normalize_replaygain_mode(snapshot.replaygain_mode) != REPLAYGAIN_OFF:
        active.add(EFFECT_REPLAYGAIN)
    return tuple(effect for effect in EFFECT_IDS if effect in active)


def effective_selection(snapshot: EffectSnapshot, selected) -> tuple[str, ...]:
    """Os efeitos escolhidos que estão ativos, na ordem de ``EFFECT_IDS``.

    Ids desconhecidos e efeitos desligados no retrato são ignorados.
    """
    chosen = {str(effect) for effect in (selected or ())}
    return tuple(effect for effect in active_effects(snapshot) if effect in chosen)
