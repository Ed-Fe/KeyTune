"""YouTube Music integration for the player frame.

The YouTube Music responsibilities used to live in a single oversized
``frames/youtube_music.py`` module (2000+ lines mixing dependency management,
background-task orchestration, library/search state, auth, search, playlist
editing, catalog browsing and tab lifecycle). They are now split into focused
mixins, one per concern, and recomposed here into
:class:`FrameYouTubeMusicMixin` so the public import surface
(``from player.frames.youtube_music import FrameYouTubeMusicMixin``) and the
``base.py`` composition stay unchanged.
"""

import wx

from player.youtube_music.dialog import YouTubeMusicJavascriptRuntimeDialog

from ._helpers import (
    find_all_available_javascript_runtimes,
    is_missing_javascript_runtime_error_message,
)
from .actions_menu import ActionsMenuMixin
from .audio_tracks import AudioTrackMixin
from .auth import AuthMixin
from .browse import BrowseMixin
from .browser_login import BrowserLoginMixin
from .channel_actions import ChannelActionsMixin
from .chapters_transcript import ChaptersTranscriptMixin
from .comment_actions import CommentActionsMixin
from .comments import CommentsMixin
from .dependencies import DependencyMixin
from .details import DetailsMixin
from .lifecycle import LifecycleMixin
from .live_chat import LiveChatMixin
from .navigation import ResultsNavigationMixin
from .notifications import NotificationsMixin
from .playlists import PlaylistEditMixin
from .resume_hints import ResumeHintsMixin
from .search import SearchMixin
from .shorts import ShortsMixin
from .state import LibraryStateMixin
from .tasks import BackgroundTaskMixin
from .watch_later import WatchLaterMixin


class FrameYouTubeMusicMixin(
    DependencyMixin,
    BackgroundTaskMixin,
    LibraryStateMixin,
    AuthMixin,
    BrowserLoginMixin,
    SearchMixin,
    ResumeHintsMixin,
    ActionsMenuMixin,
    ResultsNavigationMixin,
    PlaylistEditMixin,
    BrowseMixin,
    CommentsMixin,
    CommentActionsMixin,
    ChannelActionsMixin,
    WatchLaterMixin,
    ShortsMixin,
    ChaptersTranscriptMixin,
    NotificationsMixin,
    LiveChatMixin,
    DetailsMixin,
    AudioTrackMixin,
    LifecycleMixin,
):
    """Aggregate YouTube Music mixin composed from focused sub-mixins."""


__all__ = [
    "FrameYouTubeMusicMixin",
    "YouTubeMusicJavascriptRuntimeDialog",
    "find_all_available_javascript_runtimes",
    "is_missing_javascript_runtime_error_message",
]
