"""Textos das colunas do histórico de reprodução.

Funções puras, sem wxPython, para que a caixa do histórico só monte a lista e
para que cada formato possa ser testado sozinho. Datas usam o horário local.
"""

import time
from datetime import datetime

from ..i18n import _, ngettext
from .media_type import (
    MEDIA_TYPE_LINK,
    MEDIA_TYPE_LOCAL,
    MEDIA_TYPE_PODCAST,
    MEDIA_TYPE_RADIO,
    MEDIA_TYPE_YOUTUBE_MUSIC,
    MEDIA_TYPE_YOUTUBE_VIDEO,
    classify_media_type,
)


# Até quantos dias atrás a coluna "Quando" mostra o nome do dia da semana em vez
# da data: de anteontem até seis dias atrás, para não repetir o dia de hoje.
_WEEKDAY_NAME_MAX_DAYS = 6


def _weekday_name(weekday):
    """Nome do dia (0 = segunda), traduzido pelo catálogo e não pelo locale do sistema."""
    names = (
        _("segunda-feira"),
        _("terça-feira"),
        _("quarta-feira"),
        _("quinta-feira"),
        _("sexta-feira"),
        _("sábado"),
        _("domingo"),
    )
    return names[weekday]


def _media_type_label(media_type):
    labels = {
        MEDIA_TYPE_LOCAL: _("arquivo local"),
        MEDIA_TYPE_YOUTUBE_VIDEO: _("vídeo do YouTube"),
        MEDIA_TYPE_YOUTUBE_MUSIC: _("YouTube Music"),
        MEDIA_TYPE_PODCAST: _("podcast"),
        MEDIA_TYPE_RADIO: _("rádio"),
        MEDIA_TYPE_LINK: _("link"),
    }
    return labels.get(media_type, "")


def _normalize_epoch(epoch):
    try:
        return int(epoch or 0)
    except (TypeError, ValueError):
        return 0


def format_played_when(played_epoch, now=None):
    """Quando a mídia tocou, relativo a ``now`` (epoch; padrão: agora).

    Hoje e ontem por extenso, o nome do dia da semana até seis dias atrás e a
    data completa daí para trás (ou para uma data no futuro, se o relógio do
    computador tiver voltado).
    """
    normalized_epoch = _normalize_epoch(played_epoch)
    if normalized_epoch <= 0:
        return _("data desconhecida")

    played = datetime.fromtimestamp(normalized_epoch)
    reference = datetime.fromtimestamp(time.time() if now is None else now)
    clock = played.strftime("%H:%M")
    days_ago = (reference.date() - played.date()).days

    if days_ago == 0:
        return _("hoje, {time}").format(time=clock)
    if days_ago == 1:
        return _("ontem, {time}").format(time=clock)
    if 2 <= days_ago <= _WEEKDAY_NAME_MAX_DAYS:
        return _("{weekday}, {time}").format(weekday=_weekday_name(played.weekday()), time=clock)
    return _("{day}/{month}/{year} {time}").format(
        day=f"{played.day:02}",
        month=f"{played.month:02}",
        year=played.year,
        time=clock,
    )


def format_position(position_ms, duration_ms):
    """Ponto em que a reprodução parou, com a duração quando conhecida."""

    def as_clock(milliseconds):
        total_seconds = max(0, int(milliseconds or 0) // 1000)
        hours, remainder = divmod(total_seconds, 3600)
        minutes, seconds = divmod(remainder, 60)
        if hours:
            return f"{hours}:{minutes:02}:{seconds:02}"
        return f"{minutes}:{seconds:02}"

    if not position_ms:
        return ""

    if duration_ms and duration_ms > 0:
        return f"{as_clock(position_ms)} / {as_clock(duration_ms)}"

    return as_clock(position_ms)


def format_play_count(play_count):
    try:
        normalized_count = int(play_count or 0)
    except (TypeError, ValueError):
        normalized_count = 0

    return ngettext("{count} vez", "{count} vezes", normalized_count).format(count=normalized_count)


def format_media_type(media_path):
    """Rótulo da coluna "Tipo": arquivo local, vídeo do YouTube, podcast…"""
    return _media_type_label(classify_media_type(media_path))


def format_marks(favorite, rating):
    """Favorito e estrelas, como aparecem na coluna "Marcadores"."""
    parts = []
    if favorite:
        parts.append(_("favorito"))
    if rating > 0:
        parts.append(ngettext("{count} estrela", "{count} estrelas", rating).format(count=rating))
    return ", ".join(parts)
