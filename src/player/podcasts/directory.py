"""Busca no diretório de podcasts da Apple (iTunes Search API).

A API é pública, gratuita e sem chave. Ela devolve o endereço do feed de cada
podcast; os episódios saem do próprio feed, lido pelo feedparser. As mais
ouvidas vêm do ranking público da Apple, que só traz os identificadores: o
endereço dos feeds é pedido depois, numa consulta só.
"""

import calendar
import json
import time
import urllib.error
import urllib.parse
import urllib.request

from ..constants import APP_TITLE, APP_VERSION
from ..log import get_logger
from .media import normalize_feed_url
from .models import PodcastEpisode, PodcastShow

_logger = get_logger(__name__)

SEARCH_URL = "https://itunes.apple.com/search"
LOOKUP_URL = "https://itunes.apple.com/lookup"
TOP_CHART_URL = "https://rss.marketingtools.apple.com/api/v2/{country}/podcasts/top/{limit}/podcasts.json"
# A API não devolve mais do que isso numa busca.
SEARCH_RESULT_LIMIT = 200
TOP_CHART_LIMIT = 100
_REQUEST_TIMEOUT_SECONDS = 15
_USER_AGENT = f"{APP_TITLE}/{APP_VERSION} (https://github.com/Ed-Fe)"
_DEFAULT_COUNTRY = "US"


class PodcastDirectoryError(Exception):
    """O diretório não respondeu ou respondeu algo que não dá para ler."""


def _fetch_json(url):
    request = urllib.request.Request(url, headers={"Accept": "application/json", "User-Agent": _USER_AGENT})
    with urllib.request.urlopen(request, timeout=_REQUEST_TIMEOUT_SECONDS) as response:
        return json.loads(response.read().decode("utf-8"))


def _text(value):
    return str(value or "").strip()


def _country(country_code):
    normalized_code = _text(country_code).upper()
    return normalized_code if len(normalized_code) == 2 and normalized_code.isalpha() else _DEFAULT_COUNTRY


def parse_iso_date(value):
    """``2024-05-01T10:00:00Z`` em segundos desde 1970; 0 quando não dá para ler."""
    text = _text(value)
    if not text:
        return 0
    for pattern in ("%Y-%m-%dT%H:%M:%SZ", "%Y-%m-%dT%H:%M:%S.%fZ", "%Y-%m-%d"):
        try:
            return int(calendar.timegm(time.strptime(text, pattern)))
        except ValueError:
            continue
    return 0


def show_from_directory(payload):
    """Um podcast da resposta da Apple; ``None`` sem o endereço do feed."""
    if not isinstance(payload, dict):
        return None
    feed_url = normalize_feed_url(payload.get("feedUrl"))
    if not feed_url:
        return None
    try:
        episode_count = max(0, int(payload.get("trackCount") or 0))
    except (TypeError, ValueError):
        episode_count = 0
    return PodcastShow(
        title=_text(payload.get("collectionName")) or _text(payload.get("trackName")) or feed_url,
        feed_url=feed_url,
        author=_text(payload.get("artistName")),
        website=_text(payload.get("collectionViewUrl")),
        artwork_url=_text(payload.get("artworkUrl600")) or _text(payload.get("artworkUrl100")),
        genre=_text(payload.get("primaryGenreName")),
        episode_count=episode_count,
        collection_id=_text(payload.get("collectionId")),
    )


def episode_from_directory(payload):
    """Um episódio da busca de episódios da Apple; ``None`` sem o arquivo do episódio."""
    if not isinstance(payload, dict):
        return None
    enclosure_url = _text(payload.get("episodeUrl"))
    content_type = _text(payload.get("episodeContentType")).lower()
    extension = _text(payload.get("episodeFileExtension")).lower()
    mime_type = f"{content_type}/{extension}" if content_type in ("audio", "video") and extension else ""
    try:
        duration_ms = max(0, int(payload.get("trackTimeMillis") or 0))
    except (TypeError, ValueError):
        duration_ms = 0
    return PodcastEpisode.from_dict(
        {
            "title": _text(payload.get("trackName")),
            "enclosure_url": enclosure_url,
            "feed_url": _text(payload.get("feedUrl")),
            "podcast_title": _text(payload.get("collectionName")),
            "guid": _text(payload.get("episodeGuid")),
            "published_epoch": parse_iso_date(payload.get("releaseDate")),
            "duration_ms": duration_ms,
            "mime_type": mime_type,
            "description": _text(payload.get("description")) or _text(payload.get("shortDescription")),
            "link": _text(payload.get("trackViewUrl")),
        }
    )


class PodcastDirectoryClient:
    def __init__(self, fetch_json=_fetch_json):
        self._fetch_json = fetch_json

    def _get(self, url, params=None):
        query = urllib.parse.urlencode({key: value for key, value in (params or {}).items() if value not in (None, "")})
        if query:
            url = f"{url}?{query}"
        try:
            return self._fetch_json(url)
        except (urllib.error.URLError, OSError, ValueError) as exc:
            _logger.debug("Podcast directory request failed: %s", exc)
            raise PodcastDirectoryError(str(exc)) from exc

    def _results(self, url, params=None):
        payload = self._get(url, params)
        results = payload.get("results") if isinstance(payload, dict) else None
        return [entry for entry in results if isinstance(entry, dict)] if isinstance(results, list) else []

    def search_shows(self, term, *, country_code="", limit=50):
        return self._results(
            SEARCH_URL,
            {
                "term": _text(term),
                "media": "podcast",
                "entity": "podcast",
                "country": _country(country_code),
                "limit": max(1, min(SEARCH_RESULT_LIMIT, int(limit))),
            },
        )

    def search_episodes(self, term, *, country_code="", limit=50):
        return self._results(
            SEARCH_URL,
            {
                "term": _text(term),
                "media": "podcast",
                "entity": "podcastEpisode",
                "country": _country(country_code),
                "limit": max(1, min(SEARCH_RESULT_LIMIT, int(limit))),
            },
        )

    def top_show_ids(self, *, country_code="", limit=TOP_CHART_LIMIT):
        url = TOP_CHART_URL.format(
            country=_country(country_code).lower(),
            limit=max(1, min(TOP_CHART_LIMIT, int(limit))),
        )
        payload = self._get(url)
        feed = payload.get("feed") if isinstance(payload, dict) else None
        results = feed.get("results") if isinstance(feed, dict) else None
        identifiers = []
        for entry in results if isinstance(results, list) else ():
            identifier = _text(entry.get("id")) if isinstance(entry, dict) else ""
            if identifier.isdigit() and identifier not in identifiers:
                identifiers.append(identifier)
        return identifiers

    def lookup(self, collection_ids, *, country_code=""):
        identifiers = [_text(identifier) for identifier in collection_ids if _text(identifier)]
        if not identifiers:
            return []
        return self._results(
            LOOKUP_URL,
            {"id": ",".join(identifiers), "entity": "podcast", "country": _country(country_code)},
        )
