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


if __name__ == "__main__":
    unittest.main()
