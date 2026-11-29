"""LRCLIB lyrics provider.

Queries the public LRCLIB API (https://lrclib.net, no key) over HTTPS with
normal certificate verification. The lookup goes from the most precise request
to the broadest one, at most three requests in a row:

1. ``/api/get`` with artist, title and duration: LRCLIB's exact match, which
   only answers when the duration is within 2 seconds of its record.
2. ``/api/search`` with ``track_name`` and ``artist_name``.
3. ``/api/search`` with a free ``q`` query built from a cleaned title, for
   titles such as "Artist - Song (Official Video)".

Synchronized lyrics are preferred; plain lyrics are the fallback. A network
failure raises :class:`LyricsNetworkError` so the caller can tell "no internet"
apart from "no lyrics for this song".
"""

import json
import re
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass

from ..constants import APP_TITLE, APP_VERSION
from ..log import get_logger

_logger = get_logger(__name__)

LRCLIB_BASE_URL = "https://lrclib.net/api"
LRCLIB_GET_URL = f"{LRCLIB_BASE_URL}/get"
LRCLIB_SEARCH_URL = f"{LRCLIB_BASE_URL}/search"
_REQUEST_TIMEOUT_SECONDS = 8
# LRCLIB's own tolerance for /api/get; reused to rank search results.
DURATION_TOLERANCE_SECONDS = 2.0
_MAX_DURATION_SECONDS = 3600

# Common decorations of online video titles that never belong to the song name.
_TITLE_NOISE_RE = re.compile(
    r"\s*[\(\[][^\)\]]*\b(official|oficial|video|v[ií]deo|lyrics?|letra|audio|[aá]udio|clipe|clip|"
    r"visualizer|hd|4k|remaster(?:ed)?|live|ao vivo|en vivo)\b[^\)\]]*[\)\]]",
    re.IGNORECASE,
)


class LyricsNetworkError(Exception):
    """LRCLIB could not be reached (no connection, timeout, server busy)."""


@dataclass(frozen=True)
class LrclibLyrics:
    track_name: str
    artist_name: str
    plain_lyrics: str = ""
    synced_lyrics: str = ""
    instrumental: bool = False
    duration: float = 0.0


def _user_agent():
    # LRCLIB asks clients to identify themselves with name, version and a link.
    return f"{APP_TITLE}/{APP_VERSION} (https://github.com/Ed-Fe/KeyTune)"


def _request_json(url, params):
    """Return ``(status_code, data)``; raise :class:`LyricsNetworkError` when offline.

    A 404 is an answer ("not found"), not a failure, and comes back as
    ``(404, None)``.
    """
    full_url = f"{url}?{urllib.parse.urlencode(params)}"
    request = urllib.request.Request(
        full_url,
        headers={"Accept": "application/json", "User-Agent": _user_agent()},
    )
    try:
        with urllib.request.urlopen(request, timeout=_REQUEST_TIMEOUT_SECONDS) as response:
            status = response.getcode()
            body = response.read()
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return 404, None
        if exc.code == 429 or exc.code >= 500:
            raise LyricsNetworkError(f"LRCLIB answered HTTP {exc.code}") from exc
        _logger.debug("LRCLIB lyrics lookup rejected: HTTP %s", exc.code)
        return exc.code, None
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise LyricsNetworkError(str(exc)) from exc

    if status != 200:
        return status, None
    try:
        return status, json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
        _logger.debug("LRCLIB returned an unreadable answer: %s", exc)
        return status, None


def _record_from_json(data):
    if not isinstance(data, dict):
        return None
    try:
        duration = float(data.get("duration") or 0.0)
    except (TypeError, ValueError):
        duration = 0.0
    return LrclibLyrics(
        track_name=str(data.get("trackName") or data.get("name") or "").strip(),
        artist_name=str(data.get("artistName") or "").strip(),
        plain_lyrics=str(data.get("plainLyrics") or ""),
        synced_lyrics=str(data.get("syncedLyrics") or ""),
        instrumental=bool(data.get("instrumental")),
        duration=duration,
    )


def _has_lyrics(record):
    return bool(record and (record.synced_lyrics.strip() or record.plain_lyrics.strip()))


def _duration_matches(record, duration_seconds):
    if not duration_seconds or not record.duration:
        return False
    return abs(record.duration - float(duration_seconds)) <= DURATION_TOLERANCE_SECONDS


def choose_best_record(records, duration_seconds=None):
    """Pick the search result to show, or ``None`` when none has lyrics.

    Order of preference: a matching duration, then synchronized lyrics, then
    LRCLIB's own ranking (the order of the list). Instrumental records are
    skipped: a search hit is not precise enough to declare a song instrumental.
    """
    candidates = [
        (index, record)
        for index, record in enumerate(records)
        if record is not None and not record.instrumental and _has_lyrics(record)
    ]
    if not candidates:
        return None

    def rank(entry):
        index, record = entry
        return (
            0 if _duration_matches(record, duration_seconds) else 1,
            0 if record.synced_lyrics.strip() else 1,
            index,
        )

    return min(candidates, key=rank)[1]


def clean_title(title):
    """Drop video decorations such as "(Official Video)" or "[Lyrics]"."""
    cleaned = _TITLE_NOISE_RE.sub("", str(title or ""))
    return " ".join(cleaned.split()).strip(" -")


def _valid_duration(duration_seconds):
    try:
        value = float(duration_seconds or 0)
    except (TypeError, ValueError):
        return None
    if 1 <= value <= _MAX_DURATION_SECONDS:
        return value
    return None


def _search(params, duration_seconds):
    status, data = _request_json(LRCLIB_SEARCH_URL, params)
    if status != 200 or not isinstance(data, list):
        return None
    return choose_best_record([_record_from_json(item) for item in data], duration_seconds)


def fetch_lrclib_lyrics(artist, title, duration_seconds=None):
    """Return an :class:`LrclibLyrics` or ``None`` when LRCLIB has nothing.

    Raises :class:`LyricsNetworkError` when LRCLIB cannot be reached at all.
    """
    artist = str(artist or "").strip()
    title = str(title or "").strip()
    if not artist and not title:
        return None
    duration = _valid_duration(duration_seconds)

    if artist and title and duration is not None:
        status, data = _request_json(
            LRCLIB_GET_URL,
            {"track_name": title, "artist_name": artist, "duration": int(round(duration))},
        )
        record = _record_from_json(data) if status == 200 else None
        if record is not None and (record.instrumental or _has_lyrics(record)):
            return record

    if title:
        params = {"track_name": title}
        if artist:
            params["artist_name"] = artist
        record = _search(params, duration)
        if record is not None:
            return record

    query = " ".join(part for part in (artist, clean_title(title)) if part)
    if query:
        return _search({"q": query}, duration)
    return None
