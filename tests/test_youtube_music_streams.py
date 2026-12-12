from __future__ import annotations

import pathlib
import sys
import unittest
from types import SimpleNamespace
from unittest.mock import patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music.auth import YouTubeMusicPlaybackAuth
from player.youtube_music.dependencies import configure_youtube_dependency_management
import player.youtube_music.streams as youtube_music_streams
from player.youtube_music.streams import is_missing_javascript_runtime_error_message, resolve_stream_playback
from player.youtube_music.youtubejs_health import youtubejs_health
from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError


def _response(data, stderr_text=""):
    return SimpleNamespace(data=data, stdout_text="", stderr_text=stderr_text)


class AgeRestrictedStreamTests(unittest.TestCase):
    def test_recognizes_the_age_warning_in_every_language(self):
        collect = youtube_music_streams._collect_stream_resolution_diagnostic_signals
        for message in (
            "Sign in to confirm your age",
            "Faça login para confirmar sua idade",
            "Inicia sesión para confirmar tu edad",
            "This video is age-restricted",
        ):
            with self.subTest(message=message):
                self.assertIn("age_restricted", collect([message], ""))

    def test_age_restricted_error_says_what_to_do(self):
        message = youtube_music_streams._build_stream_resolution_error_message(
            "sem stream", attempted_profiles=1, diagnostic_signals={"age_restricted", "auth_blocked"}
        )

        self.assertIn("restrição de idade", message)
        self.assertNotIn("Detalhes técnicos", message)


class YouTubeMusicStreamsTests(unittest.TestCase):
    def setUp(self):
        configure_youtube_dependency_management(
            managed_install_enabled=False,
            auto_update_enabled=True,
        )
        youtube_music_streams._PRERELEASE_SELF_HEAL_ATTEMPTED = False
        # Cada teste começa com o YouTube.js fora da pausa por falhas seguidas.
        youtubejs_health.reset()
        self.addCleanup(youtubejs_health.reset)
        self._js_runtime_patch = patch(
            "player.youtube_music.streams.find_all_available_javascript_runtimes",
            return_value={"node": "C:/fake/node.exe"},
        )
        self._js_runtime_patch.start()
        self.addCleanup(self._js_runtime_patch.stop)
        self._ensure_patch = patch("player.youtube_music.streams.ensure_yt_dlp_executable_available")
        self._ensure_mock = self._ensure_patch.start()
        self.addCleanup(self._ensure_patch.stop)
        # O YouTube.js esgota o tempo (com o motivo, como o worker manda), e o yt-dlp assume.
        self._youtubejs_patch = patch(
            "player.youtube_music.streams.resolve_youtubejs_stream",
            side_effect=YouTubeJSFallbackError("YouTube.js timed out", "timeout"),
        )
        self._youtubejs_patch.start()
        self.addCleanup(self._youtubejs_patch.stop)

    def test_analysis_fallback_bypasses_youtubejs_for_this_request_only(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
            "player.youtube_music.streams.resolve_youtubejs_stream"
        ) as youtubejs, patch(
            "player.youtube_music.streams.youtubejs_resolver_enabled", return_value=True
        ), patch(
            "player.youtube_music.streams.ensure_yt_dlp_executable_available",
            side_effect=RuntimeError("yt-dlp reached"),
        ):
            with self.assertRaisesRegex(RuntimeError, "yt-dlp reached"):
                resolve_stream_playback("https://music.youtube.com/watch?v=abc123DEF45", allow_youtubejs=False)
            youtubejs.assert_not_called()
            self.assertTrue(youtube_music_streams.youtubejs_resolver_enabled())

    def test_resolve_stream_playback_prefers_youtubejs_and_preserves_metadata(self):
        playback_auth = YouTubeMusicPlaybackAuth(
            cookie_header="SID=abc",
            user_agent="Mozilla/5.0 Teste",
        )
        youtubejs_result = SimpleNamespace(
            stream_url="https://rr1---sn.example.googlevideo.com/audio.m4a",
            display_title="Faixa pelo YouTube.js",
            display_artist="Artista pelo YouTube.js",
        )

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=playback_auth), patch(
            "player.youtube_music.streams.resolve_youtubejs_stream",
            return_value=youtubejs_result,
        ) as youtubejs_resolver:
            resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(resolved_playback.stream_url, youtubejs_result.stream_url)
        self.assertEqual(resolved_playback.display_title, "Faixa pelo YouTube.js")
        self.assertEqual(resolved_playback.display_artist, "Artista pelo YouTube.js")
        self.assertEqual(
            resolved_playback.http_headers,
            {"Cookie": "SID=abc", "User-Agent": "Mozilla/5.0 Teste"},
        )
        youtubejs_resolver.assert_called_once_with(
            "https://www.youtube.com/watch?v=abc123DEF45",
            cookie_header="",
            user_agent="Mozilla/5.0 Teste",
            prefer_video=False,
        )
        self._ensure_mock.assert_not_called()

    def test_youtubejs_format_failure_does_not_fall_back_to_ytdlp(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
            "player.youtube_music.streams.youtubejs_resolver_enabled", return_value=True
        ), patch(
            "player.youtube_music.streams.resolve_youtubejs_stream",
            side_effect=RuntimeError("ANDROID_VR: sem formato de áudio"),
        ), patch(
            "player.youtube_music.streams.ensure_yt_dlp_executable_available",
            side_effect=RuntimeError("yt-dlp"),
        ) as ensure_ytdlp:
            with self.assertRaisesRegex(RuntimeError, "sem formato de áudio"):
                resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")
            with self.assertRaisesRegex(RuntimeError, "sem formato de áudio"):
                resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")
        ensure_ytdlp.assert_not_called()

    def test_a_network_reason_from_node_uses_ytdlp_and_counts_toward_the_pause(self):
        for reason in ("connection", "timeout"):
            with self.subTest(reason=reason):
                youtubejs_health.reset()
                for _ in range(3):
                    with patch(
                        "player.youtube_music.youtubejs_runtime._request_worker",
                        return_value={"error": "visionOS: fetch failed; MWEB: fetch failed", "reason": reason},
                    ):
                        used_ytdlp, _raised = self._resolve_after_youtubejs_error(None, real_youtubejs=True)
                    self.assertTrue(used_ytdlp)
                self.assertTrue(youtubejs_health.is_paused())
        youtubejs_health.reset()

    def test_network_words_in_a_node_error_without_a_reason_fail_fast(self):
        # O Node junta as falhas de todos os clientes no texto: aqui um cliente esgotou o
        # tempo, mas outro respondeu sem áudio, e o attempts.mjs não deu motivo.
        message = "O YouTube.js não retornou uma URL direta de mídia: visionOS: The operation was aborted due to timeout; MWEB: sem formato de áudio."
        youtubejs_health.reset()
        for _ in range(3):
            with patch(
                "player.youtube_music.youtubejs_runtime._request_worker", return_value={"error": message}
            ):
                used_ytdlp, raised = self._resolve_after_youtubejs_error(None, real_youtubejs=True)
            self.assertFalse(used_ytdlp)
            self.assertIn("sem formato de áudio", str(raised))
        self.assertFalse(youtubejs_health.is_paused())

    def _resolve_after_youtubejs_error(self, error, *, cancelled=False, real_youtubejs=False):
        """Resolve com o YouTube.js falhando com *error*; diz se o yt-dlp foi chamado.

        Com *real_youtubejs*, o ``resolve_stream`` de verdade roda, e quem falha é o que o
        teste pôs no lugar do processo ou da resposta do Node.
        """
        from player.youtube_music.youtubejs_runtime import resolve_stream, stream_resolution_context

        youtubejs = (
            patch("player.youtube_music.streams.resolve_youtubejs_stream", resolve_stream)
            if real_youtubejs
            else patch("player.youtube_music.streams.resolve_youtubejs_stream", side_effect=error)
        )
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
            "player.youtube_music.streams.youtubejs_resolver_enabled", return_value=True
        ), youtubejs, patch(
            "player.youtube_music.streams.ensure_yt_dlp_executable_available",
            side_effect=RuntimeError("yt-dlp chamado"),
        ) as ensure_ytdlp:
            with stream_resolution_context(is_cancelled=lambda: cancelled):
                try:
                    resolve_stream_playback("https://music.youtube.com/watch?v=abc123DEF45")
                except Exception as exc:  # noqa: BLE001 - o teste olha qual saiu
                    raised = exc
                else:
                    raised = None
        return ensure_ytdlp.called, raised

    def test_a_live_that_youtubejs_cannot_open_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, _raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("O YouTube.js não abre transmissões ao vivo.", "live")
        )
        self.assertTrue(used_ytdlp)

    def test_an_age_restricted_track_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, _raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("O YouTube.js não abre vídeos com restrição de idade.", "age")
        )
        self.assertTrue(used_ytdlp)

    def test_a_youtubejs_timeout_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        for error in (
            YouTubeJSFallbackError("O YouTube.js demorou demais para responder.", "timeout"),
            TimeoutError("lento"),
        ):
            with self.subTest(error=type(error).__name__):
                used_ytdlp, _raised = self._resolve_after_youtubejs_error(error)
                self.assertTrue(used_ytdlp)

    def test_a_missing_youtubejs_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, _raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("O resolvedor experimental YouTube.js não está instalado.", "unavailable")
        )
        self.assertTrue(used_ytdlp)

    def test_a_youtube_bot_check_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, _raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("ANDROID_VR: o YouTube pediu para provar que não é um robô", "blocked")
        )
        self.assertTrue(used_ytdlp)

    def test_youtubejs_is_skipped_after_repeated_blocks_and_tried_again_later(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        blocked = YouTubeJSFallbackError("o YouTube cortou o arquivo", "blocked")
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
            "player.youtube_music.streams.youtubejs_resolver_enabled", return_value=True
        ), patch(
            "player.youtube_music.streams.resolve_youtubejs_stream", side_effect=blocked
        ) as youtubejs, patch(
            "player.youtube_music.streams.ensure_yt_dlp_executable_available",
            side_effect=RuntimeError("yt-dlp chamado"),
        ) as ensure_ytdlp:
            for _ in range(5):
                with self.assertRaisesRegex(RuntimeError, "yt-dlp chamado"):
                    resolve_stream_playback("https://music.youtube.com/watch?v=abc123DEF45")
            # Três falhas seguidas pausam o YouTube.js; as faixas seguintes vão direto ao yt-dlp.
            self.assertEqual(youtubejs.call_count, 3)
            self.assertEqual(ensure_ytdlp.call_count, 5)

            youtubejs_health.reset()
            with self.assertRaisesRegex(RuntimeError, "yt-dlp chamado"):
                resolve_stream_playback("https://music.youtube.com/watch?v=abc123DEF45")
            self.assertEqual(youtubejs.call_count, 4)

    def test_a_dead_youtubejs_process_goes_to_ytdlp_in_any_language(self):
        from player import i18n
        from player.youtube_music import youtubejs_runtime
        from player.youtube_music.youtubejs_worker import NodeWorker
        from test_youtubejs_worker import Spawner

        def dies(request, respond):
            spawner.processes[-1].die()

        self.addCleanup(i18n.setup_translation, "pt_BR")
        for language in ("en", "es", "pt_BR"):
            with self.subTest(language=language):
                i18n.setup_translation(language)
                youtubejs_health.reset()
                spawner = Spawner(dies)
                worker = NodeWorker("teste", spawner)
                self.addCleanup(worker.stop)
                with patch.object(youtubejs_runtime, "_playback_worker", worker):
                    used_ytdlp, _raised = self._resolve_after_youtubejs_error(None, real_youtubejs=True)
                self.assertTrue(used_ytdlp)
                self.assertGreaterEqual(len(spawner.processes), 1)
        youtubejs_health.reset()

    def test_repeated_dead_processes_pause_youtubejs(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        for _ in range(3):
            self._resolve_after_youtubejs_error(
                YouTubeJSFallbackError("The YouTube.js process was closed.", "connection")
            )
        self.assertTrue(youtubejs_health.is_paused())

    def test_a_youtubejs_client_that_did_not_open_goes_to_ytdlp(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, _raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("O YouTube.js não abriu: YouTube.js: fetch failed.", "unavailable")
        )
        self.assertTrue(used_ytdlp)

    def test_lives_do_not_pause_youtubejs(self):
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        for _ in range(4):
            self._resolve_after_youtubejs_error(YouTubeJSFallbackError("ao vivo", "live"))
        self.assertFalse(youtubejs_health.is_paused())

    def test_a_regular_youtubejs_failure_still_fails_fast(self):
        used_ytdlp, raised = self._resolve_after_youtubejs_error(
            RuntimeError("O YouTube.js não retornou uma URL direta de mídia: ANDROID_VR: sem formato de áudio.")
        )
        self.assertFalse(used_ytdlp)
        self.assertIn("sem formato de áudio", str(raised))

    def test_a_cancelled_request_never_reaches_ytdlp_even_for_a_live(self):
        from player.youtube_music.youtubejs_runtime import PlaybackRequestSupersededError
        from player.youtube_music.youtubejs_worker import YouTubeJSFallbackError

        used_ytdlp, raised = self._resolve_after_youtubejs_error(
            YouTubeJSFallbackError("O YouTube.js não abre transmissões ao vivo.", "live"),
            cancelled=True,
        )
        self.assertFalse(used_ytdlp)
        self.assertIsInstance(raised, PlaybackRequestSupersededError)

    def test_missing_javascript_runtime_error_message_matches_expected_text(self):
        self.assertTrue(
            is_missing_javascript_runtime_error_message(
                "Para reproduzir do YouTube Music, o yt-dlp precisa de um runtime JavaScript instalado no sistema "
                "ou nos recursos adicionais do KeyTune. Recomendamos o Node.js 24+, que também "
                "é utilizado pelo YouTube.js."
            )
        )

    def test_missing_javascript_runtime_error_message_ignores_unrelated_errors(self):
        self.assertFalse(
            is_missing_javascript_runtime_error_message(
                "O yt-dlp não conseguiu determinar uma URL de reprodução compatível para esta faixa."
            )
        )

    def test_resolve_stream_playback_reports_installed_but_incompatible_runtime(self):
        with patch(
            "player.youtube_music.streams.find_all_available_javascript_runtimes",
            return_value={},
        ), patch(
            "player.youtube_music.streams.find_incompatible_javascript_runtimes",
            return_value={"node": "20.19.4"},
        ):
            with self.assertRaisesRegex(RuntimeError, "node 20.19.4"):
                resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

    def test_resolve_stream_playback_configures_ytdlp_and_uses_temporary_cookie_file(self):
        playback_auth = YouTubeMusicPlaybackAuth(
            cookie_header="SID=abc; HSID=def",
            user_agent="Mozilla/5.0 Teste",
            cookie_file_path="C:/tmp/ytmusic_cookies.txt",
        )
        captured_calls = []

        def fake_extract(media_path, **kwargs):
            captured_calls.append((media_path, kwargs))
            return _response(
                {
                    "title": "Vídeo de teste",
                    "uploader": "Canal de teste",
                    "formats": [
                        {
                            "url": "https://rr1---sn.example.googlevideo.com/audio.webm",
                            "vcodec": "none",
                            "acodec": "opus",
                            "protocol": "https",
                            "abr": 128,
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                }
            )

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=playback_auth), patch(
            "player.youtube_music.streams.create_temporary_browser_auth_cookie_file",
            return_value="C:/tmp/ytmusic_runtime_cookies.txt",
        ) as create_temp_cookie_file, patch("os.remove") as remove_file, patch(
            "player.youtube_music.streams.extract_yt_dlp_info",
            side_effect=fake_extract,
        ):
            resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(resolved_playback.stream_url, "https://rr1---sn.example.googlevideo.com/audio.webm")
        self.assertEqual(resolved_playback.display_title, "Vídeo de teste")
        self.assertEqual(resolved_playback.display_artist, "Canal de teste")
        self.assertEqual(
            resolved_playback.http_headers,
            {
                "User-Agent": "Mozilla/5.0 Teste",
                "Cookie": "SID=abc; HSID=def",
            },
        )
        self.assertEqual(len(captured_calls), 1)
        _media_path, kwargs = captured_calls[0]
        self.assertEqual(kwargs["format_selector"], "bestaudio/best")
        self.assertEqual(kwargs["cookie_file_path"], "C:/tmp/ytmusic_runtime_cookies.txt")
        self.assertEqual(kwargs["http_headers"], {"User-Agent": "Mozilla/5.0 Teste"})
        self.assertEqual(kwargs["extractor_args"], {"youtube": {"player_client": ["web_safari"]}})
        create_temp_cookie_file.assert_called_once_with("SID=abc; HSID=def")
        remove_file.assert_called_once_with("C:/tmp/ytmusic_runtime_cookies.txt")

    def test_resolve_stream_playback_rejects_youtube_watch_url_without_playable_audio_formats(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "formats": [
                            {
                                "url": "https://media.example.invalid/video-only.mp4",
                                "vcodec": "avc1",
                                "acodec": "none",
                                "protocol": "https",
                                "tbr": 1800,
                            }
                        ],
                        "http_headers": {"User-Agent": "yt-test/1.0"},
                    }
                ),
            ):
                with self.assertRaisesRegex(RuntimeError, "stream de áudio compatível"):
                    resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

    def test_resolve_stream_playback_accepts_direct_stream_url_without_formats(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://rr1---sn.example.googlevideo.com/videoplayback?expire=9999999999&id=abc",
                        "formats": [],
                        "http_headers": {"User-Agent": "yt-test/1.0", "Referer": "https://music.youtube.com/"},
                    }
                ),
            ):
                resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            resolved_playback.stream_url,
            "https://rr1---sn.example.googlevideo.com/videoplayback?expire=9999999999&id=abc",
        )
        self.assertEqual(
            resolved_playback.http_headers,
            {"User-Agent": "yt-test/1.0", "Referer": "https://music.youtube.com/"},
        )

    def test_resolve_stream_playback_uses_only_the_selected_profile(self):
        responses = [
            _response(
                {
                    "url": "https://www.youtube.com/watch?v=abc123DEF45",
                    "formats": [
                        {
                            "url": "https://media.example.invalid/video-only.mp4",
                            "vcodec": "avc1",
                            "acodec": "none",
                            "protocol": "https",
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                }
            ),
        ]
        captured_profiles = []

        def fake_extract(_media_path, **kwargs):
            captured_profiles.append(kwargs.get("extractor_args"))
            return responses.pop(0)

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch("player.youtube_music.streams.extract_yt_dlp_info", side_effect=fake_extract):
                with self.assertRaisesRegex(RuntimeError, "stream de áudio compatível"):
                    resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            captured_profiles,
            [
                {"youtube": {"player_client": ["visionos"]}},
            ],
        )

    def test_resolve_stream_playback_retries_transient_network_error_on_same_profile(self):
        playable_response = _response(
            {
                "formats": [
                    {
                        "url": "https://media.example.invalid/audio.webm",
                        "vcodec": "none",
                        "acodec": "opus",
                        "protocol": "https",
                    }
                ]
            }
        )
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
            "player.youtube_music.streams.extract_yt_dlp_info",
            side_effect=[RuntimeError("Failed to resolve www.youtube.com"), playable_response],
        ) as extract_info, patch("player.youtube_music.streams.time.sleep"):
            resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(resolved_playback.stream_url, "https://media.example.invalid/audio.webm")
        self.assertEqual(extract_info.call_count, 2)
        self.assertTrue(all(
            call.kwargs["extractor_args"] == {"youtube": {"player_client": ["visionos"]}}
            for call in extract_info.call_args_list
        ))

    def test_resolve_stream_playback_retries_a_ytdlp_timeout_in_any_language(self):
        from player import i18n
        from player.youtube_music.yt_dlp_runtime import YtDlpTimeoutError

        playable_response = _response(
            {"formats": [{"url": "https://media.example.invalid/audio.webm", "vcodec": "none", "acodec": "opus", "protocol": "https"}]}
        )
        self.addCleanup(i18n.setup_translation, "pt_BR")
        for language in ("en", "es", "pt_BR"):
            with self.subTest(language=language):
                i18n.setup_translation(language)
                # A mensagem que o yt_dlp_runtime levanta, já traduzida.
                timeout = YtDlpTimeoutError(i18n._("O yt-dlp demorou demais para responder e foi interrompido."))
                with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()), patch(
                    "player.youtube_music.streams.extract_yt_dlp_info", side_effect=[timeout, playable_response]
                ) as extract_info, patch("player.youtube_music.streams.time.sleep"):
                    resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")
                self.assertEqual(resolved_playback.stream_url, "https://media.example.invalid/audio.webm")
                self.assertEqual(extract_info.call_count, 2)

    def test_resolve_stream_playback_can_ignore_saved_account_cookies(self):
        playback_auth = YouTubeMusicPlaybackAuth(
            cookie_header="SID=abc; HSID=def",
            user_agent="Mozilla/5.0 Teste",
            cookie_file_path="C:/tmp/ytmusic_cookies.txt",
        )
        captured_calls = []

        def fake_extract(media_path, **kwargs):
            captured_calls.append((media_path, kwargs))
            return _response(
                {
                    "formats": [
                        {
                            "url": "https://rr1---sn.example.googlevideo.com/audio.webm",
                            "vcodec": "none",
                            "acodec": "opus",
                            "protocol": "https",
                            "abr": 128,
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                }
            )

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=playback_auth), patch(
            "player.youtube_music.streams.create_temporary_browser_auth_cookie_file",
        ) as create_temp_cookie_file, patch(
            "player.youtube_music.streams.extract_yt_dlp_info",
            side_effect=fake_extract,
        ):
            resolved_playback = resolve_stream_playback(
                "https://www.youtube.com/watch?v=abc123DEF45",
                use_account_cookies=False,
            )

        self.assertEqual(resolved_playback.http_headers, {"User-Agent": "yt-test/1.0"})
        self.assertEqual(len(captured_calls), 1)
        _media_path, kwargs = captured_calls[0]
        self.assertEqual(kwargs["cookie_file_path"], "")
        self.assertIsNone(kwargs["http_headers"])
        self.assertEqual(kwargs["extractor_args"], {"youtube": {"player_client": ["visionos"]}})
        create_temp_cookie_file.assert_not_called()

    def test_resolve_stream_playback_accepts_audio_with_missing_acodec_metadata(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "formats": [
                            {
                                "url": "https://media.example.invalid/audio-unknown-codec.webm",
                                "vcodec": "none",
                                "acodec": "",
                                "protocol": "https",
                                "abr": 96,
                            }
                        ],
                        "http_headers": {"User-Agent": "yt-test/1.0"},
                    }
                ),
            ):
                resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(resolved_playback.stream_url, "https://media.example.invalid/audio-unknown-codec.webm")

    def test_resolve_stream_playback_does_not_forward_cookie_to_untrusted_stream_host(self):
        playback_auth = YouTubeMusicPlaybackAuth(
            cookie_header="SID=abc; HSID=def",
            user_agent="Mozilla/5.0 Teste",
        )

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=playback_auth), patch(
            "player.youtube_music.streams.create_temporary_browser_auth_cookie_file",
            return_value="C:/tmp/ytmusic_runtime_cookies.txt",
        ), patch("os.remove"), patch(
            "player.youtube_music.streams.extract_yt_dlp_info",
            return_value=_response(
                {
                    "formats": [
                        {
                            "url": "https://cdn.example.invalid/audio.webm",
                            "vcodec": "none",
                            "acodec": "opus",
                            "protocol": "https",
                            "abr": 128,
                            "http_headers": {"Referer": "https://music.youtube.com/"},
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                }
            ),
        ):
            resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(resolved_playback.stream_url, "https://cdn.example.invalid/audio.webm")
        self.assertEqual(
            resolved_playback.http_headers,
            {
                "User-Agent": "Mozilla/5.0 Teste",
                "Referer": "https://music.youtube.com/",
            },
        )
        self.assertNotIn("Cookie", resolved_playback.http_headers)

    def test_resolve_stream_playback_accepts_requested_download_without_audio_metadata(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "requested_downloads": [
                            {
                                "format_id": "251",
                                "url": "https://rr1---sn.example.googlevideo.com/videoplayback?id=abc",
                                "protocol": "https",
                                "acodec": "none",
                                "vcodec": "avc1",
                            }
                        ],
                        "formats": [
                            {
                                "format_id": "18",
                                "url": "https://www.youtube.com/watch?v=abc123DEF45",
                                "protocol": "https",
                                "acodec": "none",
                                "vcodec": "avc1",
                            }
                        ],
                        "http_headers": {"User-Agent": "yt-test/1.0"},
                    }
                ),
            ):
                resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            resolved_playback.stream_url,
            "https://rr1---sn.example.googlevideo.com/videoplayback?id=abc",
        )

    def test_resolve_stream_playback_accepts_top_level_manifest_url(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "manifest_url": "https://manifest.googlevideo.com/api/manifest/hls_playlist/test.m3u8",
                        "formats": [],
                        "http_headers": {
                            "User-Agent": "yt-test/1.0",
                            "Referer": "https://music.youtube.com/",
                        },
                    }
                ),
            ):
                resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            resolved_playback.stream_url,
            "https://manifest.googlevideo.com/api/manifest/hls_playlist/test.m3u8",
        )
        self.assertEqual(
            resolved_playback.http_headers,
            {
                "User-Agent": "yt-test/1.0",
                "Referer": "https://music.youtube.com/",
            },
        )

    def test_resolve_stream_playback_uses_nested_entry_when_top_level_is_unplayable(self):
        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "formats": [
                            {
                                "format_id": "18",
                                "url": "https://www.youtube.com/watch?v=abc123DEF45",
                                "acodec": "none",
                                "vcodec": "avc1",
                                "protocol": "https",
                            }
                        ],
                        "entries": [
                            {
                                "formats": [
                                    {
                                        "format_id": "251",
                                        "url": "https://rr1---sn.example.googlevideo.com/videoplayback?itag=251&id=abc",
                                        "acodec": "opus",
                                        "vcodec": "none",
                                        "protocol": "https",
                                        "abr": 128,
                                    }
                                ],
                                "http_headers": {
                                    "User-Agent": "yt-test/1.0",
                                    "Referer": "https://music.youtube.com/",
                                },
                            }
                        ],
                        "http_headers": {"User-Agent": "yt-test/1.0"},
                    }
                ),
            ):
                resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            resolved_playback.stream_url,
            "https://rr1---sn.example.googlevideo.com/videoplayback?itag=251&id=abc",
        )
        self.assertEqual(
            resolved_playback.http_headers,
            {
                "User-Agent": "yt-test/1.0",
                "Referer": "https://music.youtube.com/",
            },
        )

    def test_resolve_stream_playback_reports_js_challenge_guidance(self):
        stderr_text = "\n".join(
            [
                "WARNING: [youtube] abc123DEF45: n challenge solving failed: Some formats may be missing.",
                "WARNING: Only images are available for download.",
            ]
        )

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                return_value=_response(
                    {
                        "url": "https://www.youtube.com/watch?v=abc123DEF45",
                        "formats": [
                            {
                                "format_id": "137",
                                "url": "https://media.example.invalid/video-only.mp4",
                                "acodec": "none",
                                "vcodec": "avc1",
                                "protocol": "https",
                            }
                        ],
                        "http_headers": {"User-Agent": "yt-test/1.0"},
                    },
                    stderr_text=stderr_text,
                ),
            ):
                with self.assertRaisesRegex(RuntimeError, "validação JavaScript"):
                    resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

    def test_resolve_stream_playback_retries_after_prerelease_self_heal(self):
        configure_youtube_dependency_management(
            managed_install_enabled=True,
            auto_update_enabled=True,
        )

        responses = [
            _response(
                {
                    "url": "https://www.youtube.com/watch?v=abc123DEF45",
                    "formats": [
                        {
                            "format_id": "137",
                            "url": "https://media.example.invalid/video-only.mp4",
                            "acodec": "none",
                            "vcodec": "avc1",
                            "protocol": "https",
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                },
                stderr_text=(
                    "WARNING: [youtube] abc123DEF45: n challenge solving failed: Some formats may be missing.\n"
                    "WARNING: Only images are available for download."
                ),
            ),
            _response(
                {
                    "formats": [
                        {
                            "url": "https://rr1---sn.example.googlevideo.com/audio-after-update.webm",
                            "vcodec": "none",
                            "acodec": "opus",
                            "protocol": "https",
                            "abr": 128,
                        }
                    ],
                    "http_headers": {"User-Agent": "yt-test/1.0"},
                }
            ),
        ]

        with patch("player.youtube_music.streams.load_saved_playback_auth", return_value=YouTubeMusicPlaybackAuth()):
            with patch(
                "player.youtube_music.streams.extract_yt_dlp_info",
                side_effect=lambda *_args, **_kwargs: responses.pop(0),
            ):
                with patch("player.youtube_music.streams.install_or_update_youtube_dependencies") as update_mock:
                    resolved_playback = resolve_stream_playback("https://www.youtube.com/watch?v=abc123DEF45")

        self.assertEqual(
            resolved_playback.stream_url,
            "https://rr1---sn.example.googlevideo.com/audio-after-update.webm",
        )
        update_mock.assert_called_once_with(force=True, include_prerelease=True)


if __name__ == "__main__":
    unittest.main()
