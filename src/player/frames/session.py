from ..constants import DEFAULT_VOLUME
from ..playlists import TAB_TYPE_FOLDER, PlaylistState
from ..i18n import _
from ..session import DEFAULT_MONITOR_VOLUME, load_session, save_session, session_monitor_volume
from ..announcements import ANNOUNCE_CONFIRMATIONS


class FrameSessionMixin:
    def _capture_tab_state(self, index=None):
        if index is None:
            index = self._get_active_playlist_index()
        # O player só diz a posição da playlist que é dona dele.
        if index != self._get_active_playlist_index():
            return
        state = self._get_playlist_state(index)
        if not state or not state.current_media_path or not self.player.get_media():
            return
        start_is_pending = getattr(self, "_active_player_start_is_pending", None)
        if callable(start_is_pending) and start_is_pending():
            # A playlist já aponta para a mídia nova, mas o player ainda tem a
            # anterior: a posição dela não pode virar o ponto de retomada da nova.
            return

        current_time = self.player.get_time()
        state.last_position_ms = max(0, current_time) if current_time is not None and current_time >= 0 else 0
        state.was_playing = bool(self.player.is_playing())

    def _capture_active_playlist_state(self):
        active_index = self._get_active_playlist_index()
        if active_index is None or active_index < 0:
            return

        self._capture_tab_state(active_index)

    def _restore_session(self):
        session_payload = load_session()
        if not session_payload:
            return False

        self.monitor_volume = session_monitor_volume(session_payload)
        playlist_payloads = session_payload.get("playlists")
        if not isinstance(playlist_payloads, list) or not playlist_payloads:
            return False

        restore_radio_recent = getattr(self, "_restore_youtube_music_radio_recent", None)
        if callable(restore_radio_recent):
            restore_radio_recent(session_payload.get("youtube_music_radio_recent_video_ids", []))

        self._reset_playlist_tabs()

        # Sessões antigas guardavam pastas como abas; hoje elas vivem no
        # explorador, então a última pasta aberta vira o ponto de partida dele.
        legacy_folder_path = None
        folder_tab_positions = []
        restored_states = []
        for position, payload in enumerate(playlist_payloads):
            if payload.get("tab_type") == TAB_TYPE_FOLDER:
                legacy_folder_path = payload.get("folder_current_path") or legacy_folder_path
                folder_tab_positions.append(position)
                continue
            state = PlaylistState.from_dict(payload)
            state.playback_gain_db = 0.0
            restored_states.append(state)

        restore_explorer_session = getattr(self, "_restore_explorer_session", None)
        if callable(restore_explorer_session):
            restore_explorer_session(session_payload.get("explorer"), fallback_folder=legacy_folder_path)
        if not restored_states:
            return False

        remember_restored_youtube_music_states = getattr(self, "_remember_restored_youtube_music_states", None)
        if callable(remember_restored_youtube_music_states):
            remember_restored_youtube_music_states(restored_states)

        self.playlists[0] = restored_states[0]
        self.notebook.SetPageText(0, restored_states[0].title)

        for state in restored_states[1:]:
            target_index = self._create_empty_playlist_tab(select=False)
            self.playlists[target_index] = state
            self.notebook.SetPageText(target_index, state.title)

        try:
            saved_volume = int(session_payload.get("volume", DEFAULT_VOLUME))
        except (TypeError, ValueError):
            saved_volume = DEFAULT_VOLUME

        # Um player herdado do player rápido já está tocando: vale o volume e a
        # velocidade dele, e nada aqui pode mexer no player.
        adopted = getattr(self, "_pending_adopted_playback", None)
        if adopted is not None:
            saved_volume = adopted.volume

        self.current_volume = max(0, min(100, saved_volume))
        if adopted is None:
            self._apply_current_volume()

        try:
            saved_playback_rate = float(session_payload.get("playback_rate", 1.0))
        except (TypeError, ValueError):
            saved_playback_rate = 1.0

        if adopted is not None:
            saved_playback_rate = adopted.playback_rate

        self.current_playback_rate = max(0.25, min(3.0, saved_playback_rate))
        if adopted is None:
            self._apply_current_playback_rate()

        try:
            saved_pitch_semitones = int(session_payload.get("pitch_semitones", 0))
        except (TypeError, ValueError):
            saved_pitch_semitones = 0

        self.current_pitch_semitones = max(-12, min(12, saved_pitch_semitones))
        if adopted is None:
            self._apply_equalizer_state_to_current_playback()

        if self.settings.remember_window_size:
            saved_window_size = session_payload.get("window_size")
            if (
                isinstance(saved_window_size, list)
                and len(saved_window_size) == 2
                and all(isinstance(value, int) for value in saved_window_size)
            ):
                self.SetSize(tuple(saved_window_size))

        selected_tab = session_payload.get("selected_tab", 0)
        if not isinstance(selected_tab, int):
            selected_tab = 0

        selected_tab -= sum(1 for position in folder_tab_positions if position < selected_tab)
        selected_tab = max(0, min(selected_tab, len(self.playlists) - 1))
        if adopted is None:
            # A aba que tocava volta a ser a dona do player, com a mídia dela.
            # Com um player herdado, a aba dele é aberta logo em seguida, e
            # carregar a da sessão seria tocar por cima do que já soa.
            if selected_tab != self._get_current_tab_index():
                self.notebook.ChangeSelection(selected_tab)
            self._activate_tab(selected_tab, announce=False)
            self._resume_playlist_tab(selected_tab, announce=False)

        current_state = self._get_playlist_state(selected_tab)
        refresh_autodj_ui = getattr(self, "_refresh_autodj_session_ui", None)
        if callable(refresh_autodj_ui):
            refresh_autodj_ui(current_state)
        if current_state and current_state.current_media_path:
            self._announce(
                _("Sessão restaurada com {count} abas. {title}.").format(count=len(self.playlists), title=current_state.title),
                ANNOUNCE_CONFIRMATIONS
            )
        else:
            self._announce(
                _("Sessão restaurada com {count} abas.").format(count=len(self.playlists)),
                ANNOUNCE_CONFIRMATIONS,
            )

        if hasattr(self, "_set_status_message"):
            self._set_status_message(
                _("Sessão anterior restaurada com {count} abas.").format(count=len(self.playlists))
            )

        return True

    def _save_session(self):
        active_playlist_index = self._get_active_playlist_index()
        self._capture_active_playlist_state()
        # A aba Fora da playlist toca sem ser a aba à vista: ao reabrir, volta a
        # playlist que o usuário estava vendo, não o arquivo avulso.
        active_state = self._get_tab_state(active_playlist_index) if active_playlist_index >= 0 else None
        if getattr(active_state, "standalone_tab", False) and hasattr(self, "notebook"):
            visible_index = self.notebook.GetSelection()
            if isinstance(self._get_tab_state(visible_index), PlaylistState):
                active_playlist_index = visible_index

        playlist_states = []
        selected_tab = 0
        for index, state in enumerate(self.playlists):
            if not isinstance(state, PlaylistState):
                continue

            if index == active_playlist_index:
                selected_tab = len(playlist_states)

            playlist_states.append(state.to_dict())

        payload = {
            "selected_tab": selected_tab,
            "volume": self.current_volume,
            "monitor_volume": getattr(self, "monitor_volume", DEFAULT_MONITOR_VOLUME),
            "playback_rate": self.current_playback_rate,
            "pitch_semitones": self.current_pitch_semitones,
            "playlists": playlist_states,
        }
        explorer_session_payload = getattr(self, "_explorer_session_payload", None)
        if callable(explorer_session_payload):
            payload["explorer"] = explorer_session_payload()
        radio_recent_for_session = getattr(self, "_youtube_music_radio_recent_for_session", None)
        if callable(radio_recent_for_session):
            payload["youtube_music_radio_recent_video_ids"] = radio_recent_for_session()

        if self.settings.remember_window_size:
            payload["window_size"] = list(self.GetSize())

        try:
            save_session(payload)
        except OSError:
            return
