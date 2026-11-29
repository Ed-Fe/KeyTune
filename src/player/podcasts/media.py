"""Como um episódio de podcast aparece numa playlist.

O item é o endereço do arquivo do episódio (o *enclosure* do feed) com um
fragmento que o marca como podcast: ``https://servidor/ep.mp3#keytune-podcast=<feed>``.
Como na rádio, a marca viaja com o item (sessão restaurada, playlist salva) e
some antes de o endereço chegar ao player. Ela leva uma chave curta do feed, só
para reconhecer de que podcast o episódio veio.
"""

import hashlib
import os
import urllib.parse

from ..constants import AUDIO_ONLY_EXTENSIONS

PODCAST_FRAGMENT_KEY = "keytune-podcast"
_PODCAST_FRAGMENT_PREFIX = f"#{PODCAST_FRAGMENT_KEY}="
_EPISODE_PREFIXES = ("http://", "https://")
_VIDEO_EXTENSIONS = {".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi"}


def is_web_url(value):
    return str(value or "").strip().lower().startswith(_EPISODE_PREFIXES)


def normalize_feed_url(feed_url):
    """O endereço do feed como fica guardado: sem espaços e com http(s).

    ``feed://`` e ``pcast://``, usados por alguns sites, viram ``https://``.
    """
    normalized_url = str(feed_url or "").strip()
    lowered_url = normalized_url.lower()
    for scheme in ("feed://", "pcast://", "itpc://", "podcast://"):
        if lowered_url.startswith(scheme):
            normalized_url = "https://" + normalized_url[len(scheme):]
            break
    if lowered_url.startswith("feed:http"):
        normalized_url = normalized_url[len("feed:"):]
    return normalized_url if is_web_url(normalized_url) else ""


def feed_key(feed_url):
    """Identidade do feed: o endereço sem caixa, sem barra final e sem o esquema."""
    normalized_url = normalize_feed_url(feed_url)
    if not normalized_url:
        return ""
    without_scheme = normalized_url.split("://", 1)[1]
    return without_scheme.rstrip("/").casefold()


def short_feed_key(feed_url):
    key = feed_key(feed_url)
    if not key:
        return ""
    return hashlib.sha1(key.encode("utf-8")).hexdigest()[:12]


def build_podcast_media_path(enclosure_url, feed_url=""):
    normalized_url = str(enclosure_url or "").strip().split("#", 1)[0]
    if not is_web_url(normalized_url):
        return ""
    return f"{normalized_url}{_PODCAST_FRAGMENT_PREFIX}{short_feed_key(feed_url)}"


def is_podcast_media(media_path):
    normalized_path = str(media_path or "").strip()
    return _PODCAST_FRAGMENT_PREFIX in normalized_path.lower() and is_web_url(normalized_path)


def podcast_enclosure_url(media_path):
    """O endereço que o player abre e que o download baixa: o item sem a marca."""
    return str(media_path or "").strip().split("#", 1)[0]


def podcast_feed_marker(media_path):
    normalized_path = str(media_path or "").strip()
    marker_position = normalized_path.lower().find(_PODCAST_FRAGMENT_PREFIX)
    if marker_position < 0:
        return ""
    return normalized_path[marker_position + len(_PODCAST_FRAGMENT_PREFIX):].strip()


def _url_extension(url):
    path = urllib.parse.urlparse(str(url or "").strip()).path
    return os.path.splitext(urllib.parse.unquote(path))[1].lower()


def is_podcast_audio(media_path, mime_type=""):
    """Se o episódio é só áudio. Sem como saber, vale áudio: é o que quase todo podcast é."""
    normalized_type = str(mime_type or "").strip().lower()
    if normalized_type.startswith("video/"):
        return False
    if normalized_type.startswith("audio/"):
        return True
    extension = _url_extension(podcast_enclosure_url(media_path))
    if extension in _VIDEO_EXTENSIONS:
        return False
    return extension in AUDIO_ONLY_EXTENSIONS or not extension
