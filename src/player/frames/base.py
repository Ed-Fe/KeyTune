from datetime import date

import wx

from .. import interface_sounds
from ..accessibility import ScreenReaderAnnouncer
from ..announcements import should_speak as should_speak_announcement
from ..constants import APP_TITLE, DEFAULT_WINDOW_SIZE
from ..easter_eggs import special_date_message
from ..log import setup_logging
from ..preferences import load_settings, save_settings
from ..session import DEFAULT_MONITOR_VOLUME
from .commands import FrameCommandMixin
from .convert import FrameConvertMixin
from .diagnostics import FrameDiagnosticsMixin
from .download import FrameDownloadMixin
from .autodj import FrameAutoDJMixin
from .autodj_playlist import FramePlaylistAutoDJMixin
from .equalizer import FrameEqualizerMixin
from .explorer import FrameExplorerMixin
from .fullscreen import FrameFullscreenMixin
from .global_hotkeys import FrameGlobalHotkeysMixin
from .item_search import FrameItemSearchMixin
from .keyboard import FrameKeyboardMixin
from .library import FrameLibraryMixin
from .lyrics_panel import LyricsPanel
from .playback import FramePlaybackMixin
from .plugins import FramePluginMixin
from .podcasts import FramePodcastsMixin
from .radio import FrameRadioMixin
from .recents import FrameRecentsMixin
from .save_copy import FrameSaveCopyMixin
from .session import FrameSessionMixin
from .sleep_timer import FrameSleepTimerMixin
from .tags import FrameTagEditorMixin
from .smart_library import FrameSmartLibraryMixin
from .smtc import FrameSmtcMixin
from .tray import FrameTrayMixin
from .ui import FrameUIMixin
from .update import FrameUpdateMixin
from .youtube_music import FrameYouTubeMusicMixin


class MediaPlayerFrame(
    FrameYouTubeMusicMixin,
    FrameRadioMixin,
    FramePodcastsMixin,
    FrameCommandMixin,
    FrameConvertMixin,
    FrameSaveCopyMixin,
    FrameTagEditorMixin,
    FrameDiagnosticsMixin,
    FrameDownloadMixin,
    FrameSessionMixin,
    FrameRecentsMixin,
    FrameEqualizerMixin,
    FrameExplorerMixin,
    FrameFullscreenMixin,
    FrameItemSearchMixin,
    FrameSmartLibraryMixin,
    FrameSleepTimerMixin,
    FrameLibraryMixin,
    FramePlaybackMixin,
    FrameAutoDJMixin,
    FramePlaylistAutoDJMixin,
    FramePluginMixin,
    FrameSmtcMixin,
    FrameKeyboardMixin,
    FrameGlobalHotkeysMixin,
    FrameTrayMixin,
    FrameUpdateMixin,
    FrameUIMixin,
    wx.Frame,
):
    def __init__(
        self,
        initial_paths=None,
        *,
        initial_paths_in_new_playlist=False,
        adopted_playback=None,
    ):
        super().__init__(None, title=APP_TITLE, size=DEFAULT_WINDOW_SIZE)

        self.settings = load_settings()
        setup_logging(self.settings.logging_enabled, self.settings.logging_level)
        self._initial_paths = list(initial_paths or [])
        # Vindo do player rápido com a mídia já encerrada: ela abre numa playlist nova.
        self._initial_paths_in_new_playlist = bool(initial_paths_in_new_playlist)
        # O MPV do player rápido, ainda tocando, para a mídia seguir sem corte.
        self._pending_adopted_playback = adopted_playback
        self._initialize_equalizer_support()
        self.current_volume = self.settings.default_volume
        self.monitor_volume = DEFAULT_MONITOR_VOLUME
        # The device observer can ask for a monitor before the session volume
        # is known. Keep the copy closed until that restore has run.
        self._monitor_volume_restored = False
        self.current_playback_rate = 1.0
        self.current_pitch_semitones = 0
        self.playlists = []
        self.active_playlist_index = None
        self.announcer = ScreenReaderAnnouncer()
        self._suppress_tab_change_event = False
        self._recent_menu_actions = {}
        self._recent_menu_ids = []
        self._plugin_submenus = {}
        self._startup_update_check_scheduled = False
        self._update_check_in_progress = False
        self._update_restart_pending = False
        self._app_restart_pending = False
        self._startup_initialization_started = False
        self._startup_ready = False
        self._suppress_next_auto_advance = False
        self._exit_requested = False
        self._hidden_in_tray = False
        self._item_search_query = ""
        self._initialize_sleep_timer_state()
        self._initialize_download_state()
        self._initialize_convert_state()
        self._initialize_save_copy_state()
        self._initialize_smart_library_state()

        self._build_menu_bar()
        self._build_ui()
        
        # Início da integração do painel de letras
        main_panel = self.notebook.GetParent()
        self.lyrics_panel = LyricsPanel(
            main_panel,
            position_provider=self._lyrics_playback_position_ms,
            length_provider=self._lyrics_media_length_ms,
            settings_provider=lambda: self.settings,
            on_settings_changed=self._save_settings,
        )
        self.lyrics_panel.Hide()
        
        # Inserindo o painel de letras no sizer principal, entre o notebook e os controles
        main_sizer = main_panel.GetSizer()
        main_sizer.Insert(1, self.lyrics_panel, 1, wx.EXPAND | wx.LEFT | wx.RIGHT, 4)
        
        self._bind_events()
        self._refresh_youtube_music_menu_state()

        self.Centre()
        self.Show()
        if self.settings.welcome_screen_completed:
            # Na primeira vez quem toca é o som da tela de boas-vindas.
            interface_sounds.play_for(self, interface_sounds.SOUND_APP_OPENED)
        try:
            greeting = special_date_message(date.today())
            if greeting:
                self._announce(greeting)
        except Exception:
            pass
        wx.CallAfter(self._finish_startup_initialization)

    def _finish_startup_initialization(self):
        if self._startup_initialization_started:
            return

        self._startup_initialization_started = True
        try:
            self._create_player_backend(adopted=self._pending_adopted_playback)
        except Exception as exc:
            self._handle_player_startup_failure(exc)
            return
        self._create_library_loader()
        self._create_smart_library_service()
        self._initialize_smtc_service()
        self._initialize_autodj_service()
        self._startup_ready = True
        self._apply_global_hotkeys()
        self._refresh_tray_icon()

        self._initialize_player_state()
        self._monitor_volume_restored = True
        self._adopt_pending_playback()
        self._refresh_monitor_output()
        # Plugins start only after session restore, so on_start can inspect the
        # playlists and active media that are actually visible to the user.
        self._initialize_plugin_service()
        self._open_initial_paths()
        self._flush_pending_external_enqueue()
        self._initialize_youtube_music_startup_state()
        self._open_keytube_on_startup_if_enabled()
        # As abas restauradas ao abrir não fazem som; as abertas daqui em diante, sim.
        self._tab_sounds_ready = True
        self._schedule_startup_update_check()
        wx.CallAfter(self._show_welcome_screen_if_first_run)

    def _announce(self, message, category=None):
        """Fala *message*. Com *category*, vale também a preferência dessa categoria de aviso."""
        if not self.settings.announcements_enabled:
            return
        if category is not None and not should_speak_announcement(
            self.settings, category, window_active=self._window_is_active_for_announcements()
        ):
            return
        self.announcer.speak(message, interrupt=bool(getattr(self.settings, "announcements_interrupt", False)))

    def _window_is_active_for_announcements(self):
        try:
            return bool(self.IsShown() and not self.IsIconized() and self.IsActive())
        except Exception:
            return False

    def _lyrics_playback_position_ms(self):
        """Position of the media playing now, for the synchronized lyrics."""
        player = getattr(self, "player", None)
        if player is None or player.get_media() is None:
            return None
        position_ms = player.get_time()
        if position_ms is None or position_ms < 0:
            return None
        return position_ms

    def _lyrics_media_length_ms(self):
        """Length of the media playing now; LRCLIB matches lyrics by duration."""
        player = getattr(self, "player", None)
        if player is None or player.get_media() is None:
            return None
        length_ms = player.get_length()
        if length_ms is None or length_ms <= 0:
            return None
        return length_ms

    def _save_settings(self):
        try:
            save_settings(self.settings)
        except OSError:
            return False
        return True

    def _open_initial_paths(self):
        if not self._initial_paths:
            return
        paths = self._initial_paths
        self._initial_paths = []
        if self._initial_paths_in_new_playlist:
            self._initial_paths_in_new_playlist = False
            self._open_media_paths(paths)
            return
        self._open_external_files(paths)

    def receive_external_files(self, paths):
        """Play files sent by another instance via IPC.

        Files opened from Explorer should not steal focus or pull the window to
        the front, so we only request gentle taskbar attention here.
        """
        if not paths:
            return

        if getattr(self, "_startup_ready", False):
            self._open_external_files(paths)
        else:
            self._initial_paths.extend(paths)

        if hasattr(self, "RequestUserAttention"):
            self.RequestUserAttention()

    def receive_external_enqueue(self, paths):
        """Append files from Explorer without playing, focusing, or switching tabs.

        Same result as paste/open without playing.  A launch that arrives before
        the window finishes starting is kept and applied once the playlists exist.
        """
        normalized = [str(path) for path in paths or [] if str(path or "").strip()]
        if not normalized:
            return
        if not getattr(self, "_startup_ready", False):
            pending = getattr(self, "_pending_enqueue_paths", [])
            self._pending_enqueue_paths = [*pending, *normalized]
            return
        self._enqueue_external_files(normalized)

    def _flush_pending_external_enqueue(self):
        pending = getattr(self, "_pending_enqueue_paths", None)
        if not pending:
            return
        self._pending_enqueue_paths = []
        self._enqueue_external_files(pending)

    def focus_from_relaunch(self):
        """Bring the existing window to front when the app is launched again.

        Used when KeyTune is started without a file (Start Menu, shortcut),
        where the user intent is to return to the running instance.
        """
        if self._hidden_in_tray:
            self._restore_from_tray()
            return
        if self.IsIconized():
            self.Iconize(False)
        self.Raise()
        self._focus_player_surface()
