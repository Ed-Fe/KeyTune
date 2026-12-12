"""Nome do arquivo e título da cópia: o original mais o que mudou nela."""

from __future__ import annotations

import os
import unicodedata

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


# Maior nome de arquivo da cópia em bytes UTF-8. Os sistemas de arquivos param
# em 255; a mesma folga do Android deixa espaço para o que vier depois.
MAX_FILE_NAME_BYTES = 220


def _utf8_size(text: str) -> int:
    return len(text.encode("utf-8", "surrogatepass"))


def truncate_utf8(text: str, max_bytes: int) -> str:
    """O começo de *text* que cabe em *max_bytes* bytes UTF-8, sem partir caracteres.

    Um acento combinado não fica separado da letra dele: se ele não cabe, a
    letra sai junto.
    """
    if _utf8_size(text) <= max_bytes:
        return text
    size = 0
    end = 0
    for index, character in enumerate(text):
        size += _utf8_size(character)
        if size > max_bytes:
            break
        end = index + 1
    while 0 < end < len(text) and unicodedata.combining(text[end]):
        end -= 1
    return text[:end]


def output_stem(source_path, snapshot: EffectSnapshot, selected, *, max_bytes: int | None = None) -> str:
    """Nome da cópia, sem extensão: ``Música (tom +2, 1,25x)``.

    Com *max_bytes*, o nome da origem é encurtado para o todo caber nesse
    tamanho em UTF-8; o sufixo dos efeitos fica sempre inteiro.
    """
    stem = os.path.splitext(os.path.basename(str(source_path or "")))[0] or _("cópia")
    suffix = effects_suffix(snapshot, selected)
    name = _with_suffix(stem, suffix)
    if max_bytes is None or _utf8_size(name) <= max_bytes:
        return name
    budget = max_bytes - _utf8_size(_with_suffix("", suffix))
    # O Windows não aceita nome terminado em espaço ou ponto.
    short_stem = truncate_utf8(stem, max(0, budget)).rstrip(" .")
    if not short_stem:
        short_stem = truncate_utf8(_("cópia"), max(0, budget))
    return truncate_utf8(_with_suffix(short_stem, suffix), max_bytes).rstrip(" .")


def output_file_name(
    source_path,
    snapshot: EffectSnapshot,
    selected,
    extension: str,
    *,
    counter: int = 0,
    max_bytes: int = MAX_FILE_NAME_BYTES,
) -> str:
    """Nome do arquivo da cópia; *counter* acima de zero vira `` (1)``, `` (2)``... antes da extensão.

    O nome inteiro, com o contador e a extensão, cabe em *max_bytes* bytes UTF-8.
    """
    tail = (f" ({counter})" if counter else "") + (f".{extension}" if extension else "")
    stem = output_stem(source_path, snapshot, selected, max_bytes=max_bytes - _utf8_size(tail))
    return stem + tail


def title_with_suffix(original_title, snapshot: EffectSnapshot, selected) -> str:
    """O título da tag com o mesmo sufixo do nome do arquivo; vazio continua vazio."""
    title = str(original_title or "").strip()
    if not title:
        return ""
    return _with_suffix(title, effects_suffix(snapshot, selected))
