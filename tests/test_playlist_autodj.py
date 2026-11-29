import pathlib
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.frames.autodj import FrameAutoDJMixin
from player.frames.autodj_playlist import FramePlaylistAutoDJMixin
from player.frames.playback.crossfade import CrossfadeMixin
from player.library.playlist_io import load_playlist_document, load_playlist_entries, save_playlist
from player.playlists import PlaylistAutoDJSettings, PlaylistState, resolve_autodj_settings
from player.playlists.autodj_settings import playlist_autodj_choices
from player.preferences import AppSettings


def _preferences(**overrides):
    values = dict(
        autodj_enabled=True,
        autodj_profile="smooth",
        autodj_beats=16,
        autodj_transition_sounds_enabled=False,
        crossfade_seconds=4,
    )
    values.update(overrides)
    return SimpleNamespace(**values)


class PlaylistAutoDJSettingsTests(unittest.TestCase):
    def test_a_new_playlist_follows_the_preferences(self):
        state = PlaylistState(title="Rock")

        effective = resolve_autodj_settings(_preferences(autodj_profile="party"), state.autodj_settings)

        self.assertTrue(state.autodj_settings.follows_preferences)
        self.assertFalse(effective.own)
        self.assertEqual((effective.enabled, effective.profile, effective.beats), (True, "party", 16))
        self.assertEqual(effective.crossfade_seconds, 4)

    def test_what_the_playlist_sets_wins_and_the_rest_comes_from_the_preferences(self):
        own = PlaylistAutoDJSettings(enabled=False, beats=32, crossfade_seconds=8)

        effective = resolve_autodj_settings(_preferences(autodj_profile="electronic"), own)

        self.assertTrue(effective.own)
        self.assertFalse(effective.enabled)
        self.assertEqual(effective.profile, "electronic")
        self.assertEqual(effective.beats, 32)
        self.assertEqual(effective.crossfade_seconds, 8)

    def test_a_playlist_can_turn_it_on_with_the_preferences_off(self):
        effective = resolve_autodj_settings(_preferences(autodj_enabled=False), PlaylistAutoDJSettings(enabled=True))

        self.assertTrue(effective.enabled)

    def test_the_choice_survives_the_session(self):
        state = PlaylistState(title="Festa")
        state.autodj_settings = PlaylistAutoDJSettings(enabled=True, profile="party", transition_sounds=True)

        restored = PlaylistState.from_dict(state.to_dict())

        self.assertEqual(restored.autodj_settings, state.autodj_settings)

    def test_a_session_saved_before_this_existed_follows_the_preferences(self):
        restored = PlaylistState.from_dict({"title": "Antiga", "items": ["a.mp3"]})

        self.assertTrue(restored.autodj_settings.follows_preferences)

    def test_values_the_app_does_not_know_are_dropped(self):
        settings = PlaylistAutoDJSettings.from_dict(
            {"enabled": "talvez", "profile": "rock", "beats": 12, "crossfade_seconds": 99, "transition_sounds": 1}
        )

        self.assertIsNone(settings.enabled)
        self.assertIsNone(settings.profile)
        self.assertIsNone(settings.beats)
        self.assertEqual(settings.crossfade_seconds, 12)
        self.assertTrue(settings.transition_sounds)

    def test_only_what_was_changed_is_stored(self):
        self.assertEqual(PlaylistAutoDJSettings().to_dict(), {})
        self.assertEqual(PlaylistAutoDJSettings(enabled=False).to_dict(), {"enabled": False})

    def test_the_m3u_line_reads_back_the_same_settings(self):
        settings = PlaylistAutoDJSettings(enabled=True, profile="party", beats=8, transition_sounds=False, crossfade_seconds=0)

        line = settings.to_m3u_directive()

        self.assertTrue(line.startswith("#"))
        self.assertEqual(PlaylistAutoDJSettings.from_m3u_directive(line), settings)
        self.assertEqual(PlaylistAutoDJSettings().to_m3u_directive(), "")
        self.assertIsNone(PlaylistAutoDJSettings.from_m3u_directive("#EXTINF:-1,Música"))

    def test_the_form_starts_with_what_the_preferences_use_now(self):
        choices = playlist_autodj_choices(_preferences(autodj_enabled=False, crossfade_seconds=0))

        for field_choices in choices.values():
            self.assertIsNone(field_choices[0][0])
        self.assertEqual(choices["enabled"][0][1], "Seguir as preferências: desligado")
        self.assertEqual(choices["crossfade_seconds"][0][1], "Seguir as preferências: desligado")
        self.assertEqual(choices["profile"][0][1], "Seguir as preferências: Suave")


class PlaylistFileAutoDJTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        folder = pathlib.Path(self._tmp.name)
        self.track = folder / "faixa.mp3"
        self.track.write_bytes(b"")
        self.playlist_path = str(folder / "lista.m3u8")

    def test_the_saved_playlist_keeps_its_autodj(self):
        settings = PlaylistAutoDJSettings(enabled=False, crossfade_seconds=6)

        save_playlist(self.playlist_path, [str(self.track)], autodj_settings=settings)
        entries, loaded = load_playlist_document(self.playlist_path)

        self.assertEqual(loaded, settings)
        self.assertEqual([path for path, _title in entries], [str(self.track)])
        self.assertEqual(load_playlist_entries(self.playlist_path), entries)

    def test_a_playlist_that_follows_the_preferences_writes_nothing_extra(self):
        save_playlist(self.playlist_path, [str(self.track)], autodj_settings=PlaylistAutoDJSettings())

        with open(self.playlist_path, encoding="utf-8") as playlist_file:
            lines = playlist_file.read().splitlines()

        self.assertEqual(lines[0], "#EXTM3U")
        self.assertFalse(any("KEYTUNE" in line for line in lines))

    def test_an_m3u_from_anywhere_else_follows_the_preferences(self):
        with open(self.playlist_path, "w", encoding="utf-8") as playlist_file:
            playlist_file.write("#EXTM3U\nfaixa.mp3\n")

        _entries, loaded = load_playlist_document(self.playlist_path)

        self.assertTrue(loaded.follows_preferences)


class _Frame(FramePlaylistAutoDJMixin, FrameAutoDJMixin):
    def __init__(self, state, settings=None):
        self.settings = settings or _preferences()
        self.state = state
        self.playlists = [state]
        self._autodj_transition_requests = {}
        self._autodj_session_requests = {}
        self._autodj_session_results = {}
        self._autodj_session_retry_at = {}
        self.announcements = []
        self.discarded = 0

    def _get_active_playlist_state(self):
        return self.state

    def _get_playlist_state(self, _index=None):
        return self.state

    def _announce(self, message, _category=None):
        self.announcements.append(message)

    def _discard_autodj_transition_requests(self, *, keep_pair=None):
        self.discarded += 1

    def _refresh_autodj_menu_state(self):
        pass


def _playing_state(**autodj):
    state = PlaylistState(title="Rock")
    state.set_items(["a.mp3", "b.mp3", "c.mp3"])
    state.autodj_settings = PlaylistAutoDJSettings(**autodj)
    return state


class FramePlaylistAutoDJTests(unittest.TestCase):
    def test_a_playlist_with_autodj_off_does_not_mix_while_the_preferences_have_it_on(self):
        frame = _Frame(_playing_state(enabled=False))

        self.assertIsNone(frame._autodj_transition_pair(frame.state))

    def test_a_playlist_with_autodj_on_mixes_while_the_preferences_have_it_off(self):
        frame = _Frame(_playing_state(enabled=True), _preferences(autodj_enabled=False))

        self.assertEqual(frame._autodj_transition_pair(frame.state), ("a.mp3", "b.mp3"))

    def test_the_prepared_transition_uses_the_profile_and_effects_of_the_playlist(self):
        frame = _Frame(_playing_state(profile="electronic", transition_sounds=True))
        frame._autodj_transition_requests[("a.mp3", "b.mp3")] = {"status": "ready", "plan": SimpleNamespace(beat_count=8)}

        prepared = frame._prepared_autodj_transition(frame.state)

        self.assertEqual(prepared["profile"], "electronic")
        self.assertTrue(prepared["transition_sounds"])

    def test_the_crossfade_follows_the_playlist(self):
        class CrossfadeFrame(CrossfadeMixin, _Frame):
            pass

        frame = CrossfadeFrame(_playing_state(crossfade_seconds=9))
        self.assertEqual(frame._crossfade_duration_ms(), 9000)

        frame.state.autodj_settings = PlaylistAutoDJSettings()
        self.assertEqual(frame._crossfade_duration_ms(), 4000)

    def test_starting_a_session_says_where_to_turn_it_back_on(self):
        frame = _Frame(_playing_state(enabled=False))

        error = frame._autodj_session_start_error(frame.state)

        self.assertIn("desligado nesta playlist", error)

    def test_saving_new_settings_announces_what_the_playlist_uses(self):
        frame = _Frame(_playing_state())
        frame._apply_equalizer_state_to_current_playback = Mock()

        with patch("player.frames.autodj_playlist.autodj_dependencies_available", return_value=True):
            frame._apply_playlist_autodj_settings(frame.state, PlaylistAutoDJSettings(enabled=True, profile="party"))

        self.assertEqual(frame.announcements, ["AutoDJ desta playlist: ligado, perfil Festa, 16 batidas. Crossfade de 4 segundos."])
        self.assertEqual(frame.discarded, 1)
        frame._apply_equalizer_state_to_current_playback.assert_called_once_with(frame.state)

    def test_turning_it_on_without_the_libraries_says_how_to_get_them(self):
        frame = _Frame(_playing_state(), _preferences(autodj_enabled=False))

        with patch("player.frames.autodj_playlist.autodj_dependencies_available", return_value=False):
            frame._apply_playlist_autodj_settings(frame.state, PlaylistAutoDJSettings(enabled=True))

        self.assertIn("Recursos adicionais", frame.announcements[-1])

    def test_going_back_to_the_preferences_is_announced(self):
        frame = _Frame(_playing_state(enabled=False))

        frame._apply_playlist_autodj_settings(frame.state, PlaylistAutoDJSettings())

        self.assertEqual(frame.announcements, ["A playlist Rock segue o AutoDJ das preferências."])

    def test_only_a_playlist_with_its_own_autodj_mentions_it_when_the_tab_changes(self):
        frame = _Frame(_playing_state())
        self.assertEqual(frame._playlist_autodj_tab_note(frame.state), "")

        frame.state.autodj_settings = PlaylistAutoDJSettings(enabled=False, crossfade_seconds=0)
        self.assertEqual(frame._playlist_autodj_tab_note(frame.state), "AutoDJ desta playlist: desligado.")

    def test_the_menu_toggle_mentions_a_playlist_that_keeps_its_own(self):
        frame = _Frame(_playing_state(enabled=True), AppSettings(autodj_enabled=True))
        frame._save_settings = Mock()

        frame.on_toggle_autodj(None)

        self.assertFalse(frame.settings.autodj_enabled)
        self.assertEqual(frame.announcements[-1], "AutoDJ desativado. A playlist Rock continua com o AutoDJ ligado.")


if __name__ == "__main__":
    unittest.main()
