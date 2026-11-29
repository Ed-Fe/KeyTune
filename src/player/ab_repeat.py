"""Repetição A-B: os limites do trecho, sem nada de wx nem do MPV.

O trecho é marcado na hora (início e fim, na posição em que a mídia está) ou
tirado dos marcadores: do marcador em que a mídia está, ou do último antes
dela, até o marcador seguinte. Quem repete é o MPV (``ab-loop-a`` e
``ab-loop-b``); aqui só se decide de onde a onde.
"""

from __future__ import annotations

from .bookmarks.store import sort_bookmarks


# Um trecho mais curto que isto não dá para ouvir; vira engano de tecla.
MIN_AB_LENGTH_MS = 500


def ordered_ab_range(first_ms, second_ms):
    """``(início, fim)`` com os dois pontos em ordem, ou ``None`` se o trecho for curto demais."""
    try:
        first_ms = max(0, int(first_ms))
        second_ms = max(0, int(second_ms))
    except (TypeError, ValueError):
        return None
    start_ms, end_ms = sorted((first_ms, second_ms))
    if end_ms - start_ms < MIN_AB_LENGTH_MS:
        return None
    return start_ms, end_ms


def ab_range_between_bookmarks(bookmarks, position_ms):
    """O trecho entre os marcadores em volta de *position_ms*.

    O início é o último marcador até a posição (ou o começo da mídia, se não
    houver nenhum antes); o fim, o primeiro marcador depois da posição.
    Devolve ``None`` quando não há marcador depois.
    """
    try:
        position_ms = max(0, int(position_ms or 0))
    except (TypeError, ValueError):
        position_ms = 0
    ordered = sort_bookmarks(bookmarks or ())
    start_ms = 0
    for bookmark in ordered:
        if bookmark.position_ms <= position_ms:
            start_ms = bookmark.position_ms
        else:
            break
    for bookmark in ordered:
        if bookmark.position_ms > position_ms and bookmark.position_ms - start_ms >= MIN_AB_LENGTH_MS:
            return start_ms, bookmark.position_ms
    return None
