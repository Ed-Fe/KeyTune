"""A barra de tempo depois de trocar de mídia.

Enquanto a mídia nova abre (o link ainda está sendo resolvido), o player segue
com a anterior: a barra e o atalho que fala o tempo não podem mostrar os números
dela como se fossem da nova.
"""

from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from player.frames.playback.controls import PlaybackControlsMixin
from player.frames.playback.engine import PlaybackEngineMixin
from player.frames.session import FrameSessionMixin


class _Frame(PlaybackEngineMixin, PlaybackControlsMixin, FrameSessionMixin):
    def __init__(self):
        self._playback_request_serial = 0
        self._pending_playback_request_serial = None
        self._active_player_key = "primary"
        self._crossfade_state = None
        self.current_volume = 70
        self.settings = SimpleNamespace(disable_video_output=True)
        self.player = Mock()
        # A mídia anterior, pausada no meio.
        self.player.get_media.return_value = SimpleNamespace(is_live=False)
        self.player.get_time.return_value = 151000
        self.player.get_length.return_value = 245000
        self.player.is_playing.return_value = False
        self.player.is_loading.return_value = False
        self.progress_label = Mock()
        self.progress_gauge = Mock()
        self._maybe_refresh_player_visual_hints = Mock()
        self._announce = Mock()
        self._managed_player = Mock(return_value=self.player)
        self._video_output_enabled = Mock(return_value=False)
        self._player_showed_live_video = Mock(return_value=False)
        self._bind_player_to_window = Mock()
        self._video_output_handle = Mock(return_value=None)
        self._start_media_resolution = Mock()

    def label(self):
        return self.progress_label.SetLabel.call_args.args[0]


class TimeBarAfterMediaSwitchTests(unittest.TestCase):
    def test_previous_media_numbers_are_shown_before_any_switch(self):
        frame = _Frame()

        frame._update_time_bar()

        self.assertEqual(frame.label(), "Tempo: 2:31 / 4:05 (62%)")

    def test_while_the_new_media_opens_the_bar_does_not_show_the_previous_one(self):
        frame = _Frame()
        frame._update_time_bar()

        frame._queue_media_start("https://www.youtube.com/watch?v=abc123DEF45", tab_index=0)
        frame._update_time_bar()

        self.assertEqual(frame.label(), "Tempo: carregando a mídia.")
        frame.progress_gauge.SetValue.assert_called_with(0)

    def test_announced_time_while_the_new_media_opens(self):
        frame = _Frame()
        frame._queue_media_start("b.mp3", tab_index=0)

        frame._announce_playback_time()

        self.assertEqual(frame._announce.call_args.args[0], "A mídia ainda está carregando.")
        frame.player.get_time.assert_not_called()

    def test_the_bar_follows_the_player_again_once_the_media_started(self):
        frame = _Frame()
        request = frame._queue_media_start("b.mp3", tab_index=0)
        frame._update_time_bar()
        self.assertEqual(frame.label(), "Tempo: carregando a mídia.")

        # O worker abriu a mídia nova; o fim do pedido libera a barra.
        frame._pending_playback_request_serial = None
        frame.player.get_time.return_value = 2000
        frame.player.get_length.return_value = 30000
        frame._update_time_bar()

        self.assertEqual(frame.label(), "Tempo: 0:02 / 0:30 (7%)")
        self.assertEqual(request["serial"], frame._playback_request_serial)

    def test_a_crossfade_keeps_showing_the_track_that_is_still_playing(self):
        # No crossfade a faixa que sai continua tocando no player ativo até a troca.
        frame = _Frame()
        frame._queue_media_start("b.mp3", tab_index=0, player_key="secondary", crossfade=True)

        frame._update_time_bar()

        self.assertEqual(frame.label(), "Tempo: 2:31 / 4:05 (62%)")

    def test_status_shortcut_does_not_give_the_new_media_the_previous_time(self):
        frame = _Frame()
        state = SimpleNamespace(current_media_path="b.mp3", item_count=1, current_index=0)
        frame._get_active_playlist_state = Mock(return_value=state)
        frame._get_tab_state = Mock(return_value=state)
        frame._media_label = Mock(return_value="Faixa nova")
        frame._status_setting_parts = Mock(return_value=[])
        frame._queue_media_start("b.mp3", tab_index=0)

        frame._announce_player_status()

        message = frame._announce.call_args.args[0]
        self.assertIn("A mídia ainda está carregando.", message)
        self.assertNotIn("2:31", message)

    def test_session_capture_keeps_the_new_media_resume_point(self):
        frame = _Frame()
        state = SimpleNamespace(current_media_path="b.mp3", last_position_ms=0, was_playing=True)
        frame._get_active_playlist_index = Mock(return_value=0)
        frame._get_playlist_state = Mock(return_value=state)
        frame._queue_media_start("b.mp3", tab_index=0)

        frame._capture_tab_state(0)

        self.assertEqual(state.last_position_ms, 0)
        self.assertTrue(state.was_playing)

    def test_a_superseded_request_no_longer_counts_as_pending(self):
        frame = _Frame()
        frame._queue_media_start("b.mp3", tab_index=0)
        # Parar ou fechar invalida o pedido sem começar outro.
        frame._next_playback_request_serial()

        self.assertFalse(frame._active_player_start_is_pending())

    def test_the_bar_waits_while_the_player_still_opens_the_file(self):
        # O pedido já foi entregue, mas o MPV ainda não disse que abriu o arquivo.
        frame = _Frame()
        frame.player.is_loading.return_value = True
        frame.player.get_time.return_value = -1
        frame.player.get_length.return_value = -1

        frame._update_time_bar()
        self.assertEqual(frame.label(), "Tempo: carregando a mídia.")

        frame.player.is_loading.return_value = False
        frame.player.get_time.return_value = 2000
        frame.player.get_length.return_value = 30000
        frame._update_time_bar()
        self.assertEqual(frame.label(), "Tempo: 0:02 / 0:30 (7%)")

    def test_status_while_loading_does_not_say_playing_or_paused(self):
        frame = _Frame()
        frame.player.is_playing.return_value = True
        state = SimpleNamespace(current_media_path="b.mp3", item_count=1, current_index=0)
        frame._get_active_playlist_state = Mock(return_value=state)
        frame._get_tab_state = Mock(return_value=state)
        frame._media_label = Mock(return_value="Faixa nova")
        frame._status_setting_parts = Mock(return_value=[])
        frame._radio_now_playing_sentence = Mock(return_value="Na rádio: música anterior.")
        frame._queue_media_start("b.mp3", tab_index=0)

        frame._announce_player_status()

        message = frame._announce.call_args.args[0]
        self.assertTrue(message.startswith("Faixa nova. A mídia ainda está carregando."), message)
        self.assertNotIn("tocando", message)
        self.assertNotIn("Na rádio", message)


if __name__ == "__main__":
    unittest.main()
