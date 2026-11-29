"""AutoDJ settings that one playlist can keep for itself.

Each field left as ``None`` follows Preferences, so a playlist only stores what
the user changed in it. Playlists saved before this existed carry nothing and
keep following Preferences.
"""

from __future__ import annotations

from dataclasses import dataclass, fields

from ..constants import (
    AUTODJ_BEAT_COUNTS,
    AUTODJ_PROFILES,
    DEFAULT_AUTODJ_BEATS,
    DEFAULT_AUTODJ_PROFILE,
    MAX_CROSSFADE_SECONDS,
)
from ..i18n import _, ngettext


# Comment line written in a saved M3U; other players skip lines that start with "#".
M3U_AUTODJ_DIRECTIVE = "#KEYTUNE-AUTODJ:"

_M3U_KEYS = {
    "enabled": "enabled",
    "profile": "profile",
    "beats": "beats",
    "sounds": "transition_sounds",
    "crossfade": "crossfade_seconds",
}


def autodj_profile_label(profile):
    labels = {
        "smooth": _("Suave"),
        "party": _("Festa"),
        "electronic": _("Eletrônica"),
    }
    return labels.get(profile, labels[DEFAULT_AUTODJ_PROFILE])


def _optional_bool(value):
    if value is None or isinstance(value, bool):
        return value
    if isinstance(value, (int, float)):
        return bool(value)
    normalized = str(value).strip().lower()
    if normalized in {"1", "true", "on", "yes", "sim"}:
        return True
    if normalized in {"0", "false", "off", "no", "nao", "não"}:
        return False
    return None


def _optional_profile(value):
    if value is None:
        return None
    normalized = str(value).strip().lower()
    return normalized if normalized in AUTODJ_PROFILES else None


def _optional_beats(value):
    if value is None or isinstance(value, bool):
        return None
    try:
        beats = int(value)
    except (TypeError, ValueError):
        return None
    return beats if beats in AUTODJ_BEAT_COUNTS else None


def _optional_crossfade(value):
    if value is None or isinstance(value, bool):
        return None
    try:
        seconds = int(value)
    except (TypeError, ValueError):
        return None
    return max(0, min(MAX_CROSSFADE_SECONDS, seconds))


@dataclass
class PlaylistAutoDJSettings:
    """What a playlist changed from Preferences; ``None`` means "follow Preferences"."""

    enabled: bool | None = None
    profile: str | None = None
    beats: int | None = None
    transition_sounds: bool | None = None
    crossfade_seconds: int | None = None

    def __post_init__(self):
        self.enabled = _optional_bool(self.enabled)
        self.profile = _optional_profile(self.profile)
        self.beats = _optional_beats(self.beats)
        self.transition_sounds = _optional_bool(self.transition_sounds)
        self.crossfade_seconds = _optional_crossfade(self.crossfade_seconds)

    @property
    def follows_preferences(self):
        return all(getattr(self, field.name) is None for field in fields(self))

    def copy(self):
        return PlaylistAutoDJSettings(**self.to_dict())

    def to_dict(self):
        return {
            field.name: getattr(self, field.name)
            for field in fields(self)
            if getattr(self, field.name) is not None
        }

    @classmethod
    def from_dict(cls, data):
        if not isinstance(data, dict):
            return cls()
        return cls(**{field.name: data.get(field.name) for field in fields(cls)})

    def to_m3u_directive(self):
        """The comment line that keeps these settings in a saved M3U, or ``""``."""
        parts = []
        for key, attribute in _M3U_KEYS.items():
            value = getattr(self, attribute)
            if value is None:
                continue
            if isinstance(value, bool):
                value = "on" if value else "off"
            parts.append(f"{key}={value}")
        return f"{M3U_AUTODJ_DIRECTIVE}{';'.join(parts)}" if parts else ""

    @classmethod
    def from_m3u_directive(cls, line):
        """Read the directive written by :meth:`to_m3u_directive`; anything unknown is ignored."""
        text = str(line or "").strip()
        if not text.upper().startswith(M3U_AUTODJ_DIRECTIVE):
            return None
        values = {}
        for part in text[len(M3U_AUTODJ_DIRECTIVE):].split(";"):
            key, separator, value = part.partition("=")
            attribute = _M3U_KEYS.get(key.strip().lower())
            if separator and attribute:
                values[attribute] = value.strip()
        return cls(**values)


@dataclass(frozen=True)
class EffectiveAutoDJSettings:
    """The AutoDJ values that apply to one playlist, with Preferences filling the gaps."""

    enabled: bool
    profile: str
    beats: int
    transition_sounds: bool
    crossfade_seconds: int
    own: bool


def resolve_autodj_settings(app_settings, playlist_settings=None):
    """Combine *app_settings* (Preferences) with what the playlist set for itself."""
    own = playlist_settings if isinstance(playlist_settings, PlaylistAutoDJSettings) else PlaylistAutoDJSettings()

    def pick(own_value, preference, fallback):
        if own_value is not None:
            return own_value
        return getattr(app_settings, preference, fallback)

    profile = _optional_profile(pick(own.profile, "autodj_profile", DEFAULT_AUTODJ_PROFILE)) or DEFAULT_AUTODJ_PROFILE
    beats = _optional_beats(pick(own.beats, "autodj_beats", DEFAULT_AUTODJ_BEATS)) or DEFAULT_AUTODJ_BEATS
    crossfade = _optional_crossfade(pick(own.crossfade_seconds, "crossfade_seconds", 0)) or 0
    return EffectiveAutoDJSettings(
        enabled=bool(pick(own.enabled, "autodj_enabled", False)),
        profile=profile,
        beats=beats,
        transition_sounds=bool(pick(own.transition_sounds, "autodj_transition_sounds_enabled", False)),
        crossfade_seconds=crossfade,
        own=not own.follows_preferences,
    )


def describe_playlist_autodj(effective):
    """Short sentence with what a playlist with its own settings uses."""
    if effective.enabled:
        sentence = _("AutoDJ desta playlist: ligado, perfil {profile}, {beats} batidas.").format(
            profile=autodj_profile_label(effective.profile),
            beats=effective.beats,
        )
    else:
        sentence = _("AutoDJ desta playlist: desligado.")
    if effective.crossfade_seconds:
        sentence += " " + ngettext(
            "Crossfade de {seconds} segundo.",
            "Crossfade de {seconds} segundos.",
            effective.crossfade_seconds,
        ).format(seconds=effective.crossfade_seconds)
    return sentence



PLAYLIST_AUTODJ_FIELDS = ("enabled", "profile", "beats", "transition_sounds", "crossfade_seconds")


def _crossfade_label(seconds):
    if not seconds:
        return _("Desligado")
    return ngettext("{seconds} segundo", "{seconds} segundos", seconds).format(seconds=seconds)


def _beats_label(beats):
    return _("{count} batidas").format(count=beats)


def playlist_autodj_choices(app_settings):
    """``{field: [(value, label), ...]}`` for the playlist AutoDJ form.

    The first option of each field is ``None`` ("follow Preferences") and its
    label says what Preferences uses right now.
    """
    preferences = resolve_autodj_settings(app_settings)

    def follow(current):
        return (None, _("Seguir as preferências: {value}").format(value=current))

    return {
        "enabled": [
            follow(_("ligado") if preferences.enabled else _("desligado")),
            (True, _("Ligado")),
            (False, _("Desligado")),
        ],
        "profile": [follow(autodj_profile_label(preferences.profile))]
        + [(profile, autodj_profile_label(profile)) for profile in AUTODJ_PROFILES],
        "beats": [follow(_beats_label(preferences.beats))] + [(beats, _beats_label(beats)) for beats in AUTODJ_BEAT_COUNTS],
        "transition_sounds": [
            follow(_("ligados") if preferences.transition_sounds else _("desligados")),
            (True, _("Ligados")),
            (False, _("Desligados")),
        ],
        "crossfade_seconds": [
            follow(_crossfade_label(preferences.crossfade_seconds) if preferences.crossfade_seconds else _("desligado"))
        ]
        + [(seconds, _crossfade_label(seconds)) for seconds in range(0, MAX_CROSSFADE_SECONDS + 1)],
    }
