"""KeyTune 3 plugin SDK, independent of the transport running the plugin."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Protocol

from .contract import API_VERSION, METHOD_PERMISSIONS, PermissionDeniedError, authorize, required_permissions
from .manifest import PluginPermission


class HostBridge(Protocol):
    def invoke(self, method: str, arguments: dict[str, Any]) -> Any: ...
    def register_contribution(self, kind: str, contribution: dict[str, Any]) -> None: ...


@dataclass(frozen=True)
class PluginContext:
    plugin_id: str
    data_directory: Path
    permissions: frozenset[PluginPermission]


class _Module:
    def __init__(self, api: PluginAPI):
        self._api = api

    def _invoke(self, method: str, arguments: dict[str, Any]) -> Any:
        authorize(method, arguments, self._api.context.permissions)
        return self._api._bridge.invoke(method, arguments)

    def _register(self, kind: str, permission: PluginPermission, payload: dict[str, Any]) -> None:
        if permission not in self._api.context.permissions:
            raise PermissionDeniedError(f"O plugin não recebeu: {permission.value}.")
        self._api._bridge.register_contribution(kind, payload)


class PlaybackAPI(_Module):
    def state(self) -> dict[str, Any]:
        return self._invoke("playback.state", {})

    def control(self, action: str, **arguments: Any) -> Any:
        return self._invoke("playback.control", {"action": action, **arguments})


class LibraryAPI(_Module):
    def search(self, query: str, limit: int = 50) -> list[dict[str, Any]]:
        return self._invoke("library.search", {"query": query, "limit": limit})

    def playlists(self) -> list[dict[str, Any]]:
        """Return every currently loaded playlist/folder tab and its items."""
        return self._invoke("library.playlists", {})

    def active_playlist(self) -> dict[str, Any] | None:
        return self._invoke("library.active_playlist", {})

    def add_to_playlist(self, media_paths: list[str], *, playlist_index: int | None = None) -> int:
        return self._invoke(
            "library.add_to_playlist",
            {"media_paths": list(media_paths), "playlist_index": playlist_index},
        )


class YouTubeMusicAPI(_Module):
    def account(self) -> dict[str, Any]:
        return self._invoke("youtube_music.account", {})

    def search(self, query: str, *, scope: str = "music_songs") -> list[dict[str, Any]]:
        return self._invoke("youtube_music.search", {"query": query, "scope": scope})

    def playlists(self, *, limit: int = 100) -> list[dict[str, Any]]:
        return self._invoke("youtube_music.playlists", {"limit": limit})

    def playlist(self, playlist_id: str) -> dict[str, Any]:
        return self._invoke("youtube_music.playlist", {"playlist_id": playlist_id})

    def rate(self, media_path: str, rating: str) -> bool:
        return self._invoke("youtube_music.rate", {"media_path": media_path, "rating": rating})

    def create_playlist(self, title: str, *, description: str = "", video_ids=()) -> str:
        return self._invoke(
            "youtube_music.create_playlist",
            {"title": title, "description": description, "video_ids": list(video_ids)},
        )

    def add_tracks(self, playlist_id: str, video_ids) -> Any:
        return self._invoke(
            "youtube_music.add_tracks", {"playlist_id": playlist_id, "video_ids": list(video_ids)}
        )


class MediaAPI(_Module):
    def resolve(self, media_path: str, *, use_account_auth: bool = False) -> dict[str, Any]:
        """Resolve a playable URL through KeyTune's configured yt-dlp runtime."""
        return self._invoke(
            "media.resolve", {"media_path": media_path, "use_account_auth": use_account_auth}
        )

    def info(
        self,
        media_path: str,
        *,
        flat_playlist: bool = False,
        playlist_limit: int = 100,
        use_account_auth: bool = False,
    ) -> dict[str, Any] | list[dict[str, Any]]:
        """Extract metadata with KeyTune's managed yt-dlp executable."""
        return self._invoke(
            "media.info",
            {
                "media_path": media_path,
                "flat_playlist": flat_playlist,
                "playlist_limit": playlist_limit,
                "use_account_auth": use_account_auth,
            },
        )

    def download(
        self,
        media_path: str,
        destination_directory: str,
        *,
        format_selector: str = "best[ext=mp4]/best",
        filename_template: str = "%(title).200B [%(id)s].%(ext)s",
        playlist: bool = False,
        playlist_limit: int = 100,
        use_account_auth: bool = False,
    ) -> list[str]:
        """Download media with yt-dlp after explicit filesystem consent."""
        return self._invoke(
            "media.download",
            {
                "media_path": media_path,
                "destination_directory": destination_directory,
                "format_selector": format_selector,
                "filename_template": filename_template,
                "playlist": playlist,
                "playlist_limit": playlist_limit,
                "use_account_auth": use_account_auth,
            },
        )

    def analyze(self, media_path: str, *, use_account_auth: bool = False) -> dict[str, Any]:
        """Analyze a local or remote track through the shared AutoDJ cache."""
        return self._invoke(
            "media.analyze", {"media_path": media_path, "use_account_auth": use_account_auth}
        )


class NotificationsAPI(_Module):
    def show(self, message: str) -> None:
        self._invoke("notifications.show", {"message": message})


class HttpAPI(_Module):
    def request(self, url: str, *, method: str = "GET", body: str | None = None) -> dict[str, Any]:
        return self._invoke("http.request", {"url": url, "method": method, "body": body})


class FilesAPI(_Module):
    def read_text(self, path: str, *, encoding: str = "utf-8", max_bytes: int = 2 * 1024 * 1024) -> str:
        """Read a text file through the permission-checked host."""
        return self._invoke(
            "files.read_text", {"path": path, "encoding": encoding, "max_bytes": max_bytes}
        )

    def write_text(self, path: str, text: str, *, encoding: str = "utf-8") -> None:
        """Write a reasonably sized text file through the host."""
        self._invoke(
            "files.write_text", {"path": path, "text": text, "encoding": encoding}
        )


class ClipboardAPI(_Module):
    def read_text(self) -> str:
        return self._invoke("clipboard.read_text", {})

    def write_text(self, text: str) -> None:
        self._invoke("clipboard.write_text", {"text": text})


class StorageAPI(_Module):
    @property
    def directory(self) -> Path:
        """Private plugin directory for trusted Windows Python plugins."""
        return self._api.context.data_directory

    def get(self, key: str, default: Any = None) -> Any:
        return self._invoke("storage.get", {"key": key, "default": default})

    def set(self, key: str, value: Any) -> None:
        self._invoke("storage.set", {"key": key, "value": value})


class UIAPI(_Module):
    def add_menu_action(self, identifier: str, label: str, callback: Callable[[], None], *, submenu: str = "") -> None:
        self._register("menu", PluginPermission.UI_MENU, {"id": identifier, "label": label, "submenu": submenu, "callback": callback})

    def add_tab(self, identifier: str, label: str, factory: Callable[[Any], Any]) -> None:
        self._register("tab", PluginPermission.UI_TAB, {"id": identifier, "label": label, "factory": factory})

    def add_view(self, identifier: str, label: str, factory: Callable[[Any], Any]) -> None:
        self._register("view", PluginPermission.UI_VIEW, {"id": identifier, "label": label, "factory": factory})


class PluginAPI:
    """Versioned API composed of modules with typed methods and permission checks."""

    version = API_VERSION

    def __init__(self, context: PluginContext, bridge: HostBridge):
        self.context = context
        self._bridge = bridge
        self.playback = PlaybackAPI(self)
        self.library = LibraryAPI(self)
        self.youtube_music = YouTubeMusicAPI(self)
        self.media = MediaAPI(self)
        self.notifications = NotificationsAPI(self)
        self.http = HttpAPI(self)
        self.files = FilesAPI(self)
        self.clipboard = ClipboardAPI(self)
        self.storage = StorageAPI(self)
        self.ui = UIAPI(self)

    def available_methods(self) -> tuple[str, ...]:
        """Permission-granted RPC operations implemented by this host."""
        return tuple(sorted(
            method for method in METHOD_PERMISSIONS
            if required_permissions(method).issubset(self.context.permissions)
        ))
