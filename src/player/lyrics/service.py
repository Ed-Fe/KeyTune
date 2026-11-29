"""Dual-engine lyrics orchestration.

:func:`fetch_lyrics` runs synchronously and is meant to be called from a worker
thread. It queries LRCLIB first (synchronized lyrics when it has them), then
YouTube Music (plain lyrics only), and always returns a :class:`LyricsResult`
whose ``status`` tells the panel what to show.
"""

from dataclasses import dataclass

from ..i18n import _
from .lrc import parse_lrc, plain_text_from_lines
from .lrclib import LyricsNetworkError, fetch_lrclib_lyrics
from .ytmusic import fetch_ytmusic_lyrics

STATUS_FOUND = "found"
STATUS_NOT_FOUND = "not_found"
STATUS_INSTRUMENTAL = "instrumental"
STATUS_NETWORK_ERROR = "network_error"

# Lines of the source header written before the lyrics (header + blank line).
HEADER_LINE_COUNT = 2


@dataclass(frozen=True)
class LyricsResult:
    """What a lookup found.

    ``text`` is what the panel shows (source header included). When
    ``synced_lines`` is not empty, line ``i`` of the lyrics is line
    ``HEADER_LINE_COUNT + i`` of ``text``, so the panel can follow playback.
    """

    status: str
    text: str = ""
    synced_lines: tuple = ()
    source: str = ""

    @property
    def is_synced(self):
        return bool(self.synced_lines)


def fetch_lyrics(artist, title, *, duration_seconds=None, on_progress=None):
    """Look the lyrics up and return a :class:`LyricsResult` (never raises).

    ``on_progress`` is an optional callable invoked with a status message before
    the slower YouTube Music engine is queried, so the UI can reflect the wait.
    """
    artist = str(artist or "").strip()
    title = str(title or "").strip()
    if not artist and not title:
        return LyricsResult(STATUS_NOT_FOUND)

    lrclib_offline = False
    try:
        record = fetch_lrclib_lyrics(artist, title, duration_seconds)
    except LyricsNetworkError:
        record = None
        lrclib_offline = True

    if record is not None:
        if record.instrumental and not record.synced_lyrics.strip() and not record.plain_lyrics.strip():
            return LyricsResult(STATUS_INSTRUMENTAL, source=_("LRCLIB"))
        synced_lines = tuple(parse_lrc(record.synced_lyrics))
        if synced_lines:
            return LyricsResult(
                STATUS_FOUND,
                text=format_lyrics(
                    _("LRCLIB, sincronizada"),
                    record.track_name,
                    record.artist_name,
                    plain_text_from_lines(synced_lines),
                ),
                synced_lines=synced_lines,
                source=_("LRCLIB"),
            )
        if record.plain_lyrics.strip():
            return LyricsResult(
                STATUS_FOUND,
                text=format_lyrics(_("LRCLIB"), record.track_name, record.artist_name, record.plain_lyrics),
                source=_("LRCLIB"),
            )

    if on_progress is not None:
        on_progress(_("Buscando letra no YouTube Music..."))

    query = f"{artist} {title}".strip()
    ytmusic_result = fetch_ytmusic_lyrics(query)
    if ytmusic_result:
        raw_lyrics, found_title, found_artist = ytmusic_result
        return LyricsResult(
            STATUS_FOUND,
            text=format_lyrics(_("YT Music"), found_title, found_artist, raw_lyrics),
            source=_("YT Music"),
        )

    # YouTube Music swallows its own errors, so LRCLIB being unreachable is the
    # signal that the computer is offline rather than the song having no lyrics.
    return LyricsResult(STATUS_NETWORK_ERROR if lrclib_offline else STATUS_NOT_FOUND)


def format_lyrics(source_label, title, artist, raw_lyrics):
    display_title = title or _("Desconhecido")
    display_artist = artist or _("Desconhecido")
    header = _("[{source}: {title} - {artist}]").format(
        source=source_label, title=display_title, artist=display_artist
    )
    return f"{header}\r\n\r\n{_normalize_line_endings(raw_lyrics)}"


def _normalize_line_endings(text):
    return str(text).replace("\r\n", "\n").replace("\r", "\n").replace("\n", "\r\n")
