"""Narrow host contract for a consented installed Windows portable view."""

from ..constants import APP_VERSION
from .manifest import PluginPermission


def playback_view_snapshot(frame):
    """Read only public-facing metadata, never the media path or player object."""
    player = getattr(frame, "player", None)
    state = frame._get_active_playlist_state()
    if player is None or not getattr(state, "current_media_path", None):
        return None
    labels = getattr(player, "get_public_playback_labels", lambda: ("", ""))()
    return {"title": labels[0], "artist": labels[1], "playing": bool(player.is_playing())}


def render_installed_view(runtime, store, package, input_data, *, playback_allowed, stopped):
    """Revalidate the exact approved archive every time before entering isolation."""
    from .portable_archive import source_for_view, supports_portable_view

    manifest, source = source_for_view(store, package.manifest.id, package.sha256, APP_VERSION)
    if not supports_portable_view(manifest) or manifest != package.manifest:
        raise ValueError("Installed plugin no longer matches its approved view")
    playback = input_data["playback"]
    if not playback_allowed or PluginPermission.PLAYBACK_READ not in manifest.permissions:
        playback = None
    if stopped.is_set():
        return None
    return runtime.render(source, {**input_data, "playback": playback})
