from pathlib import Path
import queue
import sys
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.constants import REPEAT_ALL
from player.frames.playback.backend import PlayerBackendMixin
from player.frames.playback.engine import PlaybackEngineMixin
from player.frames.playback.crossfade import CrossfadeMixin
from player.frames.playback.controls import PlaybackControlsMixin
from player.frames.library_tabs.playback_control import MAX_CONSECUTIVE_AUTO_SKIPS, PlaylistPlaybackMixin
from player.playlists import PlaylistState


class PlaybackRaceTests(unittest.TestCase):
    def test_stale_completion_preserves_new_load_in_same_slot(self):
        frame = PlaybackEngineMixin()
        frame._playback_request_serial = 2
        frame._pending_playback_request_serial = 2
        frame._active_player_key = "primary"
        frame._player_playback_request_serials = {"primary": 2}
        frame._stop_player = Mock()
        frame._finish_media_start({"serial": 1, "player_key": "primary"}, True, "")
        frame._stop_player.assert_not_called()
        self.assertEqual(frame._pending_playback_request_serial, 2)

    def test_cancelled_load_is_stopped_when_slot_still_belongs_to_it(self):
        frame = PlaybackEngineMixin()
        frame._playback_request_serial = 2
        frame._active_player_key = "primary"
        frame._player_playback_request_serials = {"primary": 1}
        frame._stop_player = Mock()
        frame._finish_media_start({"serial": 1, "player_key": "primary"}, True, "")
        frame._stop_player.assert_called_once_with("primary", unload=True)

    def test_request_cancelled_during_resolution_never_touches_backend(self):
        frame = PlaybackEngineMixin()
        frame._playback_request_serial = 1
        frame._active_player_key = "primary"
        frame._playback_queue = queue.Queue()
        frame._playback_queue.put({"kind": "play", "serial": 1, "media_path": "old.mp3"})
        frame._managed_player = Mock()

        def resolve(_path):
            frame._playback_request_serial = 2
            frame._playback_queue.put({"kind": "shutdown"})
            return "old.mp3", {}, "", ""

        frame._resolve_media_for_playback_details = resolve
        frame._playback_worker_loop()
        frame._managed_player.assert_not_called()

    def test_delayed_pause_does_not_pause_new_media(self):
        class Frame(PlaybackControlsMixin, CrossfadeMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "b.mp3"])
        frame._get_playlist_state = lambda *_args: state
        frame._get_active_playlist_state = lambda: state
        player = Mock()
        player.get_media.return_value = object()
        player.is_playing.return_value = True
        frame.player = player
        frame._managed_player = lambda _key: player
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._playback_request_serial = 1
        frame.current_volume = 70
        frame._apply_volume_to_player = Mock()
        callbacks = []
        done = threading.Event()

        def call_after(callback):
            callbacks.append(callback)
            done.set()

        with patch("player.frames.playback.crossfade.wx.CallAfter", side_effect=call_after):
            frame._toggle_play_pause()
            self.assertTrue(done.wait(3))
        state.select_index(1)
        frame._playback_request_serial = 2
        player.get_media.return_value = object()
        callbacks[0]()
        player.pause.assert_not_called()

    def test_pause_during_preload_restores_queue_and_current_track(self):
        class Frame(PlaylistPlaybackMixin, PlaybackControlsMixin, CrossfadeMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="AutoDJ")
        state.set_items(["a.mp3", "b.mp3", "c.mp3"])
        state.autodj_session = True
        state.custom_queue = ["b.mp3", "c.mp3"]
        frame._get_playlist_state = lambda *_args: state
        frame._get_active_playlist_state = lambda: state
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame.player = Mock()
        frame.player.get_time.return_value = 19000
        frame.player.get_length.return_value = 20000
        frame._prepared_autodj_transition = lambda _s: None
        frame._crossfade_duration_ms = lambda: 2000
        frame._can_crossfade_to_media = lambda *a, **k: True
        frame._describe_playlist_position = lambda _s: ""

        def start(**_kwargs):
            frame._crossfade_state = {
                "phase": "pending", "media_path": state.current_media_path,
                "incoming_key": "secondary", "outgoing_key": "primary", "tab_index": 0,
            }

        frame._play_media = start
        for name in ("_stop_player", "_next_playback_request_serial", "_restore_autodj_mix_filters",
                     "_stop_crossfade_timer", "_apply_current_volume", "_apply_current_playback_rate",
                     "_update_title", "_refresh_playlist_browser", "_perform_short_fade_out"):
            setattr(frame, name, Mock())
        self.assertTrue(frame._maybe_start_automatic_crossfade())
        self.assertEqual(state.current_media_path, "b.mp3")
        frame._toggle_play_pause()
        self.assertEqual(state.current_media_path, "a.mp3")
        self.assertEqual(state.custom_queue, ["b.mp3", "c.mp3"])
        self.assertEqual(state.autodj_history, [])
        self.assertEqual(state.move_in_playback_order(1), "b.mp3")

    def test_slow_resolution_does_not_block_newer_request_from_playing(self):
        frame = PlaybackEngineMixin()
        frame._playback_request_serial = 0
        frame._pending_playback_request_serial = None
        frame._playback_backend_lock = threading.Lock()
        frame._playback_queue = queue.Queue()
        frame._active_player_key = "primary"
        frame._player_loaded_media_paths = {"primary": None}
        frame._video_output_enabled = lambda: False
        frame._bind_player_to_window = lambda **_kw: None
        frame._video_output_handle = lambda _idx: None
        frame.current_volume = 80

        played_paths = []
        player = Mock()
        player.get_media.return_value = None
        player.play.side_effect = lambda **_kw: played_paths.append(last_media_path[0])
        last_media_path = [None]

        def make_media(path, http_headers=None):
            last_media_path[0] = path
            return SimpleNamespace(path=path, http_headers=http_headers)

        instance = SimpleNamespace(media_new=make_media)
        frame._managed_player = lambda _key=None: player
        frame._instance_for_player = lambda _key=None: instance
        frame._set_player_loaded_media_path = lambda k, p: frame._player_loaded_media_paths.__setitem__(k, p)
        frame._player_loaded_media_path = lambda k="primary": frame._player_loaded_media_paths.get(k)

        frame._player_showed_live_video = lambda _key: False
        frame._playback_media_options = lambda _path, headers: {"http_headers": headers}

        slow_entered = threading.Event()
        release_slow = threading.Event()
        fast_finished = threading.Event()

        def resolve(media_path):
            if media_path == "slow.mp3":
                slow_entered.set()
                release_slow.wait(timeout=3)
            return media_path, {}, "", ""

        frame._resolve_media_for_playback_details = resolve
        worker = threading.Thread(target=frame._playback_worker_loop, daemon=True)
        worker.start()

        with patch("player.frames.playback.engine.wx.CallAfter", side_effect=lambda fn, *a: fast_finished.set() if a[0]["media_path"] == "fast.mp3" else None):
            frame._queue_media_start("slow.mp3", tab_index=0)
            self.assertTrue(slow_entered.wait(timeout=2))
            frame._queue_media_start("fast.mp3", tab_index=0)
            self.assertTrue(fast_finished.wait(timeout=2))

        self.assertEqual(played_paths, ["fast.mp3"])
        release_slow.set()
        frame._playback_queue.put({"kind": "shutdown"})
        worker.join(timeout=2)

    def test_failed_navigation_skips_to_next_valid_or_rolls_back(self):
        class Frame(PlaylistPlaybackMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "b_broken.mp3", "c.mp3"])
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._pending_playback_request_serial = 1
        frame._crossfade_state = None
        frame._player_loaded_media_paths = {"primary": "a.mp3"}
        frame._player_loaded_media_path = lambda k=None: frame._player_loaded_media_paths.get(k or "primary")
        frame._set_player_loaded_media_path = lambda k, p: frame._player_loaded_media_paths.__setitem__(k, p)
        frame._media_paths_match = lambda p1, p2: p1 == p2
        frame._media_label = lambda p: p
        frame._block_sensitive_action_during_youtube_music = lambda _k, **_kw: False
        frame._cancel_crossfade_transition = lambda **_kw: None
        frame._youtube_music_media_is_disliked = lambda _p: False
        frame.player = Mock()
        frame.player.get_media.return_value = object()
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        for name in ("_announce", "_set_status_message", "_update_title", "_update_time_bar", "_refresh_playlist_browser", "_stop_player"):
            setattr(frame, name, Mock())

        started = []
        frame._queue_media_start = lambda media_path, **kw: started.append((media_path, kw))

        # Navega de a.mp3 -> b_broken.mp3
        frame._play_adjacent_item(1)
        self.assertEqual(state.current_media_path, "b_broken.mp3")
        req = {"serial": 1, "tab_index": 0, "media_path": "b_broken.mp3", "player_key": "primary", "auto_skip_direction": 1, "revert_snapshot": started[0][1]["revert_snapshot"]}
        frame._finish_media_start(req, False, "erro")
        # Pulou automaticamente para c.mp3 preservando o snapshot de a.mp3.
        self.assertEqual(state.current_media_path, "c.mp3")
        self.assertEqual(started[-1][0], "c.mp3")

        # Se c.mp3 também falhar e a.mp3 ainda estiver carregada no player, faz rollback para a.mp3.
        frame._player_loaded_media_paths["primary"] = "a.mp3"
        req2 = {"serial": 1, "tab_index": 0, "media_path": "c.mp3", "player_key": "primary", "auto_skip_direction": 1, "revert_snapshot": started[-1][1]["revert_snapshot"]}
        frame._finish_media_start(req2, False, "erro")
        self.assertEqual(state.current_media_path, "a.mp3")

    def test_play_adjacent_item_uses_selected_states_tab_index(self):
        class Frame(PlaylistPlaybackMixin):
            pass

        frame = Frame()
        state_tab_1 = PlaylistState(title="Tab1")
        state_tab_1.set_items(["a.mp3", "b.mp3"])
        frame._get_playlist_state = lambda _idx=None: state_tab_1
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda s: 1 if s is state_tab_1 else -1
        frame._get_active_playlist_index = lambda: 0  # Divergente propositalmente
        frame._block_sensitive_action_during_youtube_music = lambda _k, **_kw: False
        frame.player = Mock()
        frame.player.get_media.return_value = None
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        called_indices = []
        frame._play_media = lambda **kw: called_indices.append(kw["index"])

        frame._play_adjacent_item(1)
        self.assertEqual(called_indices, [1])

    def test_play_media_defers_title_and_browser_updates_until_player_starts(self):
        class Frame(PlaylistPlaybackMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "b.mp3"])
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._pending_playback_request_serial = 1
        frame._crossfade_state = None
        frame._youtube_music_media_is_disliked = lambda _p: False
        frame._cancel_crossfade_transition = lambda **_kw: None
        frame._media_label = lambda p: p
        frame._describe_playlist_position = lambda s: s.current_media_path or ""
        frame._set_active_player = Mock()
        frame._apply_equalizer_state = Mock()
        frame._prepare_youtube_music_history_tracking = Mock()
        frame._prepare_smart_library_tracking = Mock()
        frame._apply_current_volume = Mock()
        frame._apply_current_playback_rate = Mock()
        frame._prefetch_upcoming_media_stream = Mock()
        frame._apply_media_display_metadata = Mock()
        frame._emit_plugin_event = Mock()
        frame._refresh_lyrics_for_active_media = Mock()
        frame._queue_remote_media_metadata_resolution = Mock()
        frame._update_title = Mock()
        frame._update_time_bar = Mock()
        frame._refresh_playlist_browser = Mock()
        frame._announce = Mock()
        frame._set_status_message = Mock()
        queued = []
        frame._queue_media_start = lambda media_path, **kw: queued.append({"serial": 1, "tab_index": kw["tab_index"], "media_path": media_path, "player_key": "primary", "announce_message": kw.get("announce_message")})

        state.select_index(1)
        frame._play_media(index=0)
        frame._update_title.assert_not_called()
        frame._update_time_bar.assert_not_called()
        frame._refresh_playlist_browser.assert_not_called()

        frame._finish_media_start(queued[0], True, "")
        frame._update_title.assert_called_once()
        frame._update_time_bar.assert_called_once()
        frame._refresh_playlist_browser.assert_called_once()

    def test_rapid_double_skip_preserves_original_loaded_track_revert_snapshot(self):
        class Frame(PlaylistPlaybackMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "b_slow.mp3", "c_broken.mp3"])
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._pending_playback_request_serial = 1
        frame._crossfade_state = None
        frame._player_loaded_media_paths = {"primary": "a.mp3"}
        frame._player_loaded_media_path = lambda k=None: frame._player_loaded_media_paths.get(k or "primary")
        frame._set_player_loaded_media_path = lambda k, p: frame._player_loaded_media_paths.__setitem__(k, p)
        frame._media_paths_match = lambda p1, p2: p1 == p2
        frame._media_label = lambda p: p
        frame._block_sensitive_action_during_youtube_music = lambda _k, **_kw: False
        frame._cancel_crossfade_transition = lambda **_kw: None
        frame._youtube_music_media_is_disliked = lambda _p: False
        frame.player = Mock()
        frame.player.get_media.return_value = object()
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        for name in ("_announce", "_set_status_message", "_update_title", "_update_time_bar", "_refresh_playlist_browser", "_stop_player"):
            setattr(frame, name, Mock())

        started = []
        frame._queue_media_start = lambda media_path, **kw: started.append((media_path, kw))

        # Pula rápido a.mp3 -> b_slow.mp3 -> c_broken.mp3 antes de b_slow carregar no player.
        frame._play_adjacent_item(1)
        frame._play_adjacent_item(1)
        self.assertEqual(state.current_media_path, "c_broken.mp3")
        self.assertEqual(started[-1][1]["revert_snapshot"]["current_media_path"], "a.mp3")

        # Falha em c_broken sem avançar (limite atingido ou sem direção): restaura a.mp3.
        req = {
            "serial": 1,
            "tab_index": 0,
            "media_path": "c_broken.mp3",
            "player_key": "primary",
            "auto_skip_direction": 0,
            "revert_snapshot": started[-1][1]["revert_snapshot"],
        }
        frame._finish_media_start(req, False, "erro")
        self.assertEqual(state.current_media_path, "a.mp3")

    def test_jump_to_playlist_boundary_uses_selected_tab_and_preserves_rollback(self):
        class Frame(PlaylistPlaybackMixin):
            pass

        frame = Frame()
        state_tab_1 = PlaylistState(title="Tab1")
        state_tab_1.set_items(["a.mp3", "b.mp3", "c.mp3"])
        frame._get_playlist_state = lambda _idx=None: state_tab_1
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda s: 1 if s is state_tab_1 else -1
        frame._get_active_playlist_index = lambda: 0  # Divergente propositalmente
        frame._block_sensitive_action_during_youtube_music = lambda _k, **_kw: False
        frame._player_loaded_media_path = lambda _k=None: "a.mp3"
        frame._media_paths_match = lambda p1, p2: p1 == p2
        called = []
        frame._play_media = lambda **kw: called.append(kw)

        frame._jump_to_playlist_boundary(to_last=True)
        self.assertEqual(state_tab_1.current_media_path, "c.mp3")
        self.assertEqual(called[-1]["index"], 1)
        self.assertEqual(called[-1]["auto_skip_direction"], -1)
        self.assertEqual(called[-1]["revert_snapshot"]["current_media_path"], "a.mp3")

        frame._jump_to_playlist_boundary(to_last=False)
        self.assertEqual(state_tab_1.current_media_path, "a.mp3")
        self.assertEqual(called[-1]["index"], 1)
        self.assertEqual(called[-1]["auto_skip_direction"], 1)

    def test_failure_without_next_track_announces_what_keeps_playing(self):
        class Frame(PlaylistPlaybackMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "broken.mp3"])
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._set_active_playlist = Mock()
        frame._maybe_announce_track = Mock()
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._pending_playback_request_serial = 1
        frame._player_loaded_media_paths = {"primary": "a.mp3"}
        frame._player_loaded_media_path = lambda k=None: frame._player_loaded_media_paths.get(k or "primary")
        frame._set_player_loaded_media_path = lambda k, p: frame._player_loaded_media_paths.__setitem__(k, p)
        frame._media_paths_match = lambda p1, p2: p1 == p2
        frame._media_label = lambda p: p
        frame.player = Mock()
        frame.player.get_media.return_value = object()
        frame._announce = Mock()
        frame._set_status_message = Mock()
        for name in ("_update_title", "_update_time_bar", "_refresh_playlist_browser", "_stop_player"):
            setattr(frame, name, Mock())

        # Caso 1: rollback preservando a.mp3
        state.select_index(1)
        req_rollback = {
            "serial": 1,
            "tab_index": 0,
            "media_path": "broken.mp3",
            "player_key": "primary",
            "auto_skip_direction": 0,
            "revert_snapshot": {"current_index": 0, "current_media_path": "a.mp3"},
        }
        frame._finish_media_start(req_rollback, False, "erro")
        self.assertEqual(state.current_media_path, "a.mp3")
        self.assertEqual(
            frame._announce.call_args.args[0],
            "Não foi possível trocar de faixa; a reprodução continua em a.mp3. Detalhes: erro.",
        )

        # Caso 2: falha final sem faixa anterior carregada
        frame._announce.reset_mock()
        frame._set_status_message.reset_mock()
        frame._player_loaded_media_paths["primary"] = None
        state.select_index(1)
        req_stop = {
            "serial": 1,
            "tab_index": 0,
            "media_path": "broken.mp3",
            "player_key": "primary",
            "auto_skip_direction": 0,
            "revert_snapshot": None,
        }
        frame._finish_media_start(req_stop, False, "erro")
        self.assertEqual(frame._announce.call_args.args[0], "Não foi possível iniciar a mídia: erro.")

    def test_corrupted_files_on_repeat_all_stop_after_a_bounded_number_of_skips(self):
        class Frame(PlaylistPlaybackMixin, PlayerBackendMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items([f"broken{index}.mp3" for index in range(10)])
        state.repeat_mode = REPEAT_ALL
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._get_active_playlist_index = lambda: 0
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._block_sensitive_action_during_youtube_music = lambda *_args, **_kw: False
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._player_loaded_media_path = lambda _key=None: state.current_media_path
        frame._managed_player = lambda _key=None: None
        frame._media_label = lambda path: path
        frame.player = Mock()
        frame.player.get_media.return_value = None
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        for name in (
            "_announce", "_set_status_message", "_cancel_crossfade_transition", "_set_active_playlist",
            "_refresh_active_runtime_stream_title",
        ):
            setattr(frame, name, Mock())
        started = []

        def start(media_path, **kwargs):
            started.append(media_path)
            frame._player_request_contexts = {"primary": {"media_path": media_path, **kwargs}}

        frame._queue_media_start = start
        frame._play_adjacent_item(1)
        for _attempt in range(30):
            attempts = len(started)
            # O MPV chega a abrir o arquivo antes de acusar o erro.
            frame._handle_player_started("primary")
            frame._handle_player_error("primary", "")
            if len(started) == attempts:
                break

        # A faixa escolhida mais os pulos automáticos.
        self.assertEqual(len(started), 1 + MAX_CONSECUTIVE_AUTO_SKIPS)
        self.assertEqual(frame._announce.call_args.args[0], "Não foi possível reproduzir a mídia.")

    def test_shuffle_previous_after_a_skipped_failure_returns_to_the_track_heard(self):
        class Frame(PlaylistPlaybackMixin, PlayerBackendMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "b_broken.mp3", "c.mp3", "d.mp3"])
        state.shuffle_enabled = True
        state.playback_order = [0, 1, 2, 3]
        state.playback_order_position = 0
        state.shuffle_history = [state.items[0]]
        state.shuffle_history_cursor = 0
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._get_active_playlist_index = lambda: 0
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._block_sensitive_action_during_youtube_music = lambda *_args, **_kw: False
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._player_loaded_media_path = lambda _key=None: state.current_media_path
        frame._managed_player = lambda _key=None: None
        frame._media_label = lambda path: path
        frame.player = Mock()
        frame.player.get_media.return_value = None
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        for name in (
            "_announce", "_set_status_message", "_cancel_crossfade_transition", "_set_active_playlist",
            "_refresh_active_runtime_stream_title",
        ):
            setattr(frame, name, Mock())
        started = []

        def start(media_path, **kwargs):
            started.append(media_path)
            frame._player_request_contexts = {"primary": {"media_path": media_path, **kwargs}}

        frame._queue_media_start = start

        # A tocava; Próximo escolhe B, que falha e é pulada para C.
        frame._play_adjacent_item(1)
        frame._handle_player_started("primary")
        frame._handle_player_error("primary", "")
        self.assertEqual(started, ["b_broken.mp3", "c.mp3"])

        # Anterior volta para A, que foi ouvida, e não para B.
        frame._play_adjacent_item(-1)
        self.assertEqual(started[-1], "a.mp3")
        frame._play_adjacent_item(1)
        self.assertEqual(started[-1], "c.mp3")

    def test_track_ending_while_the_next_one_loads_does_not_skip_it(self):
        class Frame(PlayerBackendMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._handle_media_end = Mock()
        frame._playback_request_serial = 2
        frame._pending_playback_request_serial = 2

        frame._handle_player_end_reached("primary")
        frame._handle_media_end.assert_not_called()

        # Sem nada carregando, o fim da faixa avança como sempre.
        frame._pending_playback_request_serial = None
        frame._handle_player_end_reached("primary")
        frame._handle_media_end.assert_called_once_with()

    def test_end_from_the_track_we_skipped_does_not_skip_again(self):
        class Frame(PlayerBackendMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._handle_media_end = Mock()
        frame._playback_request_serial = 3
        frame._pending_playback_request_serial = None
        player = Mock()
        player.playback_epoch.return_value = 4
        frame._players = {"primary": player}

        frame._handle_player_end_reached("primary", 3)
        frame._handle_media_end.assert_not_called()

        frame._handle_player_end_reached("primary", 4)
        frame._handle_media_end.assert_called_once_with()

    def test_failure_after_previous_track_ended_does_not_claim_it_keeps_playing(self):
        frame = PlaybackEngineMixin()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "broken.mp3"])
        state.select_index(1)
        frame._get_playlist_state = lambda _idx=None: state
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._player_loaded_media_path = lambda _key=None: "a.mp3"
        frame._media_paths_match = lambda first, second: first == second
        frame._loaded_media_ended = True
        for name in ("_announce", "_set_status_message", "_update_title", "_update_time_bar", "_refresh_playlist_browser"):
            setattr(frame, name, Mock())

        frame._finish_media_start({"serial": 1, "tab_index": 0, "media_path": "broken.mp3"}, False, "erro")

        self.assertEqual(state.current_media_path, "a.mp3")
        self.assertFalse(state.was_playing)
        self.assertEqual(frame._announce.call_args.args[0], "Não foi possível iniciar a mídia: erro.")

    def _broken_playlist_frame(self, items):
        class Frame(PlaylistPlaybackMixin, PlayerBackendMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(list(items))
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._get_active_playlist_index = lambda: 0
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._block_sensitive_action_during_youtube_music = lambda *_args, **_kw: False
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._player_loaded_media_path = lambda _key=None: state.current_media_path
        frame._managed_player = lambda _key=None: None
        frame._media_label = lambda path: path
        frame.player = Mock()
        frame.player.get_media.return_value = None
        frame.settings = SimpleNamespace(crossfade_on_manual_track_change=False)
        for name in (
            "_announce", "_set_status_message", "_cancel_crossfade_transition", "_set_active_playlist",
            "_refresh_active_runtime_stream_title",
        ):
            setattr(frame, name, Mock())
        started = []

        def start(media_path, **kwargs):
            started.append(media_path)
            frame._player_request_contexts = {"primary": {"media_path": media_path, **kwargs}}

        frame._queue_media_start = start
        return frame, state, started

    def _attach_progress_player(self, frame):
        """Um player que só anda quando o teste manda, com o relógio do backend falso."""
        player = SimpleNamespace(position_ms=0, playing=True, media=SimpleNamespace(is_live=False))
        player.is_playing = lambda: player.playing
        player.get_time = lambda: player.position_ms
        player.get_media = lambda: player.media
        frame._managed_player = lambda _key=None: player
        clock = {"now": 1000.0}
        patcher = patch("player.frames.playback.backend.time.monotonic", side_effect=lambda: clock["now"])
        patcher.start()
        self.addCleanup(patcher.stop)

        def tick(seconds, *, advance=True):
            # Um passo do temporizador de progresso (meio segundo cada).
            for _step in range(int(seconds * 2)):
                clock["now"] += 0.5
                if advance and player.playing:
                    player.position_ms += 500
                frame._note_active_playback_progress()

        return player, tick

    def test_error_in_the_middle_of_a_playing_track_is_reported_not_skipped(self):
        frame, state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        _player, tick = self._attach_progress_player(frame)
        # Chegou a "b" com Anterior: a direção gravada é para trás.
        state.select_index(2)
        frame._play_adjacent_item(-1)
        self.assertEqual(started, ["b.mp3"])
        frame._handle_player_started("primary")
        # Já tocava havia um minuto quando a rede caiu.
        tick(60)
        frame._handle_player_error("primary", "")

        self.assertEqual(started, ["b.mp3"])
        self.assertEqual(state.current_media_path, "b.mp3")
        self.assertEqual(frame._announce.call_args.args[0], "Não foi possível reproduzir a mídia.")

    def test_stream_that_opens_and_stalls_still_skips(self):
        frame, _state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        _player, tick = self._attach_progress_player(frame)
        frame._play_adjacent_item(1)
        frame._handle_player_started("primary")
        # Tocou um segundo e travou; o proxy desiste meio minuto depois.
        tick(1)
        tick(30, advance=False)
        frame._handle_player_error("primary", "")

        self.assertEqual(started, ["b.mp3", "c.mp3"])

    def test_media_opened_long_ago_but_never_heard_still_skips(self):
        frame, _state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        player, tick = self._attach_progress_player(frame)
        frame._play_adjacent_item(1)
        # O MPV abriu a faixa (``file-loaded``), mas ela não andou: pausada,
        # como uma faixa pré-carregada, ou esperando a rede.
        frame._handle_player_started("primary")
        player.playing = False
        tick(60)
        frame._handle_player_error("primary", "")

        self.assertEqual(started, ["b.mp3", "c.mp3"])

    def test_pausing_does_not_count_as_time_heard(self):
        frame, _state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        player, tick = self._attach_progress_player(frame)
        frame._play_adjacent_item(1)
        tick(2)
        player.playing = False
        tick(60)
        player.playing = True
        tick(2)
        frame._handle_player_error("primary", "")

        self.assertEqual(started, ["b.mp3", "c.mp3"])

    def test_error_without_the_request_of_the_failing_media_still_skips(self):
        frame, state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        frame._play_adjacent_item(1)
        self.assertEqual(started, ["b.mp3"])
        # O slot guarda o pedido de outra mídia, que já tocava havia tempo.
        frame._player_request_contexts = {
            "primary": {"media_path": "a.mp3", "heard_s": 600.0}
        }
        frame._handle_player_error("primary", "")

        self.assertEqual(started, ["b.mp3", "c.mp3"])
        self.assertEqual(state.current_media_path, "c.mp3")

    def test_preloaded_track_taken_by_the_crossfade_gets_its_own_request(self):
        class Frame(CrossfadeMixin, PlayerBackendMixin, PlaybackEngineMixin):
            current_volume = 80
            _active_player_key = "primary"
            _crossfade_state = None

            def _crossfade_duration_ms(self, _state=None): return 6000
            def _inactive_player_key(self): return "secondary"
            def _stop_player(self, *_args, **_kwargs): pass
            def _apply_volume_to_player(self, *_args, **_kwargs): pass
            def _crossfade_pending_timeout_seconds(self, _media_path): return 15
            def _ensure_crossfade_timer_running(self): pass
            def _volume_normalization_on(self): return False
            def _replaygain_levels_player(self, _key): return False
            def _log_crossfade_start(self, *_args, **_kwargs): pass
            def _set_silence_skip_suspended(self, _suspended): pass

        frame = Frame()
        frame._queue_media_start = Mock()
        revert_snapshot = {"current_media_path": "a.mp3"}
        # O slot livre ainda guarda o pedido da faixa que tocou nele antes.
        frame._player_request_contexts = {
            "secondary": {"media_path": "old.mp3", "heard_s": 300.0}
        }
        frame._take_preloaded_incoming = lambda *_args: {
            "serial": 7, "resolved_display_title": "", "resolved_display_artist": ""
        }

        self.assertTrue(
            frame._start_crossfade(
                "b.mp3", tab_index=0, auto_skip_direction=1, revert_snapshot=revert_snapshot
            )
        )

        frame._queue_media_start.assert_not_called()
        context = frame._player_request_contexts["secondary"]
        self.assertEqual(context["media_path"], "b.mp3")
        self.assertEqual(context["serial"], 7)
        self.assertEqual(context["tab_index"], 0)
        self.assertEqual(context["auto_skip_direction"], 1)
        self.assertIs(context["revert_snapshot"], revert_snapshot)
        self.assertTrue(context["crossfade"])
        self.assertNotIn("heard_s", context)

        # A faixa entrou e falhou logo: é pulada para a frente.
        frame._crossfade_state = None
        frame._active_player_key = "secondary"
        frame._player_loaded_media_paths = {"secondary": "b.mp3"}
        frame._players = {"secondary": SimpleNamespace(get_media=lambda: None)}
        recovered = []
        frame._recover_after_playback_failure = lambda tab, path, **kw: recovered.append((tab, path, kw)) or True
        frame._handle_player_error("secondary", "")

        self.assertEqual(
            recovered, [(0, "b.mp3", {"direction": 1, "revert_snapshot": revert_snapshot})]
        )

    def test_crossfade_request_carries_the_navigation_direction(self):
        class Frame(CrossfadeMixin):
            current_volume = 80
            _active_player_key = "primary"
            _crossfade_state = None

            def _crossfade_duration_ms(self, _state=None): return 6000
            def _inactive_player_key(self): return "secondary"
            def _stop_player(self, *_args, **_kwargs): pass
            def _apply_volume_to_player(self, *_args, **_kwargs): pass
            def _crossfade_pending_timeout_seconds(self, _media_path): return 15
            def _ensure_crossfade_timer_running(self): pass
            def _volume_normalization_on(self): return False
            def _replaygain_levels_player(self, _key): return False
            def _log_crossfade_start(self, *_args, **_kwargs): pass
            def _set_silence_skip_suspended(self, _suspended): pass

        frame = Frame()
        frame._queue_media_start = Mock(return_value={"serial": 3})
        frame._take_preloaded_incoming = lambda *_args: None

        self.assertTrue(frame._start_crossfade("b.mp3", tab_index=0, auto_skip_direction=1))

        self.assertEqual(frame._queue_media_start.call_args.kwargs["auto_skip_direction"], 1)
        self.assertTrue(frame._queue_media_start.call_args.kwargs["crossfade"])

    def _pending_crossfade_frame(self):
        class Frame(CrossfadeMixin, PlayerBackendMixin, PlaybackEngineMixin):
            current_volume = 80
            _active_player_key = "primary"
            _crossfade_state = None

            def _crossfade_duration_ms(self, _state=None): return 6000
            def _inactive_player_key(self): return "secondary"
            def _stop_player(self, *_args, **_kwargs): pass
            def _apply_volume_to_player(self, *_args, **_kwargs): pass
            def _crossfade_pending_timeout_seconds(self, _media_path): return 15
            def _ensure_crossfade_timer_running(self): pass
            def _volume_normalization_on(self): return False
            def _replaygain_levels_player(self, _key): return False
            def _log_crossfade_start(self, *_args, **_kwargs): pass
            def _set_silence_skip_suspended(self, _suspended): pass

            def _cancel_crossfade_transition(self, **_kwargs):
                self._crossfade_state = None

        frame = Frame()
        frame._queue_media_start = Mock(return_value={"serial": 3})
        frame._take_preloaded_incoming = lambda *_args: None
        frame._announce = Mock()
        state = PlaylistState(title="Teste")
        state.set_items(["a.mp3", "b.mp3", "c.mp3"], start_index=1)
        frame._get_playlist_state = lambda _index: state
        frame._player_loaded_media_paths = {"primary": "a.mp3", "secondary": "b.mp3"}
        frame._players = {
            "primary": SimpleNamespace(get_media=lambda: None),
            "secondary": SimpleNamespace(get_media=lambda: None),
        }
        return frame

    def test_regular_retry_of_a_failed_pending_crossfade_keeps_the_direction(self):
        frame = self._pending_crossfade_frame()
        revert_snapshot = {"current_media_path": "a.mp3"}
        self.assertTrue(
            frame._start_crossfade("b.mp3", tab_index=0, auto_skip_direction=1, revert_snapshot=revert_snapshot)
        )
        frame._queue_media_start.reset_mock()

        # A faixa que entra falha antes de a transição começar: recomeça sem
        # crossfade, e o recomeço ainda sabe que é um avanço para a frente.
        frame._handle_player_error("secondary", "")

        frame._queue_media_start.assert_called_once()
        kwargs = frame._queue_media_start.call_args.kwargs
        self.assertEqual(frame._queue_media_start.call_args.args, ("b.mp3",))
        self.assertEqual(kwargs["auto_skip_direction"], 1)
        self.assertIs(kwargs["revert_snapshot"], revert_snapshot)
        self.assertNotIn("crossfade", kwargs)

    def _running_crossfade_frame(self, heard_s):
        frame = self._pending_crossfade_frame()
        self.assertTrue(frame._start_crossfade("b.mp3", tab_index=0, auto_skip_direction=1))
        # A transição andando: a faixa que entra já é a ativa.
        frame._crossfade_state["phase"] = "running"
        frame._active_player_key = "secondary"
        frame._remember_player_request_context(
            "secondary", serial=3, tab_index=0, media_path="b.mp3", crossfade=True, auto_skip_direction=1
        )
        frame._player_request_contexts["secondary"]["heard_s"] = heard_s
        recovered = []
        frame._recover_after_playback_failure = lambda tab, path, **kw: recovered.append((tab, path, kw)) or True
        return frame, recovered

    def test_incoming_track_that_fails_during_the_crossfade_is_skipped(self):
        frame, recovered = self._running_crossfade_frame(heard_s=1.0)

        frame._handle_player_error("secondary", "")

        self.assertEqual(recovered, [(0, "b.mp3", {"direction": 1, "revert_snapshot": None})])
        frame._announce.assert_not_called()

    def test_incoming_track_heard_for_a_while_is_not_skipped(self):
        frame, recovered = self._running_crossfade_frame(heard_s=20.0)

        frame._handle_player_error("secondary", "")

        self.assertEqual(recovered, [])
        self.assertIsNone(frame._crossfade_state)
        frame._announce.assert_called_once()

    def test_error_right_after_opening_still_skips(self):
        frame, state, started = self._broken_playlist_frame(["a.mp3", "b.mp3", "c.mp3"])
        frame._play_adjacent_item(1)
        frame._handle_player_started("primary")
        frame._handle_player_error("primary", "")
        self.assertEqual(started, ["b.mp3", "c.mp3"])

    def test_failure_with_nowhere_to_skip_leaves_the_shuffle_history_untouched(self):
        frame, state, _started = self._broken_playlist_frame(["a.mp3", "b.mp3"])
        state.shuffle_enabled = True
        state.playback_order = [0, 1]
        state.playback_order_position = 1
        state.current_index = 1
        state.current_media_path = "b.mp3"
        state.shuffle_history = ["a.mp3", "b.mp3"]
        state.shuffle_history_cursor = 1

        self.assertFalse(frame._recover_after_playback_failure(0, "b.mp3", direction=1))

        self.assertEqual(state.shuffle_history, ["a.mp3", "b.mp3"])
        self.assertEqual(state.shuffle_history_cursor, 1)
        self.assertEqual(state.current_media_path, "b.mp3")
        # Anterior continua voltando para a faixa ouvida antes.
        self.assertEqual(state.peek_in_playback_order(-1), "a.mp3")

    def test_http_403_retry_mark_is_cleared_once_the_track_plays(self):
        media_path = "https://music.youtube.com/watch?v=x"
        frame = PlayerBackendMixin()
        frame._active_player_key = "primary"
        frame._crossfade_state = None
        frame._player_loaded_media_paths = {"primary": media_path}
        frame._player_request_contexts = {"primary": {"media_path": media_path}}
        frame._http_403_ytdlp_retried_media = {("primary", media_path)}
        player, tick = self._attach_progress_player(frame)

        # Abrir não basta: o 403 pode vir antes de tocar qualquer coisa.
        player.playing = False
        tick(1)
        self.assertEqual(frame._http_403_ytdlp_retried_media, {("primary", media_path)})

        player.playing = True
        tick(1)
        self.assertEqual(frame._http_403_ytdlp_retried_media, set())

    def test_failure_with_nothing_to_go_back_to_refreshes_title_and_list(self):
        class Frame(PlaylistPlaybackMixin, PlaybackEngineMixin):
            pass

        frame = Frame()
        state = PlaylistState(title="Playlist")
        state.set_items(["a.mp3", "broken.mp3"])
        frame._get_playlist_state = lambda _idx=None: state
        frame._get_active_playlist_state = frame._get_playlist_state
        frame._resolve_playlist_state_index = lambda _s: 0
        frame._get_active_playlist_index = lambda: 0
        frame._active_player_key = "primary"
        frame._playback_request_serial = 1
        frame._pending_playback_request_serial = 1
        frame._player_loaded_media_paths = {"primary": "broken.mp3"}
        frame._player_loaded_media_path = lambda k=None: frame._player_loaded_media_paths.get(k or "primary")
        frame._set_player_loaded_media_path = lambda k, p: frame._player_loaded_media_paths.__setitem__(k, p)
        frame._media_paths_match = lambda p1, p2: p1 == p2
        frame._media_label = lambda p: p
        frame._announce = Mock()
        frame._set_status_message = Mock()
        for name in ("_update_title", "_update_time_bar", "_refresh_playlist_browser", "_stop_player"):
            setattr(frame, name, Mock())
        state.select_index(1)
        state.was_playing = True

        # O MPV já tinha começado a abrir a faixa (a anterior foi parada) e não há para onde pular.
        frame._finish_media_start(
            {
                "serial": 1,
                "tab_index": 0,
                "media_path": "broken.mp3",
                "player_key": "primary",
                "backend_mutated": True,
                "auto_skip_direction": 0,
            },
            False,
            "erro",
        )

        self.assertFalse(state.was_playing)
        frame._update_title.assert_called()
        frame._refresh_playlist_browser.assert_called()
        self.assertIsNone(frame._player_loaded_media_paths["primary"])

    def test_a_known_live_also_tries_youtubejs_first(self):
        # O visionOS do YouTube.js traz o HLS da live: lives e reconexões não o pulam mais.
        from player.youtube_music.youtubejs_runtime import current_allow_youtubejs_override

        frame = PlaybackEngineMixin()
        frame._playback_request_serial = 3
        seen = {}

        def resolve(_media_path):
            seen["allow_youtubejs"] = current_allow_youtubejs_override()
            return ("https://example.com/live.m3u8", {}, "", "", True)

        frame._resolve_media_for_playback_details = resolve
        for flags in ({"expect_live": True}, {"live_reconnect": True}, {}):
            with self.subTest(**flags):
                seen.clear()
                frame._resolve_playback_request_details({"serial": 3, "media_path": "live", **flags})
                self.assertIsNone(seen["allow_youtubejs"])

        seen.clear()
        frame._resolve_playback_request_details({"serial": 3, "media_path": "faixa", "allow_youtubejs": False})
        self.assertIs(seen["allow_youtubejs"], False)

