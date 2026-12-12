"""Nome do arquivo e título da cópia: o original mais o que mudou nela."""

from __future__ import annotations

import os

from ..i18n import _
from .effects import (
    EFFECT_PITCH,
    EFFECT_SPEED,
    TIME_PITCH_EFFECTS,
    EffectSnapshot,
    effective_selection,
)


def format_decimal(value: float) -> str:
    """Número curto com a vírgula decimal da língua: ``1,25`` (``1.25`` em inglês); ``2`` sem casas."""
    whole, _separator, fraction = f"{float(value):g}".partition(".")
    if not fraction:
        return whole
    # Tradutores: um número com casas decimais (a parte inteira e as casas); troque
    # só a vírgula pelo separador decimal da língua, como "{whole}.{fraction}".
    return _("{whole},{fraction}").format(whole=whole, fraction=fraction)


def format_speed(speed: float) -> str:
    """Velocidade como ``1,25x`` (o separador decimal é traduzido)."""
    return _("{rate}x").format(rate=format_decimal(speed))


def format_pitch(semitones: int) -> str:
    """Tom como ``tom +2`` ou ``tom -3``."""
    return _("tom {semitones:+d}").format(semitones=int(semitones))


def effects_suffix(snapshot: EffectSnapshot, selected) -> str:
    """``tom +2, 1,25x, efeitos``: o que a cópia muda, sem os parênteses; vazio se nada."""
    chosen = effective_selection(snapshot, selected)
    details = []
    if EFFECT_PITCH in chosen:
        details.append(format_pitch(snapshot.pitch_semitones))
    if EFFECT_SPEED in chosen:
        details.append(format_speed(snapshot.speed))
    if any(effect not in TIME_PITCH_EFFECTS for effect in chosen):
        details.append(_("efeitos"))
    return ", ".join(details)


def _with_suffix(text: str, suffix: str) -> str:
    if not suffix:
        return text
    return _("{name} ({details})").format(name=text, details=suffix)


def output_stem(source_path, snapshot: EffectSnapshot, selected) -> str:
    """Nome da cópia, sem extensão: ``Música (tom +2, 1,25x)``."""
    stem = os.path.splitext(os.path.basename(str(source_path or "")))[0] or _("cópia")
    return _with_suffix(stem, effects_suffix(snapshot, selected))


def title_with_suffix(original_title, snapshot: EffectSnapshot, selected) -> str:
    """O título da tag com o mesmo sufixo do nome do arquivo; vazio continua vazio."""
    title = str(original_title or "").strip()
    if not title:
        return ""
    return _with_suffix(title, effects_suffix(snapshot, selected))
