"""O comando «Salvar cópia com os efeitos atuais» do lado da janela (precisa do wx)."""

from __future__ import annotations

import os
from pathlib import Path
import sys
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

try:
    import wx  # noqa: F401
except ImportError:  # pragma: no cover - wx ausente fora do Windows
    wx = None

if wx is not None:
    from player.preferences.models import AppSettings
    from player.process_control import CancelToken
    from player.save_copy.dialog import SaveCopyDialog
    from player.save_copy.effects import EffectSnapshot
    from player.frames import save_copy as save_copy_frame
    from player.frames.save_copy import FrameSaveCopyMixin

    class _Frame(FrameSaveCopyMixin):
        def __init__(self, media_path="", snapshot=None):
            self._state = SimpleNamespace(current_media_path=media_path)
            self._snapshot = snapshot or EffectSnapshot()
            self.settings = AppSettings()
            self.announcements = []
            self.statuses = []
            self.saved = 0
            self._initialize_save_copy_state()

        def _get_active_playlist_state(self):
            return self._state

        def _announce(self, message, category=None):
            self.announcements.append(message)

        def _set_status_message(self, message, *, auto_clear_ms=6000):
            self.statuses.append(message)

        def _save_settings(self):
            self.saved += 1
            return True


@unittest.skipIf(wx is None, "wx indisponível")
class SaveCopySourceTests(unittest.TestCase):
    def setUp(self):
        self._temp = tempfile.TemporaryDirectory()
        self.addCleanup(self._temp.cleanup)
        self.dir = Path(self._temp.name)

    def _file(self, name):
        path = self.dir / name
        path.write_bytes(b"x")
        return str(path)

    def test_nothing_open_is_announced(self):
        frame = _Frame("")
        frame.on_save_copy_with_effects()
        self.assertEqual(len(frame.announcements), 1)

    def test_youtube_media_points_to_the_download_shortcut(self):
        frame = _Frame("https://www.youtube.com/watch?v=abc123DEF45")
        self.assertEqual(frame._validated_save_copy_source(), "")
        self.assertIn("Ctrl+Shift+B", frame.announcements[0])

    def test_without_active_effects_the_dialog_still_offers_the_pitch(self):
        frame = _Frame(self._file("faixa.mp3"))
        with patch.object(save_copy_frame, "snapshot_from_frame", return_value=EffectSnapshot()), patch.object(
            frame, "_ask_save_copy_options", return_value=None
        ) as ask:
            frame.on_save_copy_with_effects()
        self.assertEqual(ask.call_args.args[1:], ((), 0))
        self.assertEqual(frame.announcements, [])

    def test_replaygain_on_a_media_without_it_is_not_listed(self):
        frame = _Frame(self._file("faixa.mp3"))
        snapshot = EffectSnapshot(replaygain_mode="track", media_has_replaygain=False)
        with patch.object(save_copy_frame, "snapshot_from_frame", return_value=snapshot), patch.object(
            frame, "_ask_save_copy_options", return_value=None
        ) as ask:
            frame.on_save_copy_with_effects()
        self.assertEqual(ask.call_args.args[1], ())

    def test_the_chosen_effects_and_folder_go_to_the_core(self):
        source = self._file("faixa.mp3")
        frame = _Frame(source)
        snapshot = EffectSnapshot(pitch_semitones=2, compressor_mode="light")
        started = {}
        with patch.object(save_copy_frame, "snapshot_from_frame", return_value=snapshot), patch.object(
            frame, "_ask_save_copy_options", return_value=(2, (), str(self.dir))
        ) as ask, patch.object(frame, "_confirm_save_copy_ffmpeg", return_value=False), patch.object(
            frame, "_start_save_copy", side_effect=lambda *args, **kwargs: started.update(args=args, kwargs=kwargs)
        ):
            frame.on_save_copy_with_effects()
        # O tom não é uma caixa: tem o campo próprio, que começa no do player.
        self.assertEqual(ask.call_args.args[1:], ((("compressor", "Compressor: Leve"),), 2))
        self.assertEqual(started["args"], (source, str(self.dir), snapshot, ("pitch",)))
        self.assertEqual(started["kwargs"], {"install_ffmpeg": False})

    def test_the_pitch_chosen_in_the_dialog_replaces_the_players(self):
        source = self._file("faixa.mp3")
        frame = _Frame(source)
        started = {}
        with patch.object(
            save_copy_frame, "snapshot_from_frame", return_value=EffectSnapshot(pitch_semitones=2, normalization=True)
        ), patch.object(
            frame, "_ask_save_copy_options", return_value=(-3, ("normalization",), str(self.dir))
        ), patch.object(frame, "_confirm_save_copy_ffmpeg", return_value=False), patch.object(
            frame, "_start_save_copy", side_effect=lambda *args, **kwargs: started.update(args=args)
        ):
            frame.on_save_copy_with_effects()
        _source, _folder, snapshot, selected = started["args"]
        self.assertEqual(snapshot.pitch_semitones, -3)
        self.assertEqual(selected, ("pitch", "normalization"))

    def test_pitch_back_at_zero_leaves_it_out(self):
        source = self._file("faixa.mp3")
        frame = _Frame(source)
        started = {}
        with patch.object(
            save_copy_frame, "snapshot_from_frame", return_value=EffectSnapshot(pitch_semitones=2, normalization=True)
        ), patch.object(
            frame, "_ask_save_copy_options", return_value=(0, ("normalization",), str(self.dir))
        ), patch.object(frame, "_confirm_save_copy_ffmpeg", return_value=False), patch.object(
            frame, "_start_save_copy", side_effect=lambda *args, **kwargs: started.update(args=args)
        ):
            frame.on_save_copy_with_effects()
        self.assertEqual(started["args"][3], ("normalization",))


@unittest.skipIf(wx is None, "wx indisponível")
class SaveCopyOutcomeTests(unittest.TestCase):
    def setUp(self):
        self.frame = _Frame()
        self.token = CancelToken()
        self.frame._save_copy_token = self.token

    def test_success_announces_the_file_name(self):
        self.frame._on_save_copy_finished(self.token, os.path.join("saida", "faixa (tom +2).mp3"))
        self.assertEqual(self.frame.announcements[-1], "Cópia salva: faixa (tom +2).mp3.")
        self.assertFalse(self.frame._save_copy_in_progress())

    def test_failure_carries_the_core_message(self):
        self.frame._on_save_copy_failed(self.token, "O FFmpeg encontrado em C:\\ff é antigo demais.")
        self.assertIn("antigo demais", self.frame.announcements[-1])
        self.assertFalse(self.frame._save_copy_in_progress())

    def test_a_running_copy_offers_to_cancel(self):
        self.frame._save_copy_percent = 40
        with patch.object(save_copy_frame.wx, "MessageBox", return_value=save_copy_frame.wx.YES) as message_box:
            self.frame.on_save_copy_with_effects()
        self.assertIn("40%", message_box.call_args.args[0])
        self.assertTrue(self.token.cancelled)

    def test_shutdown_cancels_a_running_copy(self):
        self.frame._begin_save_copy_shutdown()
        self.assertTrue(self.token.cancelled)

    def test_shutdown_waits_for_the_copy_to_clean_up(self):
        cleaned = threading.Event()

        def worker():
            # A cópia de verdade apaga o temporário assim que o FFmpeg morre.
            self.token.event.wait(5)
            cleaned.set()

        thread = threading.Thread(target=worker, daemon=True)
        self.frame._save_copy_thread = thread
        thread.start()
        # O começo só cancela; a espera fica para depois de gravar a sessão.
        with patch.object(thread, "join", wraps=thread.join) as join:
            self.frame._begin_save_copy_shutdown()
            join.assert_not_called()
            self.frame._finish_save_copy_shutdown()
            join.assert_called_once()
        self.assertTrue(cleaned.is_set())
        self.assertFalse(thread.is_alive())

    def test_finishing_the_shutdown_without_a_copy_does_nothing(self):
        self.frame._save_copy_thread = None
        self.frame._finish_save_copy_shutdown()


@unittest.skipIf(wx is None, "wx indisponível")
class SaveCopyDialogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._app = wx.App.Get() or wx.App()

    def _dialog(self, settings=None, pitch=2):
        dialog = SaveCopyDialog(
            None,
            "C:\\m\\faixa.mp3",
            [("speed", "Velocidade: 1,25x"), ("equalizer", "Equalizador: Rock & Pop")],
            pitch_semitones=pitch,
            settings=settings or AppSettings(),
        )
        self.addCleanup(dialog.Destroy)
        return dialog

    def test_every_effect_starts_checked_inside_the_group(self):
        dialog = self._dialog()
        self.assertEqual(dialog.selected_effects(), ("speed", "equalizer"))
        self.assertEqual(dialog.effect_checkboxes[1].GetLabel(), "Equalizador: Rock && Pop")
        for checkbox in dialog.effect_checkboxes:
            self.assertIsInstance(checkbox.GetParent(), wx.StaticBox)
        self.assertEqual(dialog.output_directory(), "C:\\m")

    def test_the_pitch_starts_at_the_players_and_stays_in_range(self):
        dialog = self._dialog(pitch=2)
        self.assertEqual(dialog.selected_pitch(), 2)
        self.assertIsInstance(dialog.pitch_ctrl.GetParent(), wx.StaticBox)
        self.assertEqual((dialog.pitch_ctrl.GetMin(), dialog.pitch_ctrl.GetMax()), (-12, 12))
        self.assertEqual(self._dialog(pitch=30).selected_pitch(), 12)

    def test_a_changed_pitch_alone_is_enough_to_save(self):
        dialog = self._dialog(pitch=0)
        for checkbox in dialog.effect_checkboxes:
            checkbox.SetValue(False)
        dialog.pitch_ctrl.SetValue(-3)
        with patch.object(dialog, "EndModal") as end_modal, patch("wx.MessageBox") as message_box:
            dialog._on_confirm(None)
        message_box.assert_not_called()
        end_modal.assert_called_once_with(wx.ID_OK)

    def test_saving_with_nothing_checked_always_warns(self):
        # Uma caixa, e não um aviso falado que some com os avisos de erro desligados.
        dialog = self._dialog(pitch=0)
        for checkbox in dialog.effect_checkboxes:
            checkbox.SetValue(False)
        with patch.object(dialog, "EndModal") as end_modal, patch("wx.MessageBox") as message_box:
            dialog._on_confirm(None)
        end_modal.assert_not_called()
        message_box.assert_called_once()
        self.assertIn("pelo menos um efeito", message_box.call_args.args[0])

    def test_the_last_destination_comes_back(self):
        settings = AppSettings(save_copy_same_folder=False, save_copy_directory="D:\\Copias")
        dialog = self._dialog(settings)
        self.assertEqual(dialog.output_directory(), "D:\\Copias")

        dialog.destination_choice.SetSelection(0)
        dialog.store_choices(settings)
        self.assertTrue(settings.save_copy_same_folder)
        self.assertEqual(settings.save_copy_directory, "D:\\Copias")

    def test_the_destination_survives_a_settings_round_trip(self):
        settings = AppSettings(save_copy_same_folder=False, save_copy_directory="D:\\Copias")
        restored = AppSettings.from_dict(settings.to_dict())
        self.assertFalse(restored.save_copy_same_folder)
        self.assertEqual(restored.save_copy_directory, "D:\\Copias")


if __name__ == "__main__":
    unittest.main()
