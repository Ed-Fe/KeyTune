"""Podcasts, episódios e os itens de pasta da aba de podcasts."""

import time
from dataclasses import dataclass, field

from ..i18n import _, ngettext
from .media import build_podcast_media_path, feed_key, is_podcast_audio, normalize_feed_url


PODCASTS_SCREEN_ID = "podcasts"
PODCAST_RESULTS_PAGE_SIZE = 50


def _text(value):
    return str(value or "").strip()


def _number(value):
    try:
        return max(0, int(value or 0))
    except (TypeError, ValueError):
        return 0


def format_duration(duration_ms):
    """``1:02:03`` ou ``12:05``; vazio quando a duração não é conhecida."""
    total_seconds = _number(duration_ms) // 1000
    if total_seconds <= 0:
        return ""
    hours, remainder = divmod(total_seconds, 3600)
    minutes, seconds = divmod(remainder, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{seconds:02d}"
    return f"{minutes}:{seconds:02d}"


def format_date(epoch):
    """A data de publicação como dia/mês/ano, no fuso do computador."""
    normalized_epoch = _number(epoch)
    if normalized_epoch <= 0:
        return ""
    try:
        return time.strftime("%d/%m/%Y", time.localtime(normalized_epoch))
    except (OverflowError, OSError, ValueError):
        return ""


@dataclass(frozen=True)
class PodcastShow:
    """Um podcast: o feed e o que o diretório ou o próprio feed dizem dele."""

    title: str
    feed_url: str
    author: str = ""
    description: str = ""
    website: str = ""
    artwork_url: str = ""
    genre: str = ""
    episode_count: int = 0
    # Identificador no diretório da Apple, quando o podcast veio de lá.
    collection_id: str = ""

    result_type = "show"
    can_browse = True
    opens_on_enter = True

    @classmethod
    def from_dict(cls, payload):
        if not isinstance(payload, dict):
            return None
        feed_url = normalize_feed_url(payload.get("feed_url"))
        if not feed_url:
            return None
        return cls(
            title=_text(payload.get("title")) or feed_url,
            feed_url=feed_url,
            author=_text(payload.get("author")),
            description=_text(payload.get("description")),
            website=_text(payload.get("website")),
            artwork_url=_text(payload.get("artwork_url")),
            genre=_text(payload.get("genre")),
            episode_count=_number(payload.get("episode_count")),
            collection_id=_text(payload.get("collection_id")),
        )

    def to_dict(self):
        return {
            "title": self.title,
            "feed_url": self.feed_url,
            "author": self.author,
            "description": self.description,
            "website": self.website,
            "artwork_url": self.artwork_url,
            "genre": self.genre,
            "episode_count": self.episode_count,
            "collection_id": self.collection_id,
        }

    def merged_with(self, other):
        """Junta o que se sabe do podcast: o que *other* traz preenchido ganha."""
        if other is None:
            return self
        values = self.to_dict()
        for name, value in other.to_dict().items():
            if not value:
                continue
            # Um feed sem <title> usa o próprio endereço como nome; esse nome
            # provisório não apaga um nome de verdade vindo do OPML ou do diretório.
            if name == "title" and values.get("title") and value == other.feed_url:
                continue
            values[name] = value
        return PodcastShow.from_dict(values) or self

    @property
    def key(self):
        return feed_key(self.feed_url)

    @property
    def stable_id(self):
        return f"show:{self.key}"

    @property
    def choice_label(self):
        parts = [self.title, self.author, self.genre]
        if self.episode_count:
            parts.append(
                ngettext("{count} episódio", "{count} episódios", self.episode_count).format(count=self.episode_count)
            )
        return " — ".join(part for part in parts if part)


@dataclass(frozen=True)
class PodcastEpisode:
    title: str
    enclosure_url: str
    feed_url: str = ""
    podcast_title: str = ""
    guid: str = ""
    published_epoch: int = 0
    duration_ms: int = 0
    mime_type: str = ""
    size_bytes: int = 0
    description: str = ""
    link: str = ""

    result_type = "episode"
    can_browse = False
    opens_on_enter = False

    @classmethod
    def from_dict(cls, payload):
        if not isinstance(payload, dict):
            return None
        enclosure_url = _text(payload.get("enclosure_url"))
        if not build_podcast_media_path(enclosure_url):
            return None
        return cls(
            title=_text(payload.get("title")) or enclosure_url,
            enclosure_url=enclosure_url,
            feed_url=normalize_feed_url(payload.get("feed_url")),
            podcast_title=_text(payload.get("podcast_title")),
            guid=_text(payload.get("guid")),
            published_epoch=_number(payload.get("published_epoch")),
            duration_ms=_number(payload.get("duration_ms")),
            mime_type=_text(payload.get("mime_type")),
            size_bytes=_number(payload.get("size_bytes")),
            description=_text(payload.get("description")),
            link=_text(payload.get("link")),
        )

    def to_dict(self):
        return {
            "title": self.title,
            "enclosure_url": self.enclosure_url,
            "feed_url": self.feed_url,
            "podcast_title": self.podcast_title,
            "guid": self.guid,
            "published_epoch": self.published_epoch,
            "duration_ms": self.duration_ms,
            "mime_type": self.mime_type,
            "size_bytes": self.size_bytes,
            "description": self.description,
            "link": self.link,
        }

    @property
    def media_path(self):
        return build_podcast_media_path(self.enclosure_url, self.feed_url)

    @property
    def key(self):
        return self.media_path.casefold()

    @property
    def stable_id(self):
        return f"episode:{self.key}"

    @property
    def is_audio(self):
        return is_podcast_audio(self.media_path, self.mime_type)

    @property
    def playlist_label(self):
        """O nome na playlist: o episódio e, quando se sabe, de que podcast ele é."""
        if self.podcast_title and self.podcast_title.casefold() not in self.title.casefold():
            return _("{episode} — {podcast}").format(episode=self.title, podcast=self.podcast_title)
        return self.title

    @property
    def choice_label(self):
        return self.describe(with_podcast=False)

    @property
    def choice_label_with_podcast(self):
        return self.describe(with_podcast=True)

    def describe(self, *, with_podcast=False):
        parts = [self.title]
        if with_podcast and self.podcast_title:
            parts.append(self.podcast_title)
        parts.extend([format_date(self.published_epoch), format_duration(self.duration_ms)])
        if not self.is_audio:
            parts.append(_("vídeo"))
        return " — ".join(part for part in parts if part)


@dataclass(frozen=True)
class PodcastFolderItem:
    """Um item que não toca: Enter ou Seta para a direita mostram o que há dentro."""

    kind: str
    title: str
    detail_text: str = ""
    payload: object = None

    result_type = "folder"
    can_browse = True
    opens_on_enter = True

    @property
    def stable_id(self):
        return f"folder:{self.kind}:{self.title}"

    @property
    def choice_label(self):
        if self.detail_text:
            return f"{self.title} — {self.detail_text}"
        return self.title


@dataclass
class PodcastResultPage:
    results: list = field(default_factory=list)
    has_more: bool = False
