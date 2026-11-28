"""Estatísticas anuais do histórico local e texto para o leitor do KeyTune."""

from collections import Counter
from collections.abc import Iterable
from dataclasses import dataclass
from datetime import datetime

from ..i18n import _, ngettext
from .models import HistoryEntry, media_path_key


@dataclass(frozen=True)
class Retrospective:
    year: int
    total_plays: int
    duration_ms: int | None
    top_tracks: tuple[tuple[str, int], ...]
    top_artists: tuple[tuple[str, int], ...]
    favorite_month: int | None
    favorite_weekday: int | None
    first_track: str | None


def history_years(entries: Iterable[HistoryEntry]) -> list[int]:
    return sorted({datetime.fromtimestamp(entry.played_epoch).year for entry in entries}, reverse=True)


def _rank(counts, labels, limit):
    keys = sorted(counts, key=lambda key: (-counts[key], labels[key].casefold(), key))
    return tuple((labels[key], counts[key]) for key in keys[:limit])


def _favorite(counts):
    return min(counts, key=lambda number: (-counts[number], number), default=None)


def build_retrospective(entries: Iterable[HistoryEntry], year: int) -> Retrospective:
    """Usa o calendário local, como a janela do histórico."""
    tracks = Counter()
    artists = Counter()
    months = Counter()
    weekdays = Counter()
    track_labels = {}
    artist_labels = {}
    duration_ms = 0
    first_track = None
    ordered = sorted(entries, key=lambda entry: (entry.played_epoch, entry.entry_id))
    for entry in ordered:
        played = datetime.fromtimestamp(entry.played_epoch)
        if played.year != year:
            continue

        title = " ".join(entry.display_label.split())
        if first_track is None:
            first_track = title
        track = media_path_key(entry.media_path)
        tracks[track] += 1
        track_labels[track] = title
        artist, separator, song = title.partition(" - ")
        if separator and artist.strip() and song.strip():
            artist = artist.strip()
            artist_key = artist.casefold()
            artists[artist_key] += 1
            artist_labels.setdefault(artist_key, artist)

        months[played.month] += 1
        weekdays[played.weekday()] += 1
        duration_ms += max(0, entry.duration_ms)

    return Retrospective(
        year=year,
        total_plays=months.total(),
        duration_ms=duration_ms or None,
        top_tracks=_rank(tracks, track_labels, 10),
        top_artists=_rank(artists, artist_labels, 5),
        favorite_month=_favorite(months),
        favorite_weekday=_favorite(weekdays),
        first_track=first_track,
    )


def _play_count(count):
    return ngettext("{count} reprodução", "{count} reproduções", count).format(count=count)


def _listening_time(duration_ms):
    """Horas e minutos por extenso: o leitor de tela lê "1:02:03" como um horário."""
    total_minutes = max(1, round(duration_ms / 60000))
    hours, minutes = divmod(total_minutes, 60)
    hours_text = ngettext("{count} hora", "{count} horas", hours).format(count=hours)
    minutes_text = ngettext("{count} minuto", "{count} minutos", minutes).format(count=minutes)
    if hours and minutes:
        return _("{hours} e {minutes}").format(hours=hours_text, minutes=minutes_text)
    return hours_text if hours else minutes_text


def _ranking_lines(ranking):
    return [
        _("{rank}. {name} — {plays}").format(rank=rank, name=name, plays=_play_count(count))
        for rank, (name, count) in enumerate(ranking, start=1)
    ]


def format_retrospective(report: Retrospective) -> str:
    if not report.total_plays:
        return _("Seu histórico de {year} ainda está em silêncio. Quando houver reproduções registradas, elas aparecem aqui.").format(
            year=report.year
        )

    months = (
        _("Janeiro"), _("Fevereiro"), _("Março"), _("Abril"), _("Maio"), _("Junho"),
        _("Julho"), _("Agosto"), _("Setembro"), _("Outubro"), _("Novembro"), _("Dezembro"),
    )
    weekdays = (
        _("Segunda-feira"), _("Terça-feira"), _("Quarta-feira"), _("Quinta-feira"),
        _("Sexta-feira"), _("Sábado"), _("Domingo"),
    )
    sections = [
        _("Sua trilha sonora de {year}").format(year=report.year),
        _("O histórico local registrou {plays}.").format(plays=_play_count(report.total_plays)),
    ]
    if report.duration_ms is not None:
        # A posição é capturada no início da reprodução. A duração dá uma
        # estimativa baseada nas faixas inteiras de duração conhecida.
        sections.append(
            _("Tempo estimado pelas durações conhecidas: {duration}.").format(
                duration=_listening_time(report.duration_ms)
            )
        )

    sections.append("\n".join([_("Faixas no replay"), *_ranking_lines(report.top_tracks)]))
    if report.top_artists:
        sections.append("\n".join([_("Artistas mais ouvidos"), *_ranking_lines(report.top_artists)]))
    sections.append("\n".join([
        _("Quando o som rolou"),
        _("Mês com mais reproduções: {month}.").format(month=months[report.favorite_month - 1]),
        _("Dia da semana favorito: {weekday}.").format(weekday=weekdays[report.favorite_weekday]),
    ]))
    sections.append("\n".join([_("A faixa de abertura"), report.first_track]))
    return "\n\n".join(sections)
