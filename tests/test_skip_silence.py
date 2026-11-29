from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player import mpv_backend
from player.frames.playback.backend import PlayerBackendMixin
from player.silence_skip import (
    SILENCE_DETECT_LABEL,
    SKIP_SPEED,
    SilenceTracker,
    build_silence_detect_filter,
    chain_has_silence_detect,
    metadata_says_silence,
    playback_speed,
)


METADATA_PROPERTY = f"af-metadata/{SILENCE_DETECT_LABEL}"
SILENCE_STARTED = {"lavfi.silence_start": "3"}
SILENCE_ENDED = {"lavfi.silence_start": "3", "lavfi.silence_end": "9", "lavfi.silence_duration": "6"}
NEXT_SILENCE = {"lavfi.silence_start": "12", "lavfi.silence_end": "9", "lavfi.silence_duration": "6"}


class SilenceFilterTests(unittest.TestCase):
    def test_off_adds_no_filter(self):
        self.assertEqual(build_silence_detect_filter(False), "")

    def test_on_adds_a_labelled_detector_that_only_observes(self):
        chain = build_silence_detect_filter(True)

        self.assertEqual(chain, f"@{SILENCE_DETECT_LABEL}:lavfi=[silencedetect=n=-45dB:d=0.6]")
        # silenceremove would cut samples and leave the position behind.
        self.assertNotIn("silenceremove", chain)
        self.assertTrue(chain_has_silence_detect(f"lavfi=[dynaudnorm],{chain}"))
        self.assertFalse(chain_has_silence_detect("lavfi=[dynaudnorm]"))


class MetadataTests(unittest.TestCase):
    def test_a_silence_that_started_and_has_not_ended(self):
        self.assertTrue(metadata_says_silence(SILENCE_STARTED))

    def test_a_silence_that_ended(self):
        self.assertFalse(metadata_says_silence(SILENCE_ENDED))

    def test_the_end_of_the_previous_silence_does_not_end_the_next_one(self):
        self.assertTrue(metadata_says_silence(NEXT_SILENCE))

    def test_missing_or_broken_metadata_is_not_a_silence(self):
        for metadata in (None, {}, "x", {"lavfi.silence_start": "abc"}, {"lavfi.silence_end": "9"}):
            self.assertFalse(metadata_says_silence(metadata), metadata)

    def test_speed_during_silence_never_slows_a_faster_choice(self):
        self.assertEqual(playback_speed(1.25, False), 1.25)
        self.assertEqual(playback_speed(1.25, True), SKIP_SPEED)
        self.assertEqual(playback_speed(SKIP_SPEED, True), SKIP_SPEED)


class SilenceTrackerTests(unittest.TestCase):
    def _enabled_tracker(self):
        tracker = SilenceTracker()
        tracker.set_enabled(True)
        return tracker

    def test_nothing_happens_while_disabled(self):
        tracker = SilenceTracker()

        self.assertFalse(tracker.feed(SILENCE_STARTED))
        self.assertFalse(tracker.in_silence)

    def test_follows_the_start_and_end_of_a_silence(self):
        tracker = self._enabled_tracker()

        self.assertTrue(tracker.feed(SILENCE_STARTED))
        self.assertTrue(tracker.in_silence)
        self.assertTrue(tracker.feed(SILENCE_ENDED))
        self.assertFalse(tracker.in_silence)
        self.assertTrue(tracker.feed(NEXT_SILENCE))
        self.assertTrue(tracker.in_silence)

    def test_metadata_from_before_a_seek_is_ignored(self):
        tracker = self._enabled_tracker()
        tracker.feed(SILENCE_STARTED)

        self.assertTrue(tracker.mark_discontinuity())
        self.assertFalse(tracker.in_silence)
        # MPV clears the metadata and then hands the old report back.
        tracker.feed(None)
        tracker.feed(dict(SILENCE_STARTED))
        self.assertFalse(tracker.in_silence)
        # A new report counts again.
        tracker.feed(SILENCE_ENDED)
        tracker.feed(NEXT_SILENCE)
        self.assertTrue(tracker.in_silence)

    def test_metadata_from_before_turning_it_on_is_ignored(self):
        tracker = SilenceTracker()
        tracker.feed(SILENCE_STARTED)

        tracker.set_enabled(True)
        tracker.feed(dict(SILENCE_STARTED))

        self.assertFalse(tracker.in_silence)

    def test_turning_it_off_or_suspending_ends_the_skip(self):
        tracker = self._enabled_tracker()
        tracker.feed(SILENCE_STARTED)
        self.assertTrue(tracker.set_suspended(True))
        self.assertFalse(tracker.in_silence)
        self.assertFalse(tracker.feed(NEXT_SILENCE))

        tracker.set_suspended(False)
        tracker.feed(SILENCE_ENDED)
        tracker.feed(NEXT_SILENCE)
        self.assertTrue(tracker.in_silence)
        self.assertTrue(tracker.set_enabled(False))
        self.assertFalse(tracker.in_silence)


class _FakeCore:
    def __init__(self):
        self.pause = False
        self.volume = 100
        self.speed = 1.0
        self.time_pos = 0
        self.core_idle = True
        self.callbacks = {}
        self.observers = {}
        self.option_sets = []
        # Um podcast: só áudio, com duração.
        self.duration = 1800.0
        self.track_list = [{"type": "audio", "id": 1}]

    def event_callback(self, *event_names):
        def decorator(callback):
            for event_name in event_names:
                self.callbacks[event_name] = callback
            return callback

        return decorator

    def observe_property(self, name, callback):
        self.observers.setdefault(name, []).append(callback)

    def loadfile(self, *_args, **_kwargs):
        self.core_idle = False

    def stop(self):
        self.core_idle = True

    def __setitem__(self, key, value):
        self.option_sets.append((key, value))

    def __getitem__(self, key):
        return ""

    def report_metadata(self, value):
        for callback in self.observers.get(METADATA_PROPERTY, []):
            callback(METADATA_PROPERTY, value)


class MPVPlayerSkipSilenceTests(unittest.TestCase):
    def setUp(self):
        self._previous_module = mpv_backend._mpv_module
        self.core = _FakeCore()
        mpv_backend._mpv_module = SimpleNamespace(MPV=lambda **_kwargs: self.core, MpvEventEndFile=None)
        self.player = mpv_backend.MPVPlayer(video_output_enabled=False)
        self.player.set_media(mpv_backend.MPVMedia(path="podcast.mp3"))

    def tearDown(self):
        mpv_backend._mpv_module = self._previous_module

    def _enable(self, chain=None):
        self.player.set_audio_filters(chain or build_silence_detect_filter(True))

    def test_the_player_watches_the_detector_metadata(self):
        self.assertIn(METADATA_PROPERTY, self.core.observers)

    def test_a_silence_is_played_fast_and_the_chosen_speed_comes_back(self):
        self._enable()
        self.player.set_rate(1.25)

        self.core.report_metadata(SILENCE_STARTED)
        self.assertEqual(self.core.speed, SKIP_SPEED)
        self.assertTrue(self.player.is_skipping_silence())
        # Announcements and the rate controls keep seeing the chosen speed.
        self.assertEqual(self.player.get_rate(), 1.25)

        self.core.report_metadata(SILENCE_ENDED)
        self.assertEqual(self.core.speed, 1.25)
        self.assertFalse(self.player.is_skipping_silence())

    def test_changing_the_speed_during_a_silence_takes_effect_when_it_ends(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.player.set_rate(1.5)
        self.assertEqual(self.core.speed, SKIP_SPEED)

        self.core.report_metadata(SILENCE_ENDED)
        self.assertEqual(self.core.speed, 1.5)

    def test_without_the_detector_in_the_chain_nothing_is_skipped(self):
        self.player.set_audio_filters("lavfi=[dynaudnorm]")

        self.core.report_metadata(SILENCE_STARTED)

        self.assertEqual(self.core.speed, 1.0)

    def test_removing_the_detector_ends_a_skip_in_progress(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.player.set_audio_filters("")

        self.assertEqual(self.core.speed, 1.0)

    def test_a_live_broadcast_is_never_sped_up(self):
        self.player.set_media(mpv_backend.MPVMedia(path="https://radio.example/stream", is_live=True))
        self._enable()

        self.core.report_metadata(SILENCE_STARTED)

        self.assertEqual(self.core.speed, 1.0)

    def test_a_seek_ends_the_skip_and_ignores_the_old_report(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.core.callbacks["seek"](None)
        self.assertEqual(self.core.speed, 1.0)
        self.core.report_metadata(None)
        self.core.report_metadata(dict(SILENCE_STARTED))
        self.assertEqual(self.core.speed, 1.0)

    def test_a_new_file_ends_the_skip(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.core.callbacks["start-file"](None)

        self.assertEqual(self.core.speed, 1.0)

    def test_suspending_ends_the_skip_until_it_is_resumed(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.player.set_silence_skip_suspended(True)
        self.assertEqual(self.core.speed, 1.0)
        self.core.report_metadata(NEXT_SILENCE)
        self.assertEqual(self.core.speed, 1.0)

        self.player.set_silence_skip_suspended(False)
        self.core.report_metadata(SILENCE_ENDED)
        self.core.report_metadata(dict(NEXT_SILENCE, **{"lavfi.silence_start": "20"}))
        self.assertEqual(self.core.speed, SKIP_SPEED)

    def test_the_detector_label_alone_does_not_rewrite_the_same_chain(self):
        chain = f"lavfi=[dynaudnorm],{build_silence_detect_filter(True)}"
        self.player.set_audio_filters(chain)
        self.player.set_audio_filters(chain)

        self.assertEqual([value for key, value in self.core.option_sets if key == "af"], [chain])

    def test_a_chain_with_the_autodj_label_is_still_written_again(self):
        chain = f"@autodj_mix:lavfi=[equalizer=f=80:g=0],{build_silence_detect_filter(True)}"
        self.player.set_audio_filters(chain)
        self.player.set_audio_filters(chain)

        self.assertEqual([value for key, value in self.core.option_sets if key == "af"], [chain, chain])


    def test_a_video_is_not_sped_up(self):
        self.core.track_list = [{"type": "video", "id": 1}, {"type": "audio", "id": 1}]
        self._enable()

        self.core.report_metadata(SILENCE_STARTED)

        self.assertEqual(self.core.speed, 1.0)

    def test_an_album_cover_does_not_count_as_video(self):
        self.core.track_list = [{"type": "video", "id": 1, "albumart": True}, {"type": "audio", "id": 1}]
        self._enable()

        self.core.report_metadata(SILENCE_STARTED)

        self.assertEqual(self.core.speed, SKIP_SPEED)

    def test_a_stream_without_duration_is_not_sped_up_even_if_not_marked_live(self):
        self.core.duration = None
        self._enable()

        self.core.report_metadata(SILENCE_STARTED)

        self.assertEqual(self.core.speed, 1.0)

    def test_the_kind_of_media_is_read_again_for_the_next_file(self):
        self.core.track_list = [{"type": "video", "id": 1}, {"type": "audio", "id": 1}]
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)
        self.assertEqual(self.core.speed, 1.0)

        self.core.callbacks["start-file"](None)
        self.core.track_list = [{"type": "audio", "id": 1}]
        self.core.report_metadata(NEXT_SILENCE)

        self.assertEqual(self.core.speed, SKIP_SPEED)

    def test_holding_near_the_end_ends_the_skip_and_the_next_file_releases_it(self):
        self._enable()
        self.core.report_metadata(SILENCE_STARTED)

        self.player.set_silence_skip_held(True)
        self.assertEqual(self.core.speed, 1.0)
        self.core.report_metadata(NEXT_SILENCE)
        self.assertEqual(self.core.speed, 1.0)

        self.core.callbacks["start-file"](None)
        self.core.report_metadata(dict(NEXT_SILENCE, **{"lavfi.silence_start": "20"}))
        self.assertEqual(self.core.speed, SKIP_SPEED)


class _RecordingPlayer:
    def __init__(self):
        self.filters = None
        self.suspended = []

    def set_audio_filters(self, chain):
        self.filters = chain

    def set_silence_skip_suspended(self, suspended):
        self.suspended.append(suspended)


class FrameChainTests(unittest.TestCase):
    def _frame(self, *, skip_silence, pitch=0):
        class Frame(PlayerBackendMixin):
            pass

        frame = Frame()
        frame.settings = SimpleNamespace(audio_skip_silence_enabled=skip_silence)
        frame.current_pitch_semitones = pitch
        return frame

    def test_the_detector_closes_the_chain_after_autodj_and_pitch(self):
        frame = self._frame(skip_silence=True, pitch=2)
        player = _RecordingPlayer()

        frame._apply_audio_filter_chain_to_player(player, "lavfi=[dynaudnorm]", ("equalizer=f=80:g=0",))

        parts = player.filters.split(",")
        self.assertTrue(player.filters.startswith("lavfi=[dynaudnorm]"))
        self.assertLess(player.filters.index("@autodj_mix:"), player.filters.index("rubberband="))
        self.assertEqual(parts[-1], build_silence_detect_filter(True))

    def test_no_detector_when_the_option_is_off(self):
        frame = self._frame(skip_silence=False)
        player = _RecordingPlayer()

        frame._apply_audio_filter_chain_to_player(player, "lavfi=[dynaudnorm]")

        self.assertEqual(player.filters, "lavfi=[dynaudnorm]")



class _HoldPlayer:
    def __init__(self, time_ms, length_ms):
        self.time_ms = time_ms
        self.length_ms = length_ms
        self.held = []

    def get_time(self):
        return self.time_ms

    def get_length(self):
        return self.length_ms

    def set_silence_skip_held(self, held):
        self.held.append(held)


class TransitionHoldTests(unittest.TestCase):
    """Perto do fim de uma faixa com crossfade, o pular silêncio fica segurado."""

    def _frame(self, *, crossfade_s=4, autodj=False, skip_silence=True, prepared=None):
        from player.frames.playback.crossfade import CrossfadeMixin

        class Frame(CrossfadeMixin):
            pass

        frame = Frame()
        frame._crossfade_state = None
        frame.settings = SimpleNamespace(audio_skip_silence_enabled=skip_silence, crossfade_seconds=crossfade_s)
        state = SimpleNamespace(is_folder_tab=False, current_media_path="a.mp3")
        frame._get_active_playlist_state = lambda: state
        frame._effective_autodj_settings = lambda _state=None: SimpleNamespace(
            crossfade_seconds=crossfade_s, enabled=autodj
        )
        frame._autodj_enabled_for = lambda _state=None: autodj
        frame._prepared_autodj_transition = lambda _state: prepared
        return frame

    def test_far_from_the_end_nothing_is_held(self):
        frame = self._frame()
        frame.player = _HoldPlayer(10_000, 300_000)

        self.assertFalse(frame._update_silence_skip_transition_hold())
        self.assertEqual(frame.player.held, [False])

    def test_inside_the_crossfade_window_and_margin_it_is_held(self):
        frame = self._frame(crossfade_s=4)
        window = 4000 + frame._crossfade_startup_headroom_ms() + frame._SILENCE_HOLD_MARGIN_MS
        frame.player = _HoldPlayer(300_000 - window + 100, 300_000)

        self.assertTrue(frame._update_silence_skip_transition_hold())

    def test_without_crossfade_or_autodj_nothing_is_held(self):
        frame = self._frame(crossfade_s=0)
        frame.player = _HoldPlayer(299_000, 300_000)

        self.assertFalse(frame._update_silence_skip_transition_hold())

    def test_a_playlist_with_autodj_holds_before_its_plan_is_ready(self):
        frame = self._frame(crossfade_s=0, autodj=True)
        frame.player = _HoldPlayer(280_000, 300_000)

        self.assertTrue(frame._update_silence_skip_transition_hold())

    def test_a_ready_autodj_plan_holds_from_its_preload_point(self):
        plan = SimpleNamespace(outgoing_start_ms=200_000, outgoing_end_ms=216_000, fallback_crossfade=False)
        prepared = {"plan": plan, "pair": ("a.mp3", "b.mp3"), "outgoing": "a.mp3"}
        frame = self._frame(crossfade_s=0, autodj=True, prepared=prepared)
        lead = frame._autodj_preload_lead_ms("b.mp3")

        frame.player = _HoldPlayer(200_000 - lead - frame._SILENCE_HOLD_MARGIN_MS - 500, 300_000)
        self.assertFalse(frame._update_silence_skip_transition_hold())
        frame.player = _HoldPlayer(200_000 - lead - frame._SILENCE_HOLD_MARGIN_MS + 500, 300_000)
        self.assertTrue(frame._update_silence_skip_transition_hold())

    def test_with_the_option_off_the_player_is_left_alone(self):
        frame = self._frame(skip_silence=False)
        frame.player = _HoldPlayer(299_000, 300_000)

        self.assertFalse(frame._update_silence_skip_transition_hold())
        self.assertEqual(frame.player.held, [])


if __name__ == "__main__":
    unittest.main()
