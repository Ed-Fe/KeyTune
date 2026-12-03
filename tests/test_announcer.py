"""Locutor: frases, escolha da voz, rampa de volume e cancelamento."""

import array
import io
import pathlib
import sys
import threading
import unittest
import wave
from types import SimpleNamespace
from unittest.mock import patch

SRC_ROOT = pathlib.Path(__file__).resolve().parents[1] / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.announcer.duck import DUCK_GAIN, DuckRamp, ramp_levels
from player.announcer.phrases import announcement_text
from player.announcer.service import Announcer
from player.announcer.voices import Voice, pick_voice, polish
from player.frames.playback.announcer import AnnouncerMixin, split_artist_and_title
from player.frames.playback.monitor import playback_output_volume
from player.preferences import AppSettings

MARIA = Voice("maria", "Microsoft Maria", "pt")
DANIEL = Voice("daniel", "Microsoft Daniel", "pt")
DAVID = Voice("david", "Microsoft David", "en")


class PhraseTests(unittest.TestCase):
    def test_phrases_name_the_track_and_the_artist_when_there_is_one(self):
        for variant in range(4):
            text = announcement_text("Oceano", "Djavan", variant)
            self.assertIn("Oceano", text)
            self.assertIn("Djavan", text)
            self.assertIn("Oceano", announcement_text("Oceano", "", variant))
        self.assertEqual(announcement_text("  ", "Djavan"), "")

    def test_the_file_name_gives_artist_and_title(self):
        self.assertEqual(split_artist_and_title("Djavan - Oceano"), ("Oceano", "Djavan"))
        self.assertEqual(split_artist_and_title("gravação 01"), ("gravação 01", ""))


class VoiceTests(unittest.TestCase):
    def test_the_automatic_voice_follows_the_language_and_avoids_maria(self):
        voices = [DAVID, MARIA, DANIEL]
        self.assertIs(pick_voice(voices, "", "pt_BR"), DANIEL)
        self.assertIs(pick_voice(voices, "", "en"), DAVID)
        self.assertIs(pick_voice([DAVID, MARIA], "", "pt_BR"), MARIA)
        self.assertIsNone(pick_voice([], "", "pt_BR"))

    def test_the_chosen_voice_wins_and_a_missing_one_falls_back(self):
        self.assertIs(pick_voice([DAVID, MARIA, DANIEL], "maria", "en"), MARIA)
        self.assertIs(pick_voice([DAVID, MARIA, DANIEL], "removida", "pt_BR"), DANIEL)

    def test_the_speech_is_trimmed_levelled_and_faded(self):
        pcm = array.array("h", [0] * 22050 + [8000, -8000] * 11025 + [0] * 22050).tobytes()
        with wave.open(io.BytesIO(polish(pcm, 100))) as handle:
            samples = array.array("h", handle.readframes(handle.getnframes()))
        self.assertLess(len(samples), 22050 * 1.2)
        self.assertAlmostEqual(max(samples), 23000, delta=200)
        self.assertLess(abs(samples[0]), 500)
        self.assertLess(abs(samples[-1]), 500)
        self.assertIsNone(polish(bytes(1000), 100))

    def test_the_choices_survive_saving_and_bad_values_fall_back(self):
        settings = AppSettings(announcer_engine="sapi5", announcer_voice_id="maria", announcer_rate=4, announcer_volume=50)
        restored = AppSettings.from_dict(settings.to_dict())
        self.assertEqual(
            (restored.announcer_engine, restored.announcer_voice_id, restored.announcer_rate, restored.announcer_volume),
            ("sapi5", "maria", 4, 50),
        )
        broken = AppSettings.from_dict({"announcer_engine": "x", "announcer_rate": 99, "announcer_volume": "y"})
        self.assertEqual((broken.announcer_engine, broken.announcer_rate, broken.announcer_volume), ("onecore", 10, 80))


class RampTests(unittest.TestCase):
    def test_no_step_is_a_jump(self):
        levels = [1.0, *ramp_levels(1.0, DUCK_GAIN, 900)]
        self.assertEqual(levels[-1], DUCK_GAIN)
        self.assertLess(max(abs(a - b) for a, b in zip(levels, levels[1:])), 0.03)

    def test_a_frozen_ramp_stays_put_until_reset(self):
        gains = []
        ramp = DuckRamp(gains.append, lambda _seconds: None)
        ramp.to(DUCK_GAIN, 900)
        ramp.freeze()
        ramp.to(1.0, 900)
        self.assertEqual(gains[-1], DUCK_GAIN)
        ramp.reset()
        self.assertEqual(ramp.gain, 1.0)

    def test_the_gain_applies_over_the_volume_the_user_chose(self):
        frame = SimpleNamespace(settings=AppSettings(), current_volume=80)
        self.assertEqual(playback_output_volume(frame), 80)
        frame._announcer_gain = 0.5
        self.assertEqual(playback_output_volume(frame), 40)
        self.assertEqual(frame.current_volume, 80)


class AnnouncerTests(unittest.TestCase):
    def setUp(self):
        self.gains = []
        self.playing = threading.Event()
        self.release = threading.Event()
        self.restored = threading.Event()
        self.addCleanup(self.release.set)

    def _set_gain(self, gain):
        self.gains.append(gain)
        if gain == 1.0:
            self.restored.set()

    def _announcer(self):
        return Announcer(self._set_gain, sleep=lambda _seconds: None)

    def _prepare(self, _text):
        def speak(is_cancelled):
            self.playing.set()
            while not is_cancelled() and not self.release.wait(0.005):
                pass

        return speak

    def test_the_music_drops_before_the_voice_and_comes_back(self):
        self._announcer().announce("Oceano", "Djavan", self._prepare)
        self.assertTrue(self.playing.wait(2))
        self.assertEqual(self.gains[-1], DUCK_GAIN)
        self.release.set()
        self.assertTrue(self.restored.wait(2))

    def test_cancelling_stops_the_voice_and_restores_the_music(self):
        announcer = self._announcer()
        announcer.announce("Oceano", "", self._prepare)
        self.assertTrue(self.playing.wait(2))
        announcer.cancel()
        self.assertTrue(self.restored.wait(2))

    def test_without_a_voice_the_music_is_left_alone(self):
        done = threading.Event()
        self._announcer().announce("Oceano", "", lambda _text: done.set())
        self.assertTrue(done.wait(2))
        self.assertEqual(self.gains, [])


class SpeechOutputTests(unittest.TestCase):
    def _frame(self, **settings):
        frame = AnnouncerMixin()
        frame.settings = AppSettings(**settings)
        frame._current_audio_output_device_id = lambda: "wasapi/fone"
        return frame

    def test_the_voice_goes_to_the_device_in_use(self):
        with patch("player.frames.playback.announcer.prepare_voice") as prepare_voice:
            self._frame()._announcer_speech()("Oceano")
        self.assertEqual(prepare_voice.call_args.args, ("Oceano", "wasapi/fone"))


class CrossfadeAnnouncementTests(unittest.TestCase):
    """Com crossfade, o locutor espera a transição acabar para abaixar a música e falar."""

    def _frame(self, *, playing=True, current="b.mp3"):
        from player.frames.playback.crossfade import CrossfadeMixin

        class Frame(AnnouncerMixin, CrossfadeMixin):
            pass

        frame = Frame()
        frame.settings = SimpleNamespace(announcer_mode_enabled=True)
        frame.announced = []
        frame.cancelled = []
        frame._track_announcer = SimpleNamespace(
            announce=lambda title, artist, _prepare: frame.announced.append((title, artist)),
            cancel=lambda: frame.cancelled.append(True),
            reset=lambda: None,
        )
        frame._announcer_speech = lambda: None
        frame._media_label = lambda path: f"Artista - {path}"
        frame.state = SimpleNamespace(current_media_path=current, playback_gain_db=0.0)
        frame._get_active_playlist_state = lambda: frame.state
        frame._media_paths_match = lambda first, second: first == second
        frame.player = SimpleNamespace(is_playing=lambda: playing)
        frame.volume_applied_after = []
        frame._announcer_gain = 0.6
        frame._apply_current_volume = lambda: frame.volume_applied_after.append(
            (list(frame.announced), frame._announcer_gain)
        )
        frame._apply_current_playback_rate = lambda: None
        frame._apply_volume_to_player = lambda *_args: None
        frame._stop_player = lambda *_args, **_kwargs: None
        frame._stop_crossfade_timer = lambda: None
        frame._set_silence_skip_suspended = lambda _suspended: None
        frame._restore_autodj_mix_filters = lambda _state: None
        frame._crossfade_state = {
            "phase": "running",
            "outgoing_key": "a",
            "incoming_key": "b",
            "media_path": "b.mp3",
            "tab_index": 0,
            "started_at": None,
            "duration_ms": 4000,
            "resolved_display_title": "Oceano",
            "resolved_display_artist": "Djavan",
        }
        return frame

    def test_the_incoming_track_is_not_announced_during_the_crossfade(self):
        frame = self._frame()
        frame._maybe_announce_track(
            {"crossfade": True, "media_path": "b.mp3", "resolved_display_title": "Oceano"}
        )
        self.assertEqual(frame.announced, [])
        self.assertEqual(frame.cancelled, [True])

    def test_the_track_is_announced_when_the_crossfade_ends(self):
        frame = self._frame()
        frame._finish_crossfade()
        self.assertEqual(frame.announced, [("Oceano", "Djavan")])
        # A fala começa (e o ganho do locutor volta a 1) antes de o volume ser aplicado.
        self.assertEqual(frame.volume_applied_after, [([("Oceano", "Djavan")], 1.0)])

    def test_without_a_resolved_title_the_playlist_name_is_used(self):
        frame = self._frame()
        frame._crossfade_state["resolved_display_title"] = ""
        frame._crossfade_state["resolved_display_artist"] = ""
        frame._finish_crossfade()
        self.assertEqual(frame.announced, [("b.mp3", "Artista")])

    def test_nothing_is_said_when_playback_stopped_or_the_track_changed(self):
        paused = self._frame(playing=False)
        paused._finish_crossfade()
        changed = self._frame(current="c.mp3")
        changed._finish_crossfade()
        self.assertEqual(paused.announced + changed.announced, [])

    def test_pausing_or_jumping_to_the_end_during_the_crossfade_says_nothing(self):
        frame = self._frame()
        frame._finish_crossfade(announce=False)
        self.assertEqual(frame.announced, [])

    def test_with_the_announcer_off_nothing_is_said(self):
        frame = self._frame()
        frame.settings.announcer_mode_enabled = False
        frame._finish_crossfade()
        self.assertEqual(frame.announced, [])


if __name__ == "__main__":
    unittest.main()
