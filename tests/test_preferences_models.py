from __future__ import annotations

import pathlib
import sys
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.preferences.models import AppSettings


class AppSettingsTests(unittest.TestCase):
    def test_audio_output_device_id_round_trips(self):
        settings = AppSettings(audio_output_device_id="wasapi/{device-1}")

        payload = settings.to_dict()
        restored_settings = AppSettings.from_dict(payload)

        self.assertEqual(payload["audio_output_device_id"], "wasapi/{device-1}")
        self.assertEqual(restored_settings.audio_output_device_id, "wasapi/{device-1}")

    def test_generic_audio_backend_is_not_persisted_as_device(self):
        settings = AppSettings(audio_output_device_id="openal")

        payload = settings.to_dict()
        restored_settings = AppSettings.from_dict(payload)

        self.assertEqual(payload["audio_output_device_id"], "")
        self.assertEqual(restored_settings.audio_output_device_id, "")

    def test_youtube_music_dependency_settings_round_trip(self):
        settings = AppSettings(
            youtube_music_manage_dependencies=True,
            youtube_music_auto_update_dependencies=False,
            youtube_music_dependency_update_interval_hours=48,
            youtube_music_dependency_last_auto_update_epoch=1700000000,
        )

        payload = settings.to_dict()
        restored_settings = AppSettings.from_dict(payload)

        self.assertTrue(payload["youtube_music_manage_dependencies"])
        self.assertFalse(payload["youtube_music_auto_update_dependencies"])
        self.assertEqual(payload["youtube_music_dependency_update_interval_hours"], 48)
        self.assertEqual(payload["youtube_music_dependency_last_auto_update_epoch"], 1700000000)
        self.assertTrue(restored_settings.youtube_music_manage_dependencies)
        self.assertFalse(restored_settings.youtube_music_auto_update_dependencies)
        self.assertEqual(restored_settings.youtube_music_dependency_update_interval_hours, 48)
        self.assertEqual(restored_settings.youtube_music_dependency_last_auto_update_epoch, 1700000000)
        self.assertTrue(restored_settings.youtube_music_use_youtubejs)

    def test_optional_resource_defaults_do_not_enable_downloads_for_old_settings(self):
        new_settings = AppSettings()
        old_settings = AppSettings.from_dict({"autodj_enabled": True})

        self.assertTrue(new_settings.youtube_music_use_youtubejs)
        self.assertFalse(old_settings.youtube_music_use_youtubejs)
        self.assertFalse(old_settings.autodj_enabled)
        self.assertFalse(old_settings.autodj_optional_resources_confirmed)

    def test_youtube_music_dependency_settings_are_clamped(self):
        restored_settings = AppSettings.from_dict(
            {
                "youtube_music_dependency_update_interval_hours": 0,
                "youtube_music_dependency_last_auto_update_epoch": -20,
            }
        )

        self.assertEqual(restored_settings.youtube_music_dependency_update_interval_hours, 1)
        self.assertEqual(restored_settings.youtube_music_dependency_last_auto_update_epoch, 0)

    def test_autodj_settings_round_trip_and_reject_invalid_choices(self):
        settings = AppSettings(
            autodj_enabled=True,
            autodj_optional_resources_confirmed=True,
            autodj_transition_sounds_enabled=True,
            autodj_profile="electronic",
            autodj_beats=32,
        )

        restored_settings = AppSettings.from_dict(settings.to_dict())

        self.assertTrue(restored_settings.autodj_enabled)
        self.assertTrue(restored_settings.autodj_optional_resources_confirmed)
        self.assertTrue(restored_settings.autodj_transition_sounds_enabled)
        self.assertEqual(restored_settings.autodj_profile, "electronic")
        self.assertEqual(restored_settings.autodj_beats, 32)

        invalid_settings = AppSettings.from_dict(
            {
                "autodj_enabled": True,
                "autodj_optional_resources_confirmed": True,
                "autodj_profile": "aggressive",
                "autodj_beats": 12,
            }
        )
        self.assertTrue(invalid_settings.autodj_enabled)
        self.assertEqual(invalid_settings.autodj_profile, "smooth")
        self.assertEqual(invalid_settings.autodj_beats, 16)

    def test_smart_library_settings_round_trip(self):
        settings = AppSettings(
            smart_library_enabled=False,
            smart_library_index_opened_folders=False,
            smart_library_history_enabled=False,
            smart_library_history_limit=1200,
            smart_library_resume_enabled=False,
            smart_library_resume_minimum_minutes=25,
            smart_library_resume_edge_seconds=45,
            smart_library_cache_limit=9000,
            smart_library_indexed_folders=["C:\\Musica", "  ", "D:\\Podcasts"],
        )

        restored_settings = AppSettings.from_dict(settings.to_dict())

        self.assertFalse(restored_settings.smart_library_enabled)
        self.assertFalse(restored_settings.smart_library_index_opened_folders)
        self.assertFalse(restored_settings.smart_library_history_enabled)
        self.assertEqual(restored_settings.smart_library_history_limit, 1200)
        self.assertFalse(restored_settings.smart_library_resume_enabled)
        self.assertEqual(restored_settings.smart_library_resume_minimum_minutes, 25)
        self.assertEqual(restored_settings.smart_library_resume_edge_seconds, 45)
        self.assertEqual(restored_settings.smart_library_cache_limit, 9000)
        self.assertEqual(restored_settings.smart_library_indexed_folders, ["C:\\Musica", "D:\\Podcasts"])

    def test_smart_library_numbers_are_clamped(self):
        restored_settings = AppSettings.from_dict(
            {
                "smart_library_history_limit": 3,
                "smart_library_resume_minimum_minutes": 0,
                "smart_library_resume_edge_seconds": 9000,
                "smart_library_cache_limit": 1,
            }
        )

        self.assertEqual(restored_settings.smart_library_history_limit, 50)
        self.assertEqual(restored_settings.smart_library_resume_minimum_minutes, 1)
        self.assertEqual(restored_settings.smart_library_resume_edge_seconds, 300)
        self.assertEqual(restored_settings.smart_library_cache_limit, 100)

    def test_smart_library_resume_windows_are_exposed_in_milliseconds(self):
        settings = AppSettings(
            smart_library_resume_minimum_minutes=10,
            smart_library_resume_edge_seconds=30,
        )

        self.assertEqual(settings.smart_library_resume_minimum_ms, 600000)
        self.assertEqual(settings.smart_library_resume_edge_ms, 30000)

    def test_smart_library_defaults_survive_an_old_settings_file(self):
        restored_settings = AppSettings.from_dict({"default_volume": 70})

        self.assertTrue(restored_settings.smart_library_enabled)
        self.assertTrue(restored_settings.smart_library_history_enabled)
        self.assertTrue(restored_settings.smart_library_resume_enabled)
        self.assertEqual(restored_settings.smart_library_indexed_folders, [])

    def test_download_defaults_survive_an_old_settings_file(self):
        restored_settings = AppSettings.from_dict({"default_volume": 70})

        self.assertEqual(restored_settings.download_kind, "audio")
        self.assertEqual(restored_settings.download_audio_quality, "original")
        self.assertEqual(restored_settings.download_video_quality, "best")
        self.assertEqual(restored_settings.download_sample_rate, 0)
        self.assertEqual(restored_settings.download_directory, "")
        self.assertTrue(restored_settings.download_always_ask)
        self.assertTrue(restored_settings.download_number_playlist)
        self.assertEqual(restored_settings.download_name_pattern, "")

    def test_invalid_download_name_pattern_is_ignored_in_preferences(self):
        restored = AppSettings.from_dict({"download_name_pattern": "../{title}", "download_number_playlist": "no"})
        self.assertEqual(restored.download_name_pattern, "")
        self.assertTrue(restored.download_number_playlist)

    def test_download_settings_round_trip(self):
        settings = AppSettings(
            download_kind="video",
            download_audio_quality="mp3_256",
            download_video_quality="720",
            download_sample_rate=48000,
            download_directory="D:\\Downloads",
            download_always_ask=False,
            download_number_playlist=False,
            download_name_pattern="{número} - {título}",
        )

        restored_settings = AppSettings.from_dict(settings.to_dict())

        self.assertEqual(restored_settings.download_kind, "video")
        self.assertEqual(restored_settings.download_audio_quality, "mp3_256")
        self.assertEqual(restored_settings.download_video_quality, "720")
        self.assertEqual(restored_settings.download_sample_rate, 48000)
        self.assertEqual(restored_settings.download_directory, "D:\\Downloads")
        self.assertFalse(restored_settings.download_always_ask)
        self.assertFalse(restored_settings.download_number_playlist)
        self.assertEqual(restored_settings.download_name_pattern, "{número} - {título}")

    def test_invalid_download_settings_fall_back_to_the_defaults(self):
        restored_settings = AppSettings.from_dict(
            {
                "download_kind": "gif",
                "download_audio_quality": "wav",
                "download_video_quality": "9999",
                "download_sample_rate": 96000,
                "download_directory": None,
            }
        )

        self.assertEqual(restored_settings.download_kind, "audio")
        self.assertEqual(restored_settings.download_audio_quality, "original")
        self.assertEqual(restored_settings.download_video_quality, "best")
        self.assertEqual(restored_settings.download_sample_rate, 0)
        self.assertEqual(restored_settings.download_directory, "")

    def test_lyrics_read_current_line_round_trips(self):
        self.assertFalse(AppSettings().lyrics_read_current_line)
        self.assertTrue(AppSettings.from_dict({"lyrics_read_current_line": True}).lyrics_read_current_line)
        self.assertFalse(AppSettings.from_dict({}).lyrics_read_current_line)
        settings = AppSettings()
        settings.lyrics_read_current_line = True
        self.assertTrue(AppSettings.from_dict(settings.to_dict()).lyrics_read_current_line)


class UpdateChannelSettingsTests(unittest.TestCase):
    def test_update_channel_round_trips(self):
        settings = AppSettings(update_channel="alpha")

        payload = settings.to_dict()
        restored_settings = AppSettings.from_dict(payload)

        self.assertEqual(payload["update_channel"], "alpha")
        self.assertEqual(restored_settings.update_channel, "alpha")

    def test_unknown_update_channel_falls_back_to_stable(self):
        self.assertEqual(AppSettings.from_dict({"update_channel": "nightly"}).update_channel, "stable")
        self.assertEqual(AppSettings.from_dict({"update_channel": " Alpha "}).update_channel, "alpha")

    def test_stable_build_defaults_to_stable(self):
        from unittest.mock import patch

        from player import constants

        with patch.object(constants, "APP_VERSION", "2.6.0"):
            self.assertEqual(AppSettings().update_channel, "stable")
            self.assertEqual(AppSettings.from_dict({}).update_channel, "stable")

    def test_alpha_build_without_a_saved_channel_stays_on_alpha(self):
        from unittest.mock import patch

        from player import constants

        with patch.object(constants, "APP_VERSION", "2.7.0-alpha.3"):
            self.assertEqual(AppSettings().update_channel, "alpha")
            self.assertEqual(AppSettings.from_dict({}).update_channel, "alpha")
            # Quem escolheu o estável continua nele.
            self.assertEqual(AppSettings.from_dict({"update_channel": "stable"}).update_channel, "stable")


if __name__ == "__main__":
    unittest.main()
