from __future__ import annotations

import os
import pathlib
import sys
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player import mpv_backend


class _FakePlayerCore:
    def __init__(self):
        self.pause = False
        self.volume = 100
        self.time_pos = 0
        self.duration = 180
        self.audio_device = "auto"
        self.audio_device_list = [
            {"name": "auto", "description": "Padrão do sistema"},
            {"name": "wasapi/{device-1}", "description": "Alto-falantes USB"},
        ]
        self.wid = None
        self.core_idle = True
        self.current_ao = "wasapi"
        self.loaded = []
        self.stopped = 0
        self.terminated = 0
        self.callbacks = {}
        self.option_sets = []
        self.http_header_fields = []

    def event_callback(self, *event_names):
        def decorator(callback):
            for event_name in event_names:
                self.callbacks[event_name] = callback
            return callback

        return decorator

    def observe_property(self, property_name, callback):
        self.property_observers = getattr(self, "property_observers", {})
        self.property_observers.setdefault(property_name, []).append(callback)

    def command(self, name, *args):
        self.commands = getattr(self, "commands", [])
        self.commands.append((name, args))

    def loadfile(self, path, mode, **options):
        self.loaded.append((path, mode))
        self.core_idle = False

    def stop(self):
        self.stopped += 1
        self.core_idle = True

    def terminate(self):
        self.terminated += 1

    def __setitem__(self, key, value):
        self.option_sets.append((key, value))
        setattr(self, key.replace("-", "_"), value)

    def __getitem__(self, key):
        return getattr(self, key.replace("-", "_"))


class _FakeMPVModule:
    class MpvEventEndFile:
        # Mirror python-mpv's actual enum names: reason 2 is ``ABORTED``.
        EOF = 0
        RESTARTED = 1
        ABORTED = 2
        QUIT = 3
        ERROR = 4
        REDIRECT = 5

    def __init__(self):
        self.created_players = []

    def MPV(self, **kwargs):
        player = _FakePlayerCore()
        player.created_with_kwargs = dict(kwargs)
        self.created_players.append(player)
        return player


class MPVPlayerTests(unittest.TestCase):
    def test_player_is_created_with_the_c_numeric_locale_even_after_a_library_changed_it(self):
        import locale

        previous = locale.setlocale(locale.LC_NUMERIC)
        seen = []
        original_mpv = self.fake_module.MPV

        def recording_mpv(**kwargs):
            seen.append(locale.setlocale(locale.LC_NUMERIC))
            return original_mpv(**kwargs)

        self.fake_module.MPV = recording_mpv
        try:
            # What ytmusicapi does to the whole process when it builds a client.
            for changed in ("en_US.UTF-8", ""):
                try:
                    locale.setlocale(locale.LC_NUMERIC, changed)
                    break
                except locale.Error:
                    continue
            mpv_backend.MPVPlayer(video_output_enabled=False)
        finally:
            locale.setlocale(locale.LC_NUMERIC, previous)

        self.assertEqual(seen, ["C"])

    def test_normal_load_overrides_previous_file_local_pause(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]
        saved_pause = None

        def loadfile(path, mode, **options):
            nonlocal saved_pause
            # MPV restores options belonging to the previous file before
            # applying the new file's options.
            if saved_pause is not None:
                core.pause = saved_pause
            saved_pause = core.pause
            if "pause" in options:
                core.pause = options["pause"] == "yes"
            core.core_idle = False

        core.loadfile = loadfile
        player.set_media(mpv_backend.MPVMedia("a.mp3"))
        player.play(pause_on_start=True)
        self.assertFalse(player.is_playing())
        player.stop()
        player.set_media(mpv_backend.MPVMedia("b.mp3"))
        player.play()
        self.assertTrue(player.is_playing())

    def setUp(self):
        self._previous_module = mpv_backend._mpv_module
        self.fake_module = _FakeMPVModule()
        mpv_backend._mpv_module = self.fake_module

    def tearDown(self):
        mpv_backend._mpv_module = self._previous_module

    def _make_player_with_loaded_media(self, path="song.mp3"):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path=path)
        player.set_media(media)
        player.play()
        core = self.fake_module.created_players[0]
        # Simulate MPV confirming the file is loaded and playing.
        core.callbacks["file-loaded"](object())
        return player, core

    def _emit_end_file(self, core, reason):
        end_event = type("_EndEvent", (), {"reason": reason})()
        event = type("_Event", (), {"data": end_event})()
        core.callbacks["end-file"](event)

    def _set_eof_reached(self, core, value):
        for callback in core.property_observers.get("eof-reached", []):
            callback("eof-reached", value)

    def _count_end_reached(self, player):
        events = []
        player.event_manager().event_attach(
            mpv_backend.PlayerEventType.MEDIA_PLAYER_END_REACHED,
            lambda event: events.append(event),
        )
        return events

    def _count_errors(self, player):
        events = []
        player.event_manager().event_attach(
            mpv_backend.PlayerEventType.MEDIA_PLAYER_ERROR,
            lambda event: events.append(event),
        )
        return events

    def test_eof_reached_property_emits_end_of_track(self):
        # With keep-open=yes MPV signals a natural end via the eof-reached
        # property, not the end-file event.
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._set_eof_reached(core, True)

        self.assertEqual(len(end_reached), 1)

    def test_sub_text_is_observed_with_the_load_epoch(self):
        player, core = self._make_player_with_loaded_media()
        seen = []
        player.event_manager().event_attach(
            mpv_backend.PlayerEventType.MEDIA_PLAYER_SUBTITLE_TEXT,
            lambda payload: seen.append(payload),
        )

        for callback in core.property_observers["sub-text"]:
            callback("sub-text", "Olá")

        self.assertEqual(seen, [(1, "Olá")])
        self.assertEqual(player.subtitle_epoch(), 1)
        self.assertEqual(core.created_with_kwargs["sub_auto"], "no")
        self.assertEqual(core.created_with_kwargs["sub_codepage"], "auto")

    def test_subtitle_tracks_can_be_listed_selected_and_added(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[-1]
        core.track_list = [
            {"id": 1, "type": "audio", "title": "áudio"},
            {
                "id": 2,
                "type": "sub",
                "title": "Português",
                "lang": "pt",
                "external": True,
                "selected": True,
                "image": False,
                "codec": "subrip",
            },
        ]
        core.sub_text = "fala"

        tracks = player.list_subtitle_tracks()
        self.assertEqual([track["id"] for track in tracks], [2])
        self.assertEqual(player.get_subtitle_text(), "fala")
        player.set_subtitle_track(None)
        player.set_subtitle_track(2)
        player.add_subtitle_file("legenda.srt")

        self.assertIn(("sid", "no"), core.option_sets)
        self.assertIn(("sid", 2), core.option_sets)
        self.assertEqual(core.commands[-1], ("sub-add", ("legenda.srt", "select")))

    def test_file_loaded_adds_real_subtitles_and_skips_lyrics(self):
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            media = os.path.join(directory, "musica.wav")
            open(media, "w").close()
            open(os.path.join(directory, "musica.lrc"), "w").close()
            open(os.path.join(directory, "musica.srt"), "w").close()
            open(os.path.join(directory, "musica 2.srt"), "w").close()
            player = mpv_backend.MPVPlayer(video_output_enabled=False)
            core = self.fake_module.created_players[-1]
            player.set_media(mpv_backend.MPVMedia(path=media))
            player.play()
            core.callbacks["file-loaded"](object())

        added = [args[0] for name, args in core.commands if name == "sub-add"]
        self.assertEqual(added, [os.path.join(directory, "musica.srt")])

    def test_eof_reached_emits_only_on_rising_edge(self):
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._set_eof_reached(core, True)
        self._set_eof_reached(core, True)  # No False in between: still one end.

        self.assertEqual(len(end_reached), 1)

    def test_eof_reached_emits_again_after_new_load(self):
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._set_eof_reached(core, True)
        # Advancing to the next track reloads. A True left over from the
        # previous file is not another end; the new file has to leave eof first.
        player.set_media(mpv_backend.MPVMedia(path="next.mp3"))
        player.play()
        self._set_eof_reached(core, True)
        self.assertEqual(len(end_reached), 1)
        self._set_eof_reached(core, False)
        self._set_eof_reached(core, True)

        self.assertEqual(len(end_reached), 2)

    def test_eof_reached_false_does_not_emit(self):
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._set_eof_reached(core, False)

        self.assertEqual(len(end_reached), 0)

    def test_natural_eof_end_file_emits_end_of_track(self):
        # Fallback path when keep-open is off: MPV still delivers EOF via the
        # end-file event.
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._emit_end_file(core, self.fake_module.MpvEventEndFile.EOF)

        self.assertEqual(len(end_reached), 1)

    def test_aborted_end_file_does_not_emit_end_of_track(self):
        # A STOP/ABORTED end-file (manual skip, stop, replace) is not an end of
        # track — natural ends come through eof-reached instead.
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._emit_end_file(core, self.fake_module.MpvEventEndFile.ABORTED)

        self.assertEqual(len(end_reached), 0)

    def test_quit_end_file_does_not_emit_end_of_track(self):
        player, core = self._make_player_with_loaded_media()
        end_reached = self._count_end_reached(player)

        self._emit_end_file(core, self.fake_module.MpvEventEndFile.QUIT)

        self.assertEqual(len(end_reached), 0)

    def test_error_end_file_emits_error(self):
        player, core = self._make_player_with_loaded_media()
        errors = self._count_errors(player)
        end_reached = self._count_end_reached(player)

        self._emit_end_file(core, self.fake_module.MpvEventEndFile.ERROR)

        self.assertEqual(len(errors), 1)
        self.assertEqual(len(end_reached), 0)

    def test_error_event_includes_http_status_reported_by_mpv(self):
        player, core = self._make_player_with_loaded_media(
            path="https://rr1---sn.example.googlevideo.com/audio.webm"
        )
        errors = self._count_errors(player)
        log_handler = core.created_with_kwargs["log_handler"]

        log_handler("error", "curl", "HTTP error 403")
        self._emit_end_file(core, self.fake_module.MpvEventEndFile.ERROR)

        self.assertEqual(len(errors), 1)
        self.assertEqual(errors[0].detail, "HTTP 403")

    def test_resume_after_pause_does_not_reload_media(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="song.mp3")
        player.set_media(media)

        player.play()
        core = self.fake_module.created_players[0]
        self.assertEqual(core.loaded, [("song.mp3", "replace")])

        player.pause()
        core.core_idle = True

        player.play()

        self.assertEqual(core.loaded, [("song.mp3", "replace")])
        self.assertFalse(core.pause)

    def test_replay_after_stop_still_reloads_media(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="song.mp3")
        player.set_media(media)

        player.play()
        core = self.fake_module.created_players[0]

        player.stop()
        player.play()

        self.assertEqual(core.loaded, [("song.mp3", "replace"), ("song.mp3", "replace")])

    def test_lists_available_audio_output_devices(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        self.fake_module.created_players[0].audio_device_list.append(
            {"name": "openal", "description": "Default (openal)"}
        )

        devices = player.list_audio_output_devices()

        self.assertEqual([device.device_id for device in devices], ["wasapi/{device-1}"])
        self.assertEqual(devices[0].menu_label, "Alto-falantes USB")

    def test_sets_specific_audio_output_device(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]

        player.set_audio_output_device("wasapi/{device-1}")

        self.assertEqual(core.audio_device, "wasapi/{device-1}")
        self.assertEqual(player.get_audio_output_device(), "wasapi/{device-1}")

    def test_applies_audio_output_device_after_player_creation(self):
        mpv_backend.MPVPlayer(
            video_output_enabled=False,
            audio_output_device_id="wasapi/{device-1}",
        )

        core = self.fake_module.created_players[0]

        self.assertNotIn("audio_device", core.created_with_kwargs)
        self.assertIn(("audio-device", "wasapi/{device-1}"), core.option_sets)

    def test_applies_system_default_audio_output_after_player_creation(self):
        mpv_backend.MPVPlayer(video_output_enabled=False)

        core = self.fake_module.created_players[0]
        expected_option = "wasapi" if mpv_backend.sys.platform.startswith("win") else "auto"

        self.assertIn(("audio-device", expected_option), core.option_sets)

    def test_disables_internal_ytdl_hook(self):
        mpv_backend.MPVPlayer(video_output_enabled=False)

        core = self.fake_module.created_players[0]

        self.assertIn("ytdl", core.created_with_kwargs)
        self.assertFalse(core.created_with_kwargs["ytdl"])

    def test_normalizes_default_audio_output_device(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]
        expected_option = "wasapi" if mpv_backend.sys.platform.startswith("win") else "auto"

        player.set_audio_output_device("")

        self.assertEqual(core.audio_device, expected_option)
        self.assertEqual(player.get_audio_output_device(), "")

    def test_ignores_generic_backend_as_selected_audio_device(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]
        core.audio_device = "openal"

        self.assertEqual(player.get_audio_output_device(), "")

    def test_treats_wasapi_default_backend_as_system_default_selection(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]
        core.audio_device = "wasapi"

        self.assertEqual(player.get_audio_output_device(), "")

    def test_applies_http_headers_before_loading_media(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(
            path="https://example.invalid/audio",
            http_headers={
                "User-Agent": "Teste/1.0",
                "Cookie": "SID=abc",
            },
        )
        player.set_media(media)

        player.play()

        core = self.fake_module.created_players[0]
        self.assertIn(
            (
                "http-header-fields",
                ["User-Agent: Teste/1.0", "Cookie: SID=abc"],
            ),
            core.option_sets,
        )

    def test_play_uses_stable_media_reference_when_media_is_cleared_mid_start(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(
            path="https://example.invalid/audio",
            http_headers={"User-Agent": "Teste/1.0"},
        )
        player.set_media(media)

        original_apply_media_http_headers = player._apply_media_http_headers

        def _apply_and_clear(current_media=None):
            original_apply_media_http_headers(current_media)
            player.set_media(None)

        player._apply_media_http_headers = _apply_and_clear

        player.play()

        core = self.fake_module.created_players[0]
        self.assertEqual(core.loaded, [("https://example.invalid/audio", "replace")])

    def test_audio_output_device_list_observer_filters_devices(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]

        received: list[list] = []
        player.observe_audio_output_devices(lambda devices: received.append(devices))

        observers = core.property_observers.get("audio-device-list", [])
        self.assertEqual(len(observers), 1)

        observers[0](
            "audio-device-list",
            [
                {"name": "auto", "description": "Padrão"},
                {"name": "wasapi/{device-2}", "description": "Fones Bluetooth"},
                {"name": "openal", "description": "Default (openal)"},
            ],
        )

        self.assertEqual(len(received), 1)
        self.assertEqual([d.device_id for d in received[0]], ["wasapi/{device-2}"])
        self.assertEqual(received[0][0].menu_label, "Fones Bluetooth")

    def _patch_audio_device_reset(self, core, *, reset_time, reset_pause):
        original_setitem = type(core).__setitem__

        def _setitem(self_core, key, value):
            original_setitem(self_core, key, value)
            if key == "audio-device":
                self_core.time_pos = reset_time
                self_core.pause = reset_pause

        # Dunder methods are looked up on the type, not the instance, so patch
        # the class for the duration of the test.
        type(core).__setitem__ = _setitem
        self.addCleanup(setattr, type(core), "__setitem__", original_setitem)

    def test_snapshot_restore_recovers_position_and_pause_state(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="song.mp3")
        player.set_media(media)
        player.play()

        core = self.fake_module.created_players[0]
        core.time_pos = 42.5
        core.pause = False

        snapshot = player.snapshot_playback_state()
        self.assertEqual(snapshot, (42.5, False))

        self._patch_audio_device_reset(core, reset_time=0, reset_pause=True)
        player.set_audio_output_device("wasapi/{device-1}")

        # MPV's async reset has flipped state away from the snapshot.
        self.assertEqual(core.time_pos, 0)
        self.assertTrue(core.pause)

        self.assertTrue(player.restore_playback_state(snapshot))

        self.assertAlmostEqual(core.time_pos, 42.5)
        self.assertFalse(core.pause)

    def test_snapshot_restore_preserves_paused_media(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="song.mp3")
        player.set_media(media)
        player.play()

        core = self.fake_module.created_players[0]
        core.time_pos = 10.0
        core.pause = True

        snapshot = player.snapshot_playback_state()
        self._patch_audio_device_reset(core, reset_time=0, reset_pause=False)

        player.set_audio_output_device("wasapi/{device-1}")
        player.restore_playback_state(snapshot)

        self.assertAlmostEqual(core.time_pos, 10.0)
        self.assertTrue(core.pause)

    def test_snapshot_restore_does_not_rewind_to_earlier_position(self):
        # When MPV has actually advanced past the snapshot (e.g. the audio
        # chain reinit was a no-op), restore must not yank the user back.
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="song.mp3")
        player.set_media(media)
        player.play()

        core = self.fake_module.created_players[0]
        core.time_pos = 30.0
        core.pause = False

        snapshot = player.snapshot_playback_state()

        core.time_pos = 32.0  # Audio kept playing through the device switch.
        player.restore_playback_state(snapshot)

        self.assertEqual(core.time_pos, 32.0)
        self.assertFalse(core.pause)

    def test_get_time_uses_playback_time_when_time_pos_stays_at_zero(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        media = mpv_backend.MPVMedia(path="https://example.test/audio")
        player.set_media(media)
        player.play()

        core = self.fake_module.created_players[0]
        core.callbacks["file-loaded"](object())
        core.time_pos = 0
        core.duration = 268
        core.playback_time = 58.4

        self.assertEqual(player.get_time(), 58400)
        self.assertEqual(player.get_length(), 268000)

    def test_get_time_keeps_time_pos_when_it_advances(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        player.set_media(mpv_backend.MPVMedia(path="song.mp3"))
        player.play()

        core = self.fake_module.created_players[0]
        core.callbacks["file-loaded"](object())
        core.time_pos = 12.2
        core.playback_time = 40.0

        self.assertEqual(player.get_time(), 12200)

    def test_position_and_length_are_unknown_until_the_new_file_loads(self):
        # Right after ``loadfile``, MPV can still report the previous file's
        # ``time-pos`` and ``duration``: they must not leak into the new media.
        player, core = self._make_player_with_loaded_media("a.mp3")
        core.time_pos = 40.3
        core.duration = 60.0
        self.assertEqual((player.get_time(), player.get_length()), (40300, 60000))

        player.stop()
        player.set_media(mpv_backend.MPVMedia(path="b.mp3"))
        player.play()

        self.assertEqual((player.get_time(), player.get_length()), (-1, -1))

        core.callbacks["file-loaded"](object())
        core.time_pos = 0.5
        core.duration = 30.0
        self.assertEqual((player.get_time(), player.get_length()), (500, 30000))

    def test_a_late_file_loaded_from_the_previous_entry_does_not_end_the_new_load(self):
        player, core = self._make_player_with_loaded_media("a.mp3")
        core.callbacks["start-file"](self._entry_event(1))
        setattr(core, "playlist/0/id", 2)
        player.set_media(mpv_backend.MPVMedia(path="b.mp3"))
        player.play()

        # O ``file-loaded`` da entrada 1 ainda estava na fila de eventos.
        core.callbacks["file-loaded"](object())
        self.assertTrue(player.is_loading())
        self.assertEqual(player.get_time(), -1)

        core.callbacks["start-file"](self._entry_event(2))
        core.callbacks["file-loaded"](object())
        self.assertFalse(player.is_loading())

    def test_a_late_error_from_the_previous_entry_is_ignored(self):
        player, core = self._make_player_with_loaded_media("a.mp3")
        setattr(core, "playlist/0/id", 2)
        player.set_media(mpv_backend.MPVMedia(path="b.mp3"))
        player.play()
        errors = []
        player.event_manager().event_attach(mpv_backend.PlayerEventType.MEDIA_PLAYER_ERROR, errors.append)

        end_event = type("_EndEvent", (), {"reason": _FakeMPVModule.MpvEventEndFile.ERROR, "playlist_entry_id": 1})()
        core.callbacks["end-file"](type("_Event", (), {"data": end_event})())

        self.assertEqual(errors, [])
        self.assertTrue(player.is_loading())

    @staticmethod
    def _entry_event(entry_id):
        return type("_Event", (), {"data": type("_Start", (), {"playlist_entry_id": entry_id})()})()

    def test_a_failed_load_does_not_keep_the_position_unknown_forever(self):
        player, core = self._make_player_with_loaded_media("a.mp3")
        player.set_media(mpv_backend.MPVMedia(path="b.mp3"))
        player.play()
        self._emit_end_file(core, _FakeMPVModule.MpvEventEndFile.ERROR)

        core.time_pos = 3.0
        self.assertEqual(player.get_time(), 3000)

    def test_loadfile_that_raises_leaves_the_position_readable(self):
        player, core = self._make_player_with_loaded_media("a.mp3")
        core.time_pos = 7.0

        def failing_loadfile(*_args, **_kwargs):
            raise RuntimeError("boom")

        core.loadfile = failing_loadfile
        player.set_media(mpv_backend.MPVMedia(path="b.mp3"))
        with self.assertRaises(RuntimeError):
            player.play()

        self.assertEqual(player.get_time(), 7000)

    def test_resume_after_pause_keeps_the_position_known(self):
        player, core = self._make_player_with_loaded_media("a.mp3")
        core.time_pos = 12.0
        player.pause()
        player.play()

        self.assertEqual(player.get_time(), 12000)

    def test_snapshot_returns_none_when_no_media_loaded(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        self.assertIsNone(player.snapshot_playback_state())

    def test_reload_audio_output_invokes_audio_reload_command(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]

        self.assertTrue(player.reload_audio_output())

        commands = getattr(core, "commands", [])
        self.assertTrue(
            any(name in ("ao-reload", "audio-reload") for name, _ in commands),
            commands,
        )

    def test_audio_fallback_to_null_is_enabled_for_hotplug_recovery(self):
        mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]

        self.assertEqual(core.created_with_kwargs.get("audio_fallback_to_null"), "yes")

    def test_get_current_audio_output_returns_running_ao(self):
        player = mpv_backend.MPVPlayer(video_output_enabled=False)
        core = self.fake_module.created_players[0]
        core.current_ao = "null"

        self.assertEqual(player.get_current_audio_output(), "null")


class MPVLiveMediaTests(unittest.TestCase):
    def setUp(self):
        self._previous_module = mpv_backend._mpv_module
        self.fake_module = _FakeMPVModule()
        mpv_backend._mpv_module = self.fake_module
        self.addCleanup(setattr, mpv_backend, "_mpv_module", self._previous_module)

    def _make_player(self, *, video_output_enabled=False):
        player = mpv_backend.MPVPlayer(video_output_enabled=video_output_enabled)
        core = self.fake_module.created_players[0]
        core.load_options = []
        core.loadfile = lambda path, mode, **options: core.load_options.append(options)
        return player, core

    def _collect(self, player, event_type):
        events = []
        player.event_manager().event_attach(event_type, lambda event: events.append(event))
        return events

    def _set_eof_reached(self, core, value):
        for callback in core.property_observers.get("eof-reached", []):
            callback("eof-reached", value)

    def test_live_media_never_starts_from_a_resume_position(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("https://live.example/index.m3u8", is_live=True))

        player.play(start_seconds=120.0)

        self.assertNotIn("start", core.load_options[0])

    def test_regular_media_still_starts_from_the_resume_position(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("song.mp3"))

        player.play(start_seconds=120.0)

        self.assertEqual(core.load_options[0]["start"], "120.000")

    def test_replay_keeps_the_selected_audio_track_without_affecting_other_files(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("film.mkv"))
        player.play()

        player.set_audio_track(2)
        self._set_eof_reached(core, True)
        player.play()
        player.set_media(mpv_backend.MPVMedia("other.mkv"))
        player.play()

        self.assertEqual([options["aid"] for options in core.load_options], ["auto", "2", "auto"])

    def test_media_without_a_video_override_leaves_the_track_selection_alone(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("song.mp3"))

        player.play()

        self.assertNotIn("vid", core.load_options[0])

    def test_video_override_selects_the_video_track_per_file(self):
        player, core = self._make_player(video_output_enabled=False)
        player.set_media(mpv_backend.MPVMedia("live.m3u8", is_live=True, video=True))
        player.play()
        player.set_media(mpv_backend.MPVMedia("live2.m3u8", is_live=True, video=False))
        player.play()

        self.assertEqual([options["vid"] for options in core.load_options], ["auto", "no"])

    def test_media_can_enable_video_on_an_audio_only_player(self):
        player, core = self._make_player(video_output_enabled=False)
        player.set_hwnd(4321)
        self.assertIsNone(core.wid)  # Audio-only default: nothing is embedded yet.

        player.set_media(mpv_backend.MPVMedia("live.m3u8", is_live=True, video=True))
        player.play()

        self.assertEqual(core.wid, "4321")

    def test_audio_only_media_does_not_embed_the_window(self):
        player, core = self._make_player(video_output_enabled=False)
        player.set_hwnd(4321)

        player.set_media(mpv_backend.MPVMedia("song.mp3"))
        player.play()

        self.assertIsNone(core.wid)

    def test_live_eof_reports_the_live_ended_instead_of_the_end_of_a_track(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("live.m3u8", is_live=True))
        player.play()
        end_reached = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_END_REACHED)
        live_ended = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_LIVE_ENDED)

        self._set_eof_reached(core, True)

        self.assertEqual(len(end_reached), 0)
        self.assertEqual(len(live_ended), 1)

    def test_live_end_file_eof_reports_the_live_ended(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("live.m3u8", is_live=True))
        player.play()
        end_reached = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_END_REACHED)
        live_ended = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_LIVE_ENDED)
        end_event = type("_EndEvent", (), {"reason": self.fake_module.MpvEventEndFile.EOF})()

        core.callbacks["end-file"](type("_Event", (), {"data": end_event})())

        self.assertEqual(len(end_reached), 0)
        self.assertEqual(len(live_ended), 1)

    def test_regular_media_eof_still_reports_the_end_of_a_track(self):
        player, core = self._make_player()
        player.set_media(mpv_backend.MPVMedia("song.mp3"))
        player.play()
        end_reached = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_END_REACHED)
        live_ended = self._collect(player, mpv_backend.PlayerEventType.MEDIA_PLAYER_LIVE_ENDED)

        self._set_eof_reached(core, True)

        self.assertEqual(len(end_reached), 1)
        self.assertEqual(len(live_ended), 0)

    def test_a_live_reports_an_unknown_length_instead_of_its_dvr_window(self):
        player, core = self._make_player()
        core.duration = 35  # MPV reports the HLS DVR window as the duration.

        player.set_media(mpv_backend.MPVMedia("live.m3u8", is_live=True))
        self.assertEqual(player.get_length(), -1)

        player.set_media(mpv_backend.MPVMedia("song.mp3"))
        self.assertEqual(player.get_length(), 35000)

    def test_media_new_carries_the_live_and_video_flags(self):
        instance = mpv_backend.MPVInstance(video_output_enabled=False)

        media = instance.media_new("live.m3u8", http_headers={"User-Agent": "x"}, is_live=True, video=True)

        self.assertTrue(media.is_live)
        self.assertIs(media.video, True)
        self.assertEqual(media.http_headers, {"User-Agent": "x"})
        self.assertFalse(instance.media_new("song.mp3").is_live)


if __name__ == "__main__":
    unittest.main()
