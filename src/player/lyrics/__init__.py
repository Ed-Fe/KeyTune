"""Lyrics lookup service.

Network access and response parsing for song lyrics live here, isolated from
the wxPython UI (``frames/lyrics_panel.py``). Two providers are queried in
order: LRCLIB first (fast, HTTP, with synchronized lyrics when it has them) and
YouTube Music as a fallback (broader catalogue of plain lyrics, reuses the
managed ``ytmusicapi`` dependency). ``lrc`` parses the synchronized format.
"""

from .lrc import LyricLine, line_index_at, parse_lrc
from .service import (
    HEADER_LINE_COUNT,
    STATUS_FOUND,
    STATUS_INSTRUMENTAL,
    STATUS_NETWORK_ERROR,
    STATUS_NOT_FOUND,
    LyricsResult,
    fetch_lyrics,
)

__all__ = [
    "HEADER_LINE_COUNT",
    "STATUS_FOUND",
    "STATUS_INSTRUMENTAL",
    "STATUS_NETWORK_ERROR",
    "STATUS_NOT_FOUND",
    "LyricLine",
    "LyricsResult",
    "fetch_lyrics",
    "line_index_at",
    "parse_lrc",
]
