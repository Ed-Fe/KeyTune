"""Como cada efeito ativo aparece na lista do diálogo: ``Tom: +2 semitons``."""

from __future__ import annotations

from ..equalizer.dynamics import compressor_mode_labels, normalize_compressor_mode
from ..equalizer.effects import effect_labels, normalize_effect
from ..i18n import _
from ..replaygain import normalize_replaygain_mode, replaygain_mode_labels
from .effects import (
    EFFECT_COMPRESSOR,
    EFFECT_EQUALIZER,
    EFFECT_NORMALIZATION,
    EFFECT_PITCH,
    EFFECT_REPLAYGAIN,
    EFFECT_SPECIAL,
    EFFECT_SPEED,
    EffectSnapshot,
    active_effects,
)
from .naming import format_speed


def _pitch_label(semitones: int) -> str:
    if abs(semitones) == 1:
        return _("Tom: {semitones:+d} semitom").format(semitones=semitones)
    return _("Tom: {semitones:+d} semitons").format(semitones=semitones)


def effect_label(effect: str, snapshot: EffectSnapshot) -> str:
    """O rótulo de *effect* com o valor que ele tem no retrato."""
    if effect == EFFECT_PITCH:
        return _pitch_label(int(snapshot.pitch_semitones))
    if effect == EFFECT_SPEED:
        return _("Velocidade: {rate}").format(rate=format_speed(snapshot.speed))
    if effect == EFFECT_EQUALIZER:
        name = str(snapshot.equalizer_name or "").strip()
        return _("Equalizador: {preset}").format(preset=name) if name else _("Equalizador")
    if effect == EFFECT_SPECIAL:
        return _("Efeito especial: {effect}").format(
            effect=effect_labels()[normalize_effect(snapshot.special_effect)]
        )
    if effect == EFFECT_NORMALIZATION:
        return _("Normalização de volume")
    if effect == EFFECT_COMPRESSOR:
        return _("Compressor: {mode}").format(
            mode=compressor_mode_labels()[normalize_compressor_mode(snapshot.compressor_mode)]
        )
    if effect == EFFECT_REPLAYGAIN:
        return _("ReplayGain: {mode}").format(
            mode=replaygain_mode_labels()[normalize_replaygain_mode(snapshot.replaygain_mode)]
        )
    raise ValueError(f"Unknown effect: {effect}")


def active_effect_choices(snapshot: EffectSnapshot) -> tuple[tuple[str, str], ...]:
    """``(id, rótulo)`` de cada efeito ativo, na ordem estável dos efeitos."""
    return tuple((effect, effect_label(effect, snapshot)) for effect in active_effects(snapshot))
