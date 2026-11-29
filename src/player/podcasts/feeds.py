"""Leitura de um feed de podcast (RSS ou Atom) com o feedparser.

O feed é baixado aqui, com tempo limite e tamanho máximo, e só os bytes vão
para o feedparser: assim ele nunca segue sozinho para outro endereço e a
interface sabe dizer por que um feed não abriu.
"""

import calendar
import html
import io
import re
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from html.parser import HTMLParser

from ..constants import APP_TITLE, APP_VERSION
from ..log import get_logger
from .media import normalize_feed_url
from .models import PodcastEpisode, PodcastShow

_logger = get_logger(__name__)

_REQUEST_TIMEOUT_SECONDS = 20
# Feeds com milhares de episódios passam de 10 MB; mais do que isso não é um feed.
MAX_FEED_BYTES = 40 * 1024 * 1024
_USER_AGENT = f"{APP_TITLE}/{APP_VERSION} (https://github.com/Ed-Fe)"
_ACCEPT = "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, */*;q=0.5"


class PodcastFeedError(Exception):
    """O feed não abriu ou não é um feed de podcast."""


@dataclass
class PodcastFeed:
    show: PodcastShow
    episodes: list = field(default_factory=list)


class _TextExtractor(HTMLParser):
    _BREAK_TAGS = {"br", "p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.parts = []

    def handle_starttag(self, tag, attrs):
        if tag in self._BREAK_TAGS:
            self.parts.append("\n")

    def handle_endtag(self, tag):
        if tag in self._BREAK_TAGS:
            self.parts.append("\n")

    def handle_data(self, data):
        self.parts.append(data)


def html_to_text(value):
    """A descrição do episódio sem as marcas de HTML, em parágrafos."""
    text = str(value or "")
    if not text.strip():
        return ""
    if "<" in text:
        extractor = _TextExtractor()
        try:
            extractor.feed(text)
            extractor.close()
            text = "".join(extractor.parts)
        except Exception:  # pragma: no cover - HTMLParser é tolerante, isto é só defensivo
            text = re.sub(r"<[^>]+>", " ", text)
    text = html.unescape(text).replace("\r", "")
    lines = [re.sub(r"[ \t ]+", " ", line).strip() for line in text.split("\n")]
    paragraphs = []
    for line in lines:
        if line:
            paragraphs.append(line)
        elif paragraphs and paragraphs[-1]:
            paragraphs.append("")
    return "\n".join(paragraphs).strip()


def parse_duration(value):
    """``itunes:duration`` (``HH:MM:SS``, ``MM:SS`` ou segundos) em milissegundos."""
    text = str(value or "").strip()
    if not text:
        return 0
    parts = text.split(":")
    try:
        numbers = [float(part) for part in parts]
    except ValueError:
        return 0
    if len(numbers) > 3 or any(number < 0 for number in numbers):
        return 0
    seconds = 0.0
    for number in numbers:
        seconds = seconds * 60 + number
    return int(seconds * 1000)


def _text(value):
    return str(value or "").strip()


def _epoch(struct_time):
    if not struct_time:
        return 0
    try:
        return max(0, int(calendar.timegm(struct_time)))
    except (TypeError, ValueError, OverflowError):
        return 0


def _enclosure(entry):
    """``(endereço, tipo, tamanho)`` do arquivo do episódio; áudio ou vídeo vem antes de outros."""
    candidates = []
    for enclosure in entry.get("enclosures") or ():
        candidates.append(enclosure)
    for link in entry.get("links") or ():
        if _text(link.get("rel")) == "enclosure":
            candidates.append(link)
    best = None
    for candidate in candidates:
        url = _text(candidate.get("href")) or _text(candidate.get("url"))
        if not url.lower().startswith(("http://", "https://")):
            continue
        mime_type = _text(candidate.get("type")).lower()
        try:
            size = max(0, int(candidate.get("length") or 0))
        except (TypeError, ValueError):
            size = 0
        option = (url, mime_type, size)
        if mime_type.startswith(("audio/", "video/")):
            return option
        if best is None:
            best = option
    return best


def parse_feed(content, feed_url):
    """Lê os bytes de um feed; levanta :class:`PodcastFeedError` quando não é um podcast."""
    try:
        import feedparser
    except ImportError as exc:  # pragma: no cover - dependência obrigatória
        raise PodcastFeedError("feedparser") from exc

    normalized_feed_url = normalize_feed_url(feed_url)
    if isinstance(content, str):
        content = content.encode("utf-8")
    # Sempre um fluxo de bytes: com bytes soltos o feedparser tenta antes abrir
    # o conteúdo como caminho de arquivo, e um servidor poderia responder com um
    # caminho local ou de rede (\\servidor\pasta) para o KeyTune abrir.
    parsed = feedparser.parse(io.BytesIO(content))
    feed = parsed.get("feed") or {}
    entries = parsed.get("entries") or []
    if not feed and not entries:
        raise PodcastFeedError(str(parsed.get("bozo_exception") or ""))

    image = feed.get("image") or {}
    show = PodcastShow(
        title=_text(feed.get("title")) or normalized_feed_url,
        feed_url=normalized_feed_url,
        author=_text(feed.get("author")) or _text(feed.get("itunes_author")),
        description=html_to_text(feed.get("summary") or feed.get("subtitle")),
        website=_text(feed.get("link")),
        artwork_url=_text(image.get("href")) if isinstance(image, dict) else "",
        genre=_text((feed.get("tags") or [{}])[0].get("term")) if feed.get("tags") else "",
    )

    episodes = []
    seen = set()
    for entry in entries:
        enclosure = _enclosure(entry)
        if enclosure is None:
            continue
        enclosure_url, mime_type, size = enclosure
        episode = PodcastEpisode.from_dict(
            {
                "title": _text(entry.get("title")),
                "enclosure_url": enclosure_url,
                "feed_url": normalized_feed_url,
                "podcast_title": show.title,
                "guid": _text(entry.get("id")),
                "published_epoch": _epoch(entry.get("published_parsed") or entry.get("updated_parsed")),
                "duration_ms": parse_duration(entry.get("itunes_duration")),
                "mime_type": mime_type,
                "size_bytes": size,
                "description": html_to_text(entry.get("summary") or entry.get("description")),
                "link": _text(entry.get("link")),
            }
        )
        if episode is None or episode.key in seen:
            continue
        seen.add(episode.key)
        episodes.append(episode)

    if not episodes and not _text(feed.get("title")):
        raise PodcastFeedError(str(parsed.get("bozo_exception") or ""))

    # Do mais novo para o mais antigo, como os aplicativos de podcast mostram.
    episodes.sort(key=lambda episode: episode.published_epoch, reverse=True)
    show = PodcastShow.from_dict({**show.to_dict(), "episode_count": len(episodes)}) or show
    return PodcastFeed(show=show, episodes=episodes)


def _fetch_bytes(url):
    request = urllib.request.Request(url, headers={"Accept": _ACCEPT, "User-Agent": _USER_AGENT})
    with urllib.request.urlopen(request, timeout=_REQUEST_TIMEOUT_SECONDS) as response:
        content = response.read(MAX_FEED_BYTES + 1)
    if len(content) > MAX_FEED_BYTES:
        raise PodcastFeedError("feed too large")
    return content


class PodcastFeedReader:
    def __init__(self, fetch_bytes=_fetch_bytes):
        self._fetch_bytes = fetch_bytes

    def read(self, feed_url):
        normalized_feed_url = normalize_feed_url(feed_url)
        if not normalized_feed_url:
            raise PodcastFeedError("invalid feed address")
        try:
            content = self._fetch_bytes(normalized_feed_url)
        except PodcastFeedError:
            raise
        except (urllib.error.URLError, OSError, ValueError) as exc:
            _logger.debug("Podcast feed request failed: %s", exc)
            raise PodcastFeedError(str(exc)) from exc
        return parse_feed(content, normalized_feed_url)
