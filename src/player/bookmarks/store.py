"""Os marcadores de cada mídia, gravados num arquivo JSON na pasta de dados.

Um marcador é uma posição dentro de uma faixa, com um nome opcional. Eles ficam
presos à mídia: ao arquivo local, pelo caminho, ou ao link. Os links do YouTube
usam o id do vídeo, então ``youtu.be/ID``, ``watch?v=ID`` e o mesmo vídeo no
YouTube Music dão nos mesmos marcadores.

O arquivo fica à parte do banco da biblioteca inteligente de propósito: os
marcadores valem mesmo com a biblioteca desligada ou sem o SQLite, e uma falha
de um lado não leva o outro junto. Nada aqui depende do wx.
"""

from __future__ import annotations

import json
import os
import re
import tempfile
import time
import uuid
from dataclasses import dataclass
from urllib.parse import parse_qs, urlparse

from ..i18n import _
from ..log import get_logger
from ..position_text import format_position


_logger = get_logger(__name__)

BOOKMARKS_FILE_NAME = "bookmarks.json"
_FORMAT_VERSION = 1

# Um marcador novo a menos disto de um que já existe é o mesmo marcador.
DUPLICATE_WINDOW_MS = 1000

# "Próximo marcador" ignora o que está logo à frente, para não ficar parado nele.
_NEXT_BOOKMARK_MARGIN_MS = 500
# "Marcador anterior" pula o que acabou de tocar, senão a tecla repetida não sai do lugar.
_PREVIOUS_BOOKMARK_MARGIN_MS = 1500

_MAX_NAME_LENGTH = 200

_YOUTUBE_HOSTS = (
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
    "youtu.be",
)
_VIDEO_ID_PATTERN = re.compile(r"^[A-Za-z0-9_-]{11}$")


@dataclass(frozen=True)
class Bookmark:
    bookmark_id: str
    position_ms: int
    name: str = ""
    created_epoch: int = 0

    def to_dict(self):
        return {
            "id": self.bookmark_id,
            "position_ms": self.position_ms,
            "name": self.name,
            "created_epoch": self.created_epoch,
        }

    @classmethod
    def from_dict(cls, data):
        if not isinstance(data, dict):
            return None
        bookmark_id = str(data.get("id") or "").strip()
        try:
            position_ms = max(0, int(data.get("position_ms")))
        except (TypeError, ValueError):
            return None
        if not bookmark_id:
            return None
        try:
            created_epoch = int(data.get("created_epoch") or 0)
        except (TypeError, ValueError):
            created_epoch = 0
        return cls(bookmark_id, position_ms, clean_bookmark_name(data.get("name")), created_epoch)


def clean_bookmark_name(name):
    return " ".join(str(name or "").split())[:_MAX_NAME_LENGTH]


def _youtube_video_id(parsed):
    host = (parsed.hostname or "").lower()
    if host not in _YOUTUBE_HOSTS:
        return ""
    if host == "youtu.be":
        candidate = parsed.path.strip("/").split("/", 1)[0]
    else:
        candidate = (parse_qs(parsed.query).get("v") or [""])[0]
        if not candidate:
            segments = [segment for segment in parsed.path.split("/") if segment]
            if len(segments) >= 2 and segments[0] in ("shorts", "embed", "live", "v"):
                candidate = segments[1]
    candidate = str(candidate or "").strip()
    return candidate if _VIDEO_ID_PATTERN.match(candidate) else ""


def bookmark_media_key(media_path):
    """A chave que liga os marcadores à mídia; ``""`` quando não há mídia."""
    media_path = str(media_path or "").strip()
    if not media_path:
        return ""
    if "://" in media_path:
        parsed = urlparse(media_path)
        video_id = _youtube_video_id(parsed)
        if video_id:
            return f"youtube:{video_id}"
        return media_path
    return os.path.normcase(os.path.abspath(os.path.normpath(media_path)))


def sort_bookmarks(bookmarks):
    return sorted(bookmarks, key=lambda bookmark: (bookmark.position_ms, bookmark.created_epoch, bookmark.bookmark_id))


def bookmark_display_name(bookmarks, bookmark):
    """O nome do marcador, ou "Marcador N" (pela ordem na faixa) quando ele não tem nome."""
    if bookmark.name:
        return bookmark.name
    ordered = sort_bookmarks(bookmarks)
    for index, candidate in enumerate(ordered):
        if candidate.bookmark_id == bookmark.bookmark_id:
            return _("Marcador {number}").format(number=index + 1)
    return _("Marcador")


def bookmark_list_label(bookmarks, bookmark):
    return _("{name}, {position}").format(
        name=bookmark_display_name(bookmarks, bookmark),
        position=format_position(bookmark.position_ms),
    )


def bookmark_near(bookmarks, position_ms, window_ms=DUPLICATE_WINDOW_MS):
    """O marcador a menos de *window_ms* de *position_ms*, se houver."""
    for bookmark in sort_bookmarks(bookmarks):
        if abs(bookmark.position_ms - int(position_ms)) < window_ms:
            return bookmark
    return None


def next_bookmark(bookmarks, position_ms):
    position_ms = max(0, int(position_ms or 0)) + _NEXT_BOOKMARK_MARGIN_MS
    for bookmark in sort_bookmarks(bookmarks):
        if bookmark.position_ms > position_ms:
            return bookmark
    return None


def previous_bookmark(bookmarks, position_ms):
    position_ms = max(0, int(position_ms or 0)) - _PREVIOUS_BOOKMARK_MARGIN_MS
    found = None
    for bookmark in sort_bookmarks(bookmarks):
        if bookmark.position_ms < position_ms:
            found = bookmark
        else:
            break
    return found


class BookmarkStore:
    """Lê e grava ``bookmarks.json``. Usado só pela thread da interface.

    Um arquivo estragado (JSON inválido) é guardado ao lado, como
    ``bookmarks.damaged.json``, e a lista recomeça vazia. Um arquivo que existe
    mas não pôde ser lido (permissão, disco) nunca é sobrescrito nesta sessão:
    os marcadores novos ficam só na memória.
    """

    def __init__(self, file_path=None):
        self._file_path = file_path
        self._media = None
        self._read_failed = False

    @property
    def file_path(self):
        if self._file_path is None:
            from ..session import get_app_storage_dir

            self._file_path = os.path.join(get_app_storage_dir(), BOOKMARKS_FILE_NAME)
        return self._file_path

    def _load(self):
        if self._media is not None:
            return self._media
        media = {}
        try:
            with open(self.file_path, "r", encoding="utf-8") as handle:
                payload = json.load(handle)
        except FileNotFoundError:
            payload = {}
        except ValueError as exc:
            _logger.error("Damaged bookmarks file %s: %s", self.file_path, exc)
            self._set_aside_damaged_file()
            payload = {}
        except OSError as exc:
            _logger.error("Could not read bookmarks from %s: %s", self.file_path, exc)
            self._read_failed = True
            payload = {}
        raw_media = payload.get("media") if isinstance(payload, dict) else None
        for key, entry in (raw_media or {}).items():
            if not isinstance(entry, dict):
                continue
            bookmarks = [
                bookmark
                for bookmark in (Bookmark.from_dict(item) for item in entry.get("bookmarks") or ())
                if bookmark is not None
            ]
            if bookmarks:
                media[str(key)] = {
                    "path": str(entry.get("path") or ""),
                    "label": str(entry.get("label") or ""),
                    "bookmarks": sort_bookmarks(bookmarks),
                }
        self._media = media
        return media

    def _set_aside_damaged_file(self):
        root, extension = os.path.splitext(self.file_path)
        try:
            os.replace(self.file_path, f"{root}.damaged{extension or '.json'}")
        except OSError as exc:
            _logger.error("Could not set the damaged bookmarks file aside: %s", exc)
            self._read_failed = True

    def _save(self):
        if self._read_failed:
            return False
        payload = {
            "version": _FORMAT_VERSION,
            "media": {
                key: {
                    "path": entry["path"],
                    "label": entry["label"],
                    "bookmarks": [bookmark.to_dict() for bookmark in entry["bookmarks"]],
                }
                for key, entry in sorted(self._load().items())
                if entry["bookmarks"]
            },
        }
        directory = os.path.dirname(self.file_path) or "."
        try:
            os.makedirs(directory, exist_ok=True)
            # Grava num arquivo ao lado e troca: um corte de energia não deixa o arquivo pela metade.
            handle, temporary_path = tempfile.mkstemp(prefix="bookmarks-", suffix=".tmp", dir=directory)
            try:
                with os.fdopen(handle, "w", encoding="utf-8") as stream:
                    json.dump(payload, stream, ensure_ascii=False, indent=2)
                os.replace(temporary_path, self.file_path)
            except Exception:
                try:
                    os.remove(temporary_path)
                except OSError:
                    pass
                raise
        except OSError as exc:
            _logger.error("Could not save bookmarks to %s: %s", self.file_path, exc)
            return False
        return True

    def bookmarks_for(self, media_path):
        key = bookmark_media_key(media_path)
        entry = self._load().get(key) if key else None
        return list(entry["bookmarks"]) if entry else []

    def add(self, media_path, position_ms, *, name="", label=""):
        """Cria um marcador; devolve ``(marcador, gravou)``. ``None`` sem mídia."""
        key = bookmark_media_key(media_path)
        if not key:
            return None, False
        media = self._load()
        entry = media.setdefault(key, {"path": str(media_path), "label": "", "bookmarks": []})
        entry["path"] = str(media_path)
        if label:
            entry["label"] = str(label)
        bookmark = Bookmark(
            bookmark_id=uuid.uuid4().hex[:12],
            position_ms=max(0, int(position_ms)),
            name=clean_bookmark_name(name),
            created_epoch=int(time.time()),
        )
        entry["bookmarks"] = sort_bookmarks([*entry["bookmarks"], bookmark])
        return bookmark, self._save()

    def rename(self, media_path, bookmark_id, name):
        """Troca o nome; nome vazio volta ao "Marcador N". Devolve o marcador novo ou ``None``."""
        entry = self._load().get(bookmark_media_key(media_path))
        if not entry:
            return None
        renamed = None
        bookmarks = []
        for bookmark in entry["bookmarks"]:
            if bookmark.bookmark_id == bookmark_id:
                renamed = Bookmark(bookmark.bookmark_id, bookmark.position_ms, clean_bookmark_name(name), bookmark.created_epoch)
                bookmarks.append(renamed)
            else:
                bookmarks.append(bookmark)
        if renamed is None:
            return None
        entry["bookmarks"] = sort_bookmarks(bookmarks)
        self._save()
        return renamed

    def remove(self, media_path, bookmark_id):
        """Apaga o marcador; ``True`` se ele existia."""
        key = bookmark_media_key(media_path)
        media = self._load()
        entry = media.get(key)
        if not entry:
            return False
        remaining = [bookmark for bookmark in entry["bookmarks"] if bookmark.bookmark_id != bookmark_id]
        if len(remaining) == len(entry["bookmarks"]):
            return False
        if remaining:
            entry["bookmarks"] = remaining
        else:
            media.pop(key, None)
        self._save()
        return True
