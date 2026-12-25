"""Processo isolado de plugin do KeyTune (versão em Rust).

O programa grava este arquivo na pasta de dados e o inicia com `python -I`. Ele
repete o protocolo de `src/player/plugins/worker.py` da versão em Python: linhas
JSON em stdin/stdout, as mesmas mensagens e o mesmo SDK (`PluginAPI`), sem
depender do pacote `player`. Módulos mínimos de `player.*` são registrados só
para que plugins que importam `PluginAPI`, `PluginPermission` ou `_` funcionem.

O processo separado protege o player de falhas; não é uma sandbox de segurança.
"""

from __future__ import annotations

from collections import deque
from dataclasses import dataclass
from enum import Enum
import importlib
import json
import os
from pathlib import Path
import sys
import types
from typing import Any, Callable
import uuid

API_VERSION = "3.0"
MAX_RPC_LINE_CHARS = 4 * 1024 * 1024


class PluginPermission(str, Enum):
    PLAYBACK_READ = "playback.read"
    PLAYBACK_CONTROL = "playback.control"
    LIBRARY_READ = "library.read"
    LIBRARY_WRITE = "library.write"
    NETWORK = "network"
    FILESYSTEM_READ = "filesystem.read"
    FILESYSTEM_WRITE = "filesystem.write"
    CLIPBOARD = "clipboard"
    NOTIFICATIONS = "notifications"
    UI_MENU = "ui.menu"
    UI_TAB = "ui.tab"
    UI_VIEW = "ui.view"
    SETTINGS = "settings"
    YOUTUBE_MUSIC_READ = "youtube_music.read"
    YOUTUBE_MUSIC_WRITE = "youtube_music.write"
    YT_DLP = "yt_dlp"
    AUTODJ_ANALYZE = "autodj.analyze"
    MEDIA_SOURCE = "media.source"


class PermissionDeniedError(PermissionError):
    pass


P = PluginPermission
METHOD_PERMISSIONS = {
    "playback.state": frozenset({P.PLAYBACK_READ}),
    "playback.control": frozenset({P.PLAYBACK_CONTROL}),
    "library.search": frozenset({P.LIBRARY_READ}),
    "library.playlists": frozenset({P.LIBRARY_READ}),
    "library.active_playlist": frozenset({P.LIBRARY_READ}),
    "library.add_to_playlist": frozenset({P.LIBRARY_WRITE}),
    "youtube_music.account": frozenset({P.YOUTUBE_MUSIC_READ}),
    "youtube_music.search": frozenset({P.YOUTUBE_MUSIC_READ}),
    "youtube_music.playlists": frozenset({P.YOUTUBE_MUSIC_READ}),
    "youtube_music.playlist": frozenset({P.YOUTUBE_MUSIC_READ}),
    "youtube_music.rate": frozenset({P.YOUTUBE_MUSIC_WRITE}),
    "youtube_music.create_playlist": frozenset({P.YOUTUBE_MUSIC_WRITE}),
    "youtube_music.add_tracks": frozenset({P.YOUTUBE_MUSIC_WRITE}),
    "media.resolve": frozenset({P.YT_DLP}),
    "media.info": frozenset({P.YT_DLP}),
    "media.download": frozenset({P.YT_DLP, P.FILESYSTEM_WRITE}),
    "media.analyze": frozenset({P.AUTODJ_ANALYZE}),
    "notifications.show": frozenset({P.NOTIFICATIONS}),
    "http.request": frozenset({P.NETWORK}),
    "files.read_text": frozenset({P.FILESYSTEM_READ}),
    "files.write_text": frozenset({P.FILESYSTEM_WRITE}),
    "clipboard.read_text": frozenset({P.CLIPBOARD}),
    "clipboard.write_text": frozenset({P.CLIPBOARD}),
    "storage.get": frozenset({P.SETTINGS}),
    "storage.set": frozenset({P.SETTINGS}),
    "ui.register_menu": frozenset({P.UI_MENU}),
}
ACCOUNT_METHODS = frozenset({"media.resolve", "media.info", "media.download", "media.analyze"})


def required_permissions(method, arguments=None):
    try:
        required = METHOD_PERMISSIONS[method]
    except KeyError:
        raise NotImplementedError(f"Método de plugin desconhecido: {method}") from None
    if method in ACCOUNT_METHODS and arguments and arguments.get("use_account_auth"):
        required = required | {P.YOUTUBE_MUSIC_READ}
    return required


def authorize(method, arguments, permissions):
    if not isinstance(arguments, dict):
        raise ValueError("Os argumentos da operação devem ser um objeto.")
    missing = required_permissions(method, arguments) - permissions
    if missing:
        names = ", ".join(sorted(permission.value for permission in missing))
        raise PermissionDeniedError(f"O plugin não recebeu: {names}.")


@dataclass(frozen=True)
class PluginContext:
    plugin_id: str
    data_directory: Path
    permissions: frozenset


class _Module:
    def __init__(self, api):
        self._api = api

    def _invoke(self, method, arguments):
        authorize(method, arguments, self._api.context.permissions)
        return self._api._bridge.invoke(method, arguments)

    def _register(self, kind, permission, payload):
        if permission not in self._api.context.permissions:
            raise PermissionDeniedError(f"O plugin não recebeu: {permission.value}.")
        self._api._bridge.register_contribution(kind, payload)


class PlaybackAPI(_Module):
    def state(self):
        return self._invoke("playback.state", {})

    def control(self, action, **arguments):
        return self._invoke("playback.control", {"action": action, **arguments})


class LibraryAPI(_Module):
    def search(self, query, limit=50):
        return self._invoke("library.search", {"query": query, "limit": limit})

    def playlists(self):
        return self._invoke("library.playlists", {})

    def active_playlist(self):
        return self._invoke("library.active_playlist", {})

    def add_to_playlist(self, media_paths, *, playlist_index=None):
        return self._invoke(
            "library.add_to_playlist", {"media_paths": list(media_paths), "playlist_index": playlist_index}
        )


class YouTubeMusicAPI(_Module):
    def account(self):
        return self._invoke("youtube_music.account", {})

    def search(self, query, *, scope="music_songs"):
        return self._invoke("youtube_music.search", {"query": query, "scope": scope})

    def playlists(self, *, limit=100):
        return self._invoke("youtube_music.playlists", {"limit": limit})

    def playlist(self, playlist_id):
        return self._invoke("youtube_music.playlist", {"playlist_id": playlist_id})

    def rate(self, media_path, rating):
        return self._invoke("youtube_music.rate", {"media_path": media_path, "rating": rating})

    def create_playlist(self, title, *, description="", video_ids=()):
        return self._invoke(
            "youtube_music.create_playlist",
            {"title": title, "description": description, "video_ids": list(video_ids)},
        )

    def add_tracks(self, playlist_id, video_ids):
        return self._invoke("youtube_music.add_tracks", {"playlist_id": playlist_id, "video_ids": list(video_ids)})


class MediaAPI(_Module):
    def resolve(self, media_path, *, use_account_auth=False):
        return self._invoke("media.resolve", {"media_path": media_path, "use_account_auth": use_account_auth})

    def info(self, media_path, *, flat_playlist=False, playlist_limit=100, use_account_auth=False):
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
        media_path,
        destination_directory,
        *,
        format_selector="best[ext=mp4]/best",
        filename_template="%(title).200B [%(id)s].%(ext)s",
        playlist=False,
        playlist_limit=100,
        use_account_auth=False,
    ):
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

    def analyze(self, media_path, *, use_account_auth=False):
        return self._invoke("media.analyze", {"media_path": media_path, "use_account_auth": use_account_auth})


class NotificationsAPI(_Module):
    def show(self, message):
        self._invoke("notifications.show", {"message": message})


class HttpAPI(_Module):
    def request(self, url, *, method="GET", body=None):
        return self._invoke("http.request", {"url": url, "method": method, "body": body})


class FilesAPI(_Module):
    def read_text(self, path, *, encoding="utf-8", max_bytes=2 * 1024 * 1024):
        return self._invoke("files.read_text", {"path": path, "encoding": encoding, "max_bytes": max_bytes})

    def write_text(self, path, text, *, encoding="utf-8"):
        self._invoke("files.write_text", {"path": path, "text": text, "encoding": encoding})


class ClipboardAPI(_Module):
    def read_text(self):
        return self._invoke("clipboard.read_text", {})

    def write_text(self, text):
        self._invoke("clipboard.write_text", {"text": text})


class StorageAPI(_Module):
    @property
    def directory(self):
        return self._api.context.data_directory

    def get(self, key, default=None):
        return self._invoke("storage.get", {"key": key, "default": default})

    def set(self, key, value):
        self._invoke("storage.set", {"key": key, "value": value})


class UIAPI(_Module):
    def add_menu_action(self, identifier, label, callback, *, submenu=""):
        self._register(
            "menu", P.UI_MENU, {"id": identifier, "label": label, "submenu": submenu, "callback": callback}
        )

    def add_tab(self, identifier, label, factory):
        self._register("tab", P.UI_TAB, {"id": identifier, "label": label, "factory": factory})

    def add_view(self, identifier, label, factory):
        self._register("view", P.UI_VIEW, {"id": identifier, "label": label, "factory": factory})


class PluginAPI:
    version = API_VERSION

    def __init__(self, context, bridge):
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

    def available_methods(self):
        return tuple(
            sorted(
                method
                for method in METHOD_PERMISSIONS
                if required_permissions(method).issubset(self.context.permissions)
            )
        )


def read_protocol_message(stream):
    line = stream.readline(MAX_RPC_LINE_CHARS + 1)
    if not line:
        raise EOFError("O canal do host foi encerrado.")
    if len(line.rstrip("\r\n")) > MAX_RPC_LINE_CHARS or (len(line) > MAX_RPC_LINE_CHARS and not line.endswith("\n")):
        raise ValueError("A mensagem do host excede o limite de 4 MB.")
    return json.loads(line)


class WorkerBridge:
    """Transporte do mesmo SDK que o host em processo usa."""

    _ERROR_TYPES = {
        "PermissionError": PermissionError,
        "PermissionDeniedError": PermissionDeniedError,
        "FileNotFoundError": FileNotFoundError,
        "TimeoutError": TimeoutError,
        "ValueError": ValueError,
        "NotImplementedError": NotImplementedError,
    }

    def __init__(self, protocol_output):
        self._menu_callbacks = {}
        self._pending_events = deque()
        self._protocol_output = protocol_output

    def invoke(self, method, arguments):
        request_id = uuid.uuid4().hex
        encoded = json.dumps({"type": "request", "id": request_id, "method": method, "arguments": arguments})
        if len(encoded) > MAX_RPC_LINE_CHARS:
            raise ValueError("A chamada excede o limite de 4 MB.")
        self._protocol_output.write(encoded + "\n")
        self._protocol_output.flush()
        while True:
            response = read_protocol_message(sys.stdin)
            if response.get("type") == "response" and response.get("id") == request_id:
                if response.get("error"):
                    error_type = self._ERROR_TYPES.get(response.get("error_type"), RuntimeError)
                    raise error_type(response["error"])
                return response.get("result")
            if response.get("type") == "event":
                if len(self._pending_events) >= 32:
                    raise RuntimeError("Eventos demais aguardando resposta do host.")
                self._pending_events.append(response)

    def next_message(self):
        return self._pending_events.popleft() if self._pending_events else read_protocol_message(sys.stdin)

    def register_contribution(self, kind, contribution):
        if kind != "menu":
            raise NotImplementedError("Abas e telas wxPython só existem no KeyTune em Python, em processo.")
        payload = dict(contribution)
        callback = payload.pop("callback", None)
        if callback is not None and not callable(callback):
            raise ValueError("Callback de menu inválido.")
        self.invoke("ui.register_menu", payload)
        if callback is not None:
            self._menu_callbacks[str(payload["id"])] = callback


def install_compatibility_modules():
    """Registra `player.*` mínimo para plugins que importam o SDK ou `_`."""

    def module(name, **members):
        item = types.ModuleType(name)
        item.__dict__.update(members)
        sys.modules[name] = item
        return item

    player = module("player")
    player.__path__ = []
    plugins = module(
        "player.plugins",
        API_VERSION=API_VERSION,
        PluginAPI=PluginAPI,
        PluginContext=PluginContext,
        PluginPermission=PluginPermission,
    )
    plugins.__path__ = []
    module("player.i18n", _=lambda text: text, gettext=lambda text: text, ngettext=lambda one, many, n: one if n == 1 else many)
    module("player.plugins.api", PluginAPI=PluginAPI, PluginContext=PluginContext, PermissionDeniedError=PermissionDeniedError)
    module("player.plugins.manifest", PluginPermission=PluginPermission)
    module(
        "player.plugins.contract",
        API_VERSION=API_VERSION,
        METHOD_PERMISSIONS=METHOD_PERMISSIONS,
        PermissionDeniedError=PermissionDeniedError,
        authorize=authorize,
        required_permissions=required_permissions,
    )
    player.plugins = plugins


def main():
    for stream in (sys.stdin, sys.stdout, sys.stderr):
        reconfigure = getattr(stream, "reconfigure", None)
        if reconfigure:
            reconfigure(encoding="utf-8", errors="replace")
    protocol_output = sys.stdout
    sys.stdout = sys.stderr
    first = read_protocol_message(sys.stdin)
    context = first["context"]
    sys.path.insert(0, context["plugin_path"])
    data_directory = Path(context["data_directory"])
    data_directory.mkdir(parents=True, exist_ok=True)
    os.chdir(data_directory)
    sys.dont_write_bytecode = True
    install_compatibility_modules()
    module_name, object_name = context["entrypoint"].split(":", 1)
    bridge = WorkerBridge(protocol_output)
    api = PluginAPI(
        PluginContext(
            context["plugin_id"],
            data_directory,
            frozenset(PluginPermission(item) for item in context["permissions"]),
        ),
        bridge,
    )
    instance = getattr(importlib.import_module(module_name), object_name)(api)
    if hasattr(instance, "on_start"):
        instance.on_start()
    protocol_output.write(json.dumps({"type": "ready"}) + "\n")
    protocol_output.flush()
    while True:
        try:
            message = bridge.next_message()
        except EOFError:
            break
        if message.get("type") == "event":
            event = message["event"]
            payload = message.get("payload", {})
            callback = bridge._menu_callbacks.get(str(payload.get("id", ""))) if event == "ui.action" else None
            if callback:
                callback()
            elif hasattr(instance, "on_event"):
                instance.on_event(event, payload)
    if hasattr(instance, "on_stop"):
        instance.on_stop()


if __name__ == "__main__":
    main()
