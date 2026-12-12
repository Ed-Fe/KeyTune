"""Os efeitos de som ativos no player, num retrato imutável.

O retrato é tirado pela janela na hora em que a cópia é pedida; daqui em diante
nada depende do player nem do wx. Só funções puras.
"""

from __future__ import annotations

import re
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
    # Se a mídia que toca tem o ReplayGain da faixa gravado, como o MPV leu ao
    # abri-la (``media_has_replaygain`` do player). Sem ele o modo não muda nada.
    media_has_replaygain: bool = False


# Filtros que o equalizador põe numa curva plana: pré-amplificação de 0 dB, bandas
# em 0 dB e o limitador de segurança. Um preset embutido com filtros extras
# (faixa, dinâmica) não casa com isto e continua mudando o som.
_FLAT_EQUALIZER_FILTER = re.compile(
    r"volume=volume=[+-]?0(?:\.0*)?dB"
    r"|equalizer=f=[\d.]+:t=o:w=[\d.]+:g=[+-]?0(?:\.0*)?"
    r"|alimiter=limit=0\.97:attack=5:release=50:level=disabled"
)


def is_flat_equalizer_chain(chain) -> bool:
    """Se a cadeia do equalizador (``lavfi=[...]``) é de um preset plano, que não muda o som.

    Como no Android, um preset plano sem filtros extras não conta como efeito.
    """
    text = str(chain or "").strip()
    if not (text.startswith("lavfi=[") and text.endswith("]")):
        return False
    parts = [part.strip() for part in text[len("lavfi=["):-1].split(",")]
    return bool(parts) and all(_FLAT_EQUALIZER_FILTER.fullmatch(part) for part in parts)


def _speed_changes(speed) -> bool:
    try:
        return abs(float(speed) - 1.0) > 1e-6
    except (TypeError, ValueError):
        return False


def replaygain_applies(snapshot: EffectSnapshot) -> bool:
    """Se o player está aplicando o ReplayGain na mídia: modo ligado e ganho gravado nela.

    É também quando a normalização sai da cadeia do player (veja ``replaygain``).
    """
    return bool(snapshot.media_has_replaygain) and (
        normalize_replaygain_mode(snapshot.replaygain_mode) != REPLAYGAIN_OFF
    )


def active_effects(snapshot: EffectSnapshot) -> tuple[str, ...]:
    """Os efeitos do retrato que de fato mudam o som, na ordem de ``EFFECT_IDS``.

    Como no player: o ReplayGain só entra com o modo ligado numa mídia que tem o
    ganho gravado, e aí a normalização sai, porque ele toma o lugar dela. Um
    equalizador com preset plano não entra.
    """
    active = set()
    try:
        if int(snapshot.pitch_semitones):
            active.add(EFFECT_PITCH)
    except (TypeError, ValueError):
        pass
    if _speed_changes(snapshot.speed):
        active.add(EFFECT_SPEED)
    equalizer_chain = str(snapshot.equalizer_chain or "").strip()
    if equalizer_chain and not is_flat_equalizer_chain(equalizer_chain):
        active.add(EFFECT_EQUALIZER)
    if normalize_effect(snapshot.special_effect) != EFFECT_NONE:
        active.add(EFFECT_SPECIAL)
    replaygain = replaygain_applies(snapshot)
    if snapshot.normalization and not replaygain:
        active.add(EFFECT_NORMALIZATION)
    if normalize_compressor_mode(snapshot.compressor_mode) != COMPRESSOR_OFF:
        active.add(EFFECT_COMPRESSOR)
    if replaygain:
        active.add(EFFECT_REPLAYGAIN)
    return tuple(effect for effect in EFFECT_IDS if effect in active)


def effective_selection(snapshot: EffectSnapshot, selected) -> tuple[str, ...]:
    """Os efeitos escolhidos que estão ativos, na ordem de ``EFFECT_IDS``.

    Ids desconhecidos e efeitos desligados no retrato são ignorados.
    """
    chosen = {str(effect) for effect in (selected or ())}
    return tuple(effect for effect in active_effects(snapshot) if effect in chosen)
