"""Version and capability checks shared by SDK and host transports."""

from types import MappingProxyType

from ..constants import APP_VERSION
from .manifest import PluginPermission

API_VERSION = "3.0"
# A package can declare JavaScript without granting this Windows host a runtime.
WINDOWS_PLUGIN_HOST = MappingProxyType({
    "platform": "windows", "api_version": API_VERSION,
    "keytune_version": APP_VERSION, "runtimes": frozenset({"python"}),
})


class PermissionDeniedError(PermissionError):
    pass


METHOD_PERMISSIONS = MappingProxyType({
    "playback.state": PluginPermission.PLAYBACK_READ,
    "playback.control": PluginPermission.PLAYBACK_CONTROL,
    "library.search": PluginPermission.LIBRARY_READ,
    "library.playlists": PluginPermission.LIBRARY_READ,
    "library.active_playlist": PluginPermission.LIBRARY_READ,
    "library.add_to_playlist": PluginPermission.LIBRARY_WRITE,
    "youtube_music.account": PluginPermission.YOUTUBE_MUSIC_READ,
    "youtube_music.search": PluginPermission.YOUTUBE_MUSIC_READ,
    "youtube_music.playlists": PluginPermission.YOUTUBE_MUSIC_READ,
    "youtube_music.playlist": PluginPermission.YOUTUBE_MUSIC_READ,
    "youtube_music.rate": PluginPermission.YOUTUBE_MUSIC_WRITE,
    "youtube_music.create_playlist": PluginPermission.YOUTUBE_MUSIC_WRITE,
    "youtube_music.add_tracks": PluginPermission.YOUTUBE_MUSIC_WRITE,
    "media.resolve": frozenset({PluginPermission.YT_DLP}),
    "media.info": frozenset({PluginPermission.YT_DLP}),
    "media.download": frozenset({PluginPermission.YT_DLP, PluginPermission.FILESYSTEM_WRITE}),
    "media.analyze": PluginPermission.AUTODJ_ANALYZE,
    "notifications.show": PluginPermission.NOTIFICATIONS,
    "http.request": PluginPermission.NETWORK,
    "files.read_text": PluginPermission.FILESYSTEM_READ,
    "files.write_text": PluginPermission.FILESYSTEM_WRITE,
    "clipboard.read_text": PluginPermission.CLIPBOARD,
    "clipboard.write_text": PluginPermission.CLIPBOARD,
    "storage.get": PluginPermission.SETTINGS,
    "storage.set": PluginPermission.SETTINGS,
    "ui.register_menu": PluginPermission.UI_MENU,
})
ACCOUNT_METHODS = frozenset({"media.resolve", "media.info", "media.download", "media.analyze"})


def required_permissions(method, arguments=None):
    try:
        raw = METHOD_PERMISSIONS[method]
    except KeyError:
        raise NotImplementedError(f"Método de plugin desconhecido: {method}") from None
    required = raw if isinstance(raw, frozenset) else frozenset({raw})
    if method in ACCOUNT_METHODS and arguments and arguments.get("use_account_auth"):
        required |= {PluginPermission.YOUTUBE_MUSIC_READ}
    return required


def authorize(method, arguments, permissions):
    if not isinstance(arguments, dict):
        raise ValueError("Os argumentos da operação devem ser um objeto.")
    missing = required_permissions(method, arguments) - permissions
    if missing:
        names = ", ".join(sorted(permission.value for permission in missing))
        raise PermissionDeniedError(f"O plugin não recebeu: {names}.")
