"""Os capítulos de uma mídia e as contas para andar entre eles.

Os capítulos vêm do MPV (M4B, MP3 com quadros CHAP, MKV, OGG e o que mais o
FFmpeg lê) ou da página do vídeo no YouTube. Aqui eles viram uma lista só, em
ordem, e as funções dizem em qual capítulo uma posição está e para onde as
teclas de próximo e anterior levam. Nada aqui depende do wx nem do MPV.
"""

from __future__ import annotations

from dataclasses import dataclass

from ..i18n import _
from ..position_text import format_position

# "Capítulo anterior" logo depois do início de um capítulo vai ao de trás; mais
# adiante, volta ao começo do capítulo atual, como a faixa anterior de um CD.
RESTART_CURRENT_CHAPTER_AFTER_MS = 3000

# Pular para o capítulo seguinte não pode cair no mesmo capítulo por causa de um
# arredondamento do tempo que o MPV informa.
_NEXT_CHAPTER_MARGIN_MS = 250


@dataclass(frozen=True)
class Chapter:
    title: str
    start_ms: int


def _clean_title(value):
    return " ".join(str(value or "").split())


def normalize_chapters(chapters):
    """Capítulos em ordem de início, sem repetidos e sem posições negativas."""
    by_start = {}
    for chapter in chapters or ():
        start_ms = max(0, int(chapter.start_ms))
        # Dois capítulos no mesmo ponto: vale o primeiro que tem título.
        if start_ms not in by_start or (not by_start[start_ms].title and chapter.title):
            by_start[start_ms] = Chapter(_clean_title(chapter.title), start_ms)
    return tuple(by_start[start] for start in sorted(by_start))


def chapters_from_mpv(entries):
    """Capítulos a partir da propriedade ``chapter-list`` do MPV.

    Cada entrada é um dicionário com ``time`` (segundos) e, quando o arquivo traz,
    ``title``. Entradas sem tempo válido são ignoradas.
    """
    chapters = []
    for entry in entries or ():
        if not isinstance(entry, dict):
            continue
        try:
            start_seconds = float(entry.get("time"))
        except (TypeError, ValueError):
            continue
        if start_seconds != start_seconds:  # NaN
            continue
        chapters.append(Chapter(_clean_title(entry.get("title")), int(round(start_seconds * 1000))))
    return normalize_chapters(chapters)


def chapters_from_seconds(entries):
    """Capítulos a partir de pares ``(título, início em segundos)``, como os do YouTube."""
    chapters = []
    for title, start_seconds in entries or ():
        try:
            chapters.append(Chapter(_clean_title(title), int(round(float(start_seconds) * 1000))))
        except (TypeError, ValueError):
            continue
    return normalize_chapters(chapters)


def chapter_index_at(chapters, position_ms):
    """Índice do capítulo que contém *position_ms*; ``-1`` antes do primeiro."""
    position_ms = max(0, int(position_ms or 0))
    current = -1
    for index, chapter in enumerate(chapters or ()):
        if chapter.start_ms <= position_ms:
            current = index
        else:
            break
    return current


def next_chapter_index(chapters, position_ms):
    """Capítulo para onde "próximo" leva; ``None`` no último."""
    position_ms = max(0, int(position_ms or 0)) + _NEXT_CHAPTER_MARGIN_MS
    for index, chapter in enumerate(chapters or ()):
        if chapter.start_ms > position_ms:
            return index
    return None


def previous_chapter_index(chapters, position_ms, restart_after_ms=RESTART_CURRENT_CHAPTER_AFTER_MS):
    """Capítulo para onde "anterior" leva; ``None`` quando não há para onde voltar.

    Passados *restart_after_ms* do início do capítulo atual, volta ao começo dele.
    """
    if not chapters:
        return None
    position_ms = max(0, int(position_ms or 0))
    current = chapter_index_at(chapters, position_ms)
    if current < 0:
        return None
    if position_ms - chapters[current].start_ms > restart_after_ms:
        return current
    return current - 1 if current > 0 else None


def chapter_title(chapters, index):
    """O título do capítulo, ou "Capítulo N" quando o arquivo não dá nome a ele."""
    title = chapters[index].title
    return title or _("Capítulo {number}").format(number=index + 1)


def chapter_announcement(chapters, index):
    """O que o leitor de tela fala ao chegar num capítulo: o nome primeiro."""
    return _("{title}, capítulo {number} de {total}.").format(
        title=chapter_title(chapters, index),
        number=index + 1,
        total=len(chapters),
    )


def chapter_list_label(chapters, index):
    """A linha do capítulo na lista: nome e onde ele começa."""
    return _("{title}, {position}").format(
        title=chapter_title(chapters, index),
        position=format_position(chapters[index].start_ms),
    )
