from __future__ import annotations

import importlib
import re
import sys
import threading
from dataclasses import dataclass
from enum import Enum
from typing import Any, Callable

from .i18n import _
from .audio_output import (
    AudioOutputDevice,
    audio_output_device_from_mpv_entry,
    is_selectable_audio_output_device_id,
    normalize_audio_output_device_id,
)
from .log import get_logger
from .mpv_runtime import ensure_c_numeric_locale
from .replaygain import mpv_replaygain_value, remove_filter_from_chain, track_list_has_replaygain
from .silence_skip import (
    SILENCE_DETECT_LABEL,
    SilenceTracker,
    chain_has_silence_detect,
    playback_speed,
)
from .subtitle_text import sibling_subtitle_files

_logger = get_logger(__name__)


def _has_commandable_label(filter_chain: str) -> bool:
    """Whether the chain has a labelled filter other than the silence detector."""
    return "@" in filter_chain.replace(f"@{SILENCE_DETECT_LABEL}:", "")

_mpv_module = None


def _load_mpv_module():
    global _mpv_module
    if _mpv_module is None:
        try:
            _mpv_module = importlib.import_module("mpv")
        except OSError as exc:
            from .diagnostics.mpv_library import describe_mpv_load_failure

            try:
                hint = describe_mpv_load_failure()
            except Exception:
                _logger.exception("MPV load diagnosis failed")
                hint = ""
            if not hint:
                raise
            _logger.error("Failed to load the MPV library: %s", exc)
            raise RuntimeError(f"{hint}\n\n{exc}") from exc
    return _mpv_module


class PlayerEventType(Enum):
    MEDIA_PLAYER_END_REACHED = "media-player-end-reached"
    MEDIA_PLAYER_PLAYING = "media-player-playing"
    MEDIA_PLAYER_ERROR = "media-player-error"
    # A live broadcast stopped delivering data. Unlike a track it has no "next":
    # the listener decides whether to reconnect or report that it ended.
    MEDIA_PLAYER_LIVE_ENDED = "media-player-live-ended"
    # Texto da legenda que está na tela. O valor é uma string já decodificada;
    # o ouvinte é que decide se fala. Chega na thread do MPV.
    MEDIA_PLAYER_SUBTITLE_TEXT = "media-player-subtitle-text"


@dataclass(slots=True)
class MPVMedia:
    path: str
    http_headers: dict[str, str] | None = None
    is_live: bool = False
    # ``None`` follows the player's video output setting; a boolean overrides it
    # for this media only (e.g. showing the picture of a live while the rest of
    # the app plays audio only).
    video: bool | None = None
    audio_track_id: int | None = None


@dataclass(slots=True)
class MPVPlaybackError:
    detail: str = ""
    native_event: Any = None


class MPVEventManager:
    def __init__(self):
        self._callbacks: dict[PlayerEventType, list[tuple[Callable[..., Any], tuple[Any, ...]]]] = {
            event_type: [] for event_type in PlayerEventType
        }

    def event_attach(self, event_type: PlayerEventType, callback: Callable[..., Any], *args: Any):
        if event_type not in self._callbacks:
            self._callbacks[event_type] = []
        self._callbacks[event_type].append((callback, args))

    def clear(self):
        """Drop every listener, for a player that changes owner while it plays."""
        for callbacks in self._callbacks.values():
            callbacks.clear()

    def emit(self, event_type: PlayerEventType, event: Any = None):
        for callback, args in list(self._callbacks.get(event_type, [])):
            try:
                callback(event, *args)
            except Exception:
                # A failing listener must not stop the others from running, but
                # silently dropping it hides real bugs in the playback handlers.
                _logger.exception("Error in %s event listener", event_type.value)
                continue


class MPVPlayer:
    def __init__(self, *, video_output_enabled: bool = True, audio_output_device_id: str = ""):
        self._mpv = _load_mpv_module()
        self._event_manager = MPVEventManager()
        self._media: MPVMedia | None = None
        self._loaded_media_path: str | None = None
        self._needs_load = False
        self._bound_handle: str | None = None
        self._video_output_default = video_output_enabled
        self._last_end_reason: int | None = None
        self._last_playback_error_detail = ""
        self._recent_mpv_messages: list[str] = []
        # With ``keep-open=yes`` MPV does NOT send an end-file event at the
        # natural end of a track (the file stays loaded, paused on the last
        # frame). The documented way to detect a natural end is to observe the
        # ``eof-reached`` property; this tracks its last value so we only react
        # to the transition into the "reached end" state.
        self._eof_reached_state = False
        # Sobe a cada carga ou parada. O fim da faixa carrega o valor da hora
        # em que aconteceu; um fim atrasado da faixa anterior não vale mais.
        self._playback_epoch = 0
        # Depois de pular, o MPV ainda pode dizer que a faixa antiga acabou.
        # Isso só volta a valer quando ``eof-reached`` passa por falso na nova.
        self._ignore_eof_until_false = False
        self._subtitle_epoch = 0
        self._audio_filters_applied = False
        # Pular silêncio: a velocidade do usuário fica em ``_base_rate`` e o
        # player só a troca por ``SKIP_SPEED`` enquanto o detector vê silêncio.
        self._base_rate = 1.0
        self._silence_tracker = SilenceTracker()
        self._silence_lock = threading.Lock()
        # "audio", "video" ou "stream"; None até ler as faixas da mídia atual.
        self._silence_media_kind = None
        # ReplayGain: o MPV aplica o ganho das tags; a normalização de volume
        # sai da cadeia nos arquivos que têm esse ganho (veja ``replaygain``).
        self._filter_lock = threading.RLock()
        self._requested_audio_filter_chain = None
        self._replaygain_replaces = ""
        self._replaygain_mode = "no"
        self._media_has_replaygain = False
        # Até o MPV abrir a mídia nova, o valor acima ainda é o da anterior.
        self._media_replaygain_known = False
        # Entre o ``loadfile`` e o ``file-loaded``, ``time-pos`` e ``duration``
        # ainda podem ser os da mídia anterior. Nesse meio-tempo a posição e a
        # duração são desconhecidas (veja ``get_time`` e ``get_length``).
        self._file_loading = False
        # A entrada da playlist do MPV que o último ``loadfile`` criou, e a do
        # último ``start-file``. Um ``file-loaded`` ou um erro que chega da
        # mídia anterior depois de pedida a nova não encerra a carga da nova.
        # Sem os números (MPV antigo), cada evento vale para a carga atual.
        self._requested_entry_id = None
        self._started_entry_id = None
        player_kwargs = {
            "input_default_bindings": False,
            "input_vo_keyboard": False,
            "osc": False,
            "keep_open": "yes",
            "ytdl": False,
            # When the active audio output disappears (e.g. Bluetooth speaker
            # disconnects), fall back to the null AO so playback keeps
            # advancing instead of pausing or rewinding. We then re-attach a
            # real AO via ``ao-reload`` once a device is available again.
            # This mirrors the behavior of MPV's official
            # TOOLS/lua/ao-null-reload.lua script.
            "audio_fallback_to_null": "yes",
            # Network robustness for HTTP streams (e.g. YouTube Music via
            # googlevideo). Without reconnection, a transient connection drop
            # mid-track ends the stream as ABORTED, which would now be mistaken
            # for a natural end of track. ``network-timeout`` bounds stalls and
            # the libavformat ``reconnect*`` options make ffmpeg resume the
            # download instead of giving up. These are ignored for local files.
            "network_timeout": 60,
            "stream_lavf_o": "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5",
            "log_handler": self._handle_log_message,
            "loglevel": "warn",
            # ``no``: o MPV não escolhe sozinho. ``fuzzy`` carregaria a letra
            # ``.lrc`` e também ``Filme 2.srt`` junto de ``Filme.mkv``. As
            # legendas certas são acrescentadas em ``_add_sibling_subtitles``.
            # ``auto`` reconhece UTF-8 e Windows-1252 (uchardet do MPV).
            "sub_auto": "no",
            "sub_codepage": "auto",
        }
        if not video_output_enabled:
            player_kwargs["video"] = False
        _logger.debug(
            "Creating MPV player instance (video_output=%s, audio_device=%r)",
            video_output_enabled,
            audio_output_device_id or "(system default)",
        )
        ensure_c_numeric_locale()
        try:
            self._player = self._mpv.MPV(**player_kwargs)
        except Exception as exc:
            _logger.error("Failed to create MPV player instance: %s", exc)
            raise RuntimeError(
                _("Não foi possível iniciar uma instância do MPV.") + " " + _("Detalhes: {error}").format(error=exc)
            ) from exc
        try:
            self.set_audio_output_device(audio_output_device_id)
        except Exception:
            pass
        self._register_callbacks()
        _logger.info("MPV player instance created successfully")

    def _default_audio_output_option_value(self) -> str:
        if sys.platform.startswith("win"):
            return "wasapi"
        return "auto"

    def _get_option(self, option_name: str, default=None):
        try:
            return self._player[option_name]
        except Exception:
            python_option_name = option_name.replace("-", "_")
            try:
                return getattr(self._player, python_option_name)
            except Exception:
                return default

    def _set_option(self, option_name: str, value):
        python_option_name = option_name.replace("-", "_")
        try:
            self._player[option_name] = value
            return
        except Exception:
            setattr(self._player, python_option_name, value)

    def _get_runtime_property(self, property_name: str, default=None):
        python_property_name = property_name.replace("-", "_")
        try:
            return getattr(self._player, python_property_name)
        except Exception:
            return default

    def _core_is_idle(self):
        try:
            return bool(self._player.core_idle)
        except Exception:
            return True

    def _register_callbacks(self):
        end_file_enum = getattr(self._mpv, "MpvEventEndFile", None)
        error_reason = getattr(end_file_enum, "ERROR", None)
        eof_reason = getattr(end_file_enum, "EOF", None)

        @self._player.event_callback("end-file")
        def _on_end_file(event):
            # NOTE: With ``keep-open=yes`` MPV does not send this event at the
            # natural end of a track — that case is handled by the
            # ``eof-reached`` property observer below. Here we only react to a
            # genuine playback error; the file ended because decoding failed.
            end_event = getattr(event, "data", None)
            reason = getattr(end_event, "reason", None)
            self._last_end_reason = reason

            is_error = error_reason is not None and reason == error_reason
            is_eof = eof_reason is not None and reason == eof_reason
            _logger.debug(
                "Playback end-file event (reason=%s, eof_reason=%s, error_reason=%s)",
                reason,
                eof_reason,
                error_reason,
            )

            if is_error and self._is_stale_entry(self._event_entry_id(event)):
                _logger.debug("Ignoring an error from a media that was already replaced.")
                return
            if is_error:
                media = self._media
                media_path = str(getattr(media, "path", "") or "")
                # Drop the query string: stream URLs carry signed tokens.
                media_path = media_path.split("?", 1)[0] if "googlevideo" in media_path else media_path
                _logger.warning(
                    "MPV reported a playback error (reason=%s, live=%s, media=%s, mpv_messages=%s)",
                    reason,
                    getattr(media, "is_live", None),
                    media_path[:300] or "(none)",
                    " | ".join(self._recent_mpv_messages) or "(none)",
                )
                self._recent_mpv_messages.clear()
                self._file_loading = False
                self._loaded_media_path = None
                self._needs_load = True
                self._eof_reached_state = False
                self._event_manager.emit(
                    PlayerEventType.MEDIA_PLAYER_ERROR,
                    MPVPlaybackError(
                        detail=self._last_playback_error_detail,
                        native_event=event,
                    ),
                )
                return
            # ``keep-open=no`` setups still deliver EOF here; honor it so end of
            # track keeps working if ``keep-open`` is ever turned off. Guard
            # against the eof-reached observer having already reported this same
            # end so we never advance twice.
            if is_eof and not self._eof_reached_state and not self._ignore_eof_until_false:
                self._needs_load = True
                self._eof_reached_state = True
                self._emit_natural_end(event)

        def _on_playback_event(event):
            self._needs_load = False
            current_media = self._media
            self._loaded_media_path = current_media.path if current_media is not None else self._loaded_media_path
            # Só depois de abrir o arquivo o MPV diz se ele tem ReplayGain. A
            # cadeia só é reescrita quando isso muda o que ela deve ter.
            self._refresh_replaygain_for_media()
            self._event_manager.emit(PlayerEventType.MEDIA_PLAYER_PLAYING, event)

        @self._player.event_callback("file-loaded")
        def _on_file_loaded(event):
            if self._is_stale_entry(self._started_entry_id):
                # Ainda é a mídia anterior: a nova vem com o próximo ``start-file``.
                return
            self._file_loading = False
            self._release_eof_ignore_if_clear()
            media = self._media
            if media is not None and media.audio_track_id is not None:
                tracks = self.list_audio_tracks()
                if not any(track["id"] == media.audio_track_id for track in tracks):
                    media.audio_track_id = None
                    self._set_option("aid", "auto")
            self._add_sibling_subtitles()
            _on_playback_event(event)

        @self._player.event_callback("playback-restart")
        def _on_playback_restart(event):
            _on_playback_event(event)

        # Detect the natural end of a track. ``keep-open=yes`` makes MPV pause on
        # the last frame and set ``eof-reached=yes`` instead of unloading the
        # file, so this property — not the end-file event — is the reliable
        # end-of-track signal. We emit only on the False/None -> True edge.
        def _on_eof_reached(_property_name, value):
            reached = bool(value)
            if not reached:
                self._eof_reached_state = False
                self._ignore_eof_until_false = False
                return
            if self._ignore_eof_until_false or self._eof_reached_state:
                self._eof_reached_state = True
                return
            self._eof_reached_state = True
            self._needs_load = True
            _logger.debug("eof-reached became True; emitting end-of-track.")
            self._emit_natural_end(self._playback_epoch)

        try:
            self._player.observe_property("eof-reached", _on_eof_reached)
        except Exception:
            _logger.warning("Could not observe 'eof-reached'; natural end of track may not be detected.")

        def _on_sub_text(_property_name, value):
            self._event_manager.emit(
                PlayerEventType.MEDIA_PLAYER_SUBTITLE_TEXT,
                (self._subtitle_epoch, _subtitle_property_text(value)),
            )

        try:
            self._player.observe_property("sub-text", _on_sub_text)
        except Exception:
            _logger.warning("Could not observe 'sub-text'; subtitle speech will stay silent.")

        # Pular silêncio. Os metadados chegam pela thread de eventos do MPV;
        # trocar a velocidade ali mesmo evita a ida e volta à thread da
        # interface, que deixaria passar o começo da fala ainda acelerado.
        def _on_silence_metadata(_property_name, value):
            self._update_silence_state(lambda tracker: tracker.feed(value))

        try:
            self._player.observe_property(f"af-metadata/{SILENCE_DETECT_LABEL}", _on_silence_metadata)
        except Exception:
            _logger.warning("Could not observe the silence detector; skipping silence will not work.")

        @self._player.event_callback("seek")
        def _on_discontinuity(_event):
            self._update_silence_state(lambda tracker: tracker.mark_discontinuity())

        @self._player.event_callback("start-file")
        def _on_new_file(_event):
            self._started_entry_id = self._event_entry_id(_event)
            self._silence_media_kind = None
            self._update_silence_state(lambda tracker: tracker.start_new_media())

    def _update_silence_state(self, change):
        with self._silence_lock:
            changed = change(self._silence_tracker)
            if changed:
                self._apply_speed_locked()

    def _silence_skip_active(self) -> bool:
        media = self._media
        # Uma transmissão ao vivo não tem como andar mais rápido que o tempo real.
        if media is not None and media.is_live:
            return False
        if not self._silence_tracker.in_silence:
            return False
        return self._silence_skip_allowed_for_media()

    def _silence_skip_allowed_for_media(self) -> bool:
        """Só mídia de áudio com duração: nem vídeo (a imagem andaria a 4x) nem stream sem fim."""
        kind = self._silence_media_kind
        if kind is None:
            kind = self._read_silence_media_kind()
            if kind is None:
                return False
            self._silence_media_kind = kind
        return kind == "audio"

    def _read_silence_media_kind(self):
        try:
            duration = self._player.duration
        except Exception:
            duration = None
        try:
            tracks = self._player.track_list or []
        except Exception:
            tracks = None
        if tracks is None:
            return None
        if not tracks:
            # Ainda carregando: tenta de novo no próximo silêncio.
            return None
        if not duration or float(duration) <= 0:
            # Rádio ou stream sem duração, mesmo sem a marca de ao vivo.
            return "stream"
        for track in tracks:
            if not isinstance(track, dict):
                continue
            if track.get("type") == "video" and not track.get("albumart") and not track.get("image"):
                return "video"
        return "audio"

    def _apply_speed_locked(self):
        speed = playback_speed(self._base_rate, self._silence_skip_active())
        try:
            self._player.speed = max(0.25, min(4.0, speed))
        except Exception:
            pass

    def set_silence_skip_held(self, held: bool):
        """Segura o pular silêncio nesta mídia (fim de faixa com transição); a próxima solta."""
        self._update_silence_state(lambda tracker: tracker.set_held(held))

    def set_silence_skip_suspended(self, suspended: bool):
        """Suspende o pular silêncio (durante um crossfade, que controla a velocidade)."""
        self._update_silence_state(lambda tracker: tracker.set_suspended(suspended))

    def is_skipping_silence(self) -> bool:
        with self._silence_lock:
            return self._silence_skip_active()

    def playback_epoch(self) -> int:
        """Identifica a carga atual. Um fim de faixa de uma carga anterior não combina."""
        return int(self._playback_epoch)

    @staticmethod
    def _event_entry_id(event):
        """O número da entrada da playlist que um evento do MPV traz, se trouxer."""
        data = getattr(event, "data", None)
        value = getattr(data, "playlist_entry_id", None)
        if value is None and isinstance(data, dict):
            value = data.get("playlist_entry_id")
        try:
            return int(value) if value is not None else None
        except (TypeError, ValueError):
            return None

    def _playlist_entry_id_at(self, index: int):
        try:
            value = self._player[f"playlist/{index}/id"]
        except Exception:
            return None
        try:
            return int(value) if value is not None else None
        except (TypeError, ValueError):
            return None

    def _is_stale_entry(self, entry_id) -> bool:
        """O evento é de uma entrada anterior à que o último ``loadfile`` criou."""
        requested = self._requested_entry_id
        return requested is not None and entry_id is not None and entry_id != requested

    def _begin_replacement(self) -> None:
        """A faixa que estava tocando deixa de poder encerrar a playlist."""
        self._playback_epoch += 1
        self._ignore_eof_until_false = True
        self._eof_reached_state = True

    def _release_eof_ignore_if_clear(self) -> None:
        try:
            raw = self._player.eof_reached
        except Exception:
            return
        if raw is None or bool(raw):
            return
        self._ignore_eof_until_false = False
        self._eof_reached_state = False

    def _emit_natural_end(self, event):
        media = self._media
        if media is not None and media.is_live:
            self._event_manager.emit(PlayerEventType.MEDIA_PLAYER_LIVE_ENDED, event)
        else:
            self._event_manager.emit(PlayerEventType.MEDIA_PLAYER_END_REACHED, event)

    def _handle_log_message(self, level, prefix, message):
        normalized_message = " ".join(str(message or "").split())
        if normalized_message:
            # Keep the latest MPV warnings/errors so a failed load can be
            # explained in the log (MPV only says "error", not why).
            self._recent_mpv_messages.append(f"[{prefix}] {level}: {normalized_message}"[:300])
            del self._recent_mpv_messages[:-8]
        match = re.search(r"\bHTTP error\s+(\d{3})\b", normalized_message, re.IGNORECASE)
        if match is not None:
            self._last_playback_error_detail = f"HTTP {match.group(1)}"

    def event_manager(self):
        return self._event_manager

    def video_set_key_input(self, _enabled):
        return None

    def video_set_mouse_input(self, _enabled):
        return None

    def set_hwnd(self, handle):
        self._set_window_handle(handle)

    def set_xwindow(self, handle):
        self._set_window_handle(handle)

    def set_nsobject(self, handle):
        self._set_window_handle(handle)

    def _video_wanted_for(self, media: MPVMedia | None) -> bool:
        if media is None or media.video is None:
            return self._video_output_default
        return bool(media.video)

    def _set_window_handle(self, handle):
        try:
            normalized_handle = str(int(handle))
        except (TypeError, ValueError):
            return
        # Always remember the handle: a media can turn video on for itself even
        # when the player-wide default is audio only.
        self._bound_handle = normalized_handle
        if not self._video_wanted_for(self._media):
            return
        try:
            self._player.wid = normalized_handle
        except Exception:
            try:
                self._player["wid"] = normalized_handle
            except Exception:
                return

    def set_media(self, media: MPVMedia | None):
        self._media = media
        self._loaded_media_path = None
        self._needs_load = media is not None

    def get_media(self):
        return self._media

    def play(self, *, start_seconds: float | None = None, pause_on_start: bool = False):
        media = self._media
        if media is None:
            return
        if self._bound_handle and self._video_wanted_for(media):
            self._set_window_handle(self._bound_handle)
        if self._needs_load or self._loaded_media_path != media.path:
            self._last_playback_error_detail = ""
            self._apply_media_http_headers(media)
            loadfile_options: dict[str, str] = {
                "pause": "yes" if pause_on_start else "no",
                "aid": str(media.audio_track_id) if media.audio_track_id is not None else "auto",
            }
            if media.video is not None:
                loadfile_options["vid"] = "auto" if media.video else "no"
            # A live has no position to resume: it always joins at the live edge.
            if start_seconds is not None and not media.is_live:
                try:
                    normalized_start_seconds = max(0.0, float(start_seconds))
                except (TypeError, ValueError):
                    normalized_start_seconds = 0.0
                if normalized_start_seconds > 0.0:
                    # Apply the resume position atomically as a load option so MPV
                    # honors it as soon as the file is ready. Setting time-pos via
                    # a follow-up command races with the asynchronous load and is
                    # unreliable for network streams (e.g. YouTube Music), where
                    # the seek can fail silently or be re-applied later, blocking
                    # subsequent user-initiated seeks.
                    loadfile_options["start"] = f"{normalized_start_seconds:.3f}"
            if pause_on_start:
                self._player.pause = True
            else:
                self._player.pause = False
            # A fresh load clears any previous end-of-track state so the next
            # eof-reached transition is detected. A True left over from the
            # file we just replaced is ignored until the property goes false.
            if self._loaded_media_path or self._eof_reached_state:
                self._begin_replacement()
            else:
                self._playback_epoch += 1
                self._eof_reached_state = False
            # The A-B loop points are options in MPV and would survive into the
            # next file; they belong to the media they were marked on.
            self.clear_ab_loop()
            self._media_replaygain_known = False
            # Uma carga nova esquece a fala anterior. Pausa e retomada não
            # passam por aqui, então não repetem a legenda.
            self._subtitle_epoch += 1
            self._file_loading = True
            self._requested_entry_id = None
            try:
                self._player.loadfile(media.path, "replace", **loadfile_options)
            except Exception:
                self._file_loading = False
                raise
            self._requested_entry_id = self._playlist_entry_id_at(0)
            self._loaded_media_path = media.path
            self._needs_load = False
            return
        self._player.pause = False

    def _apply_media_http_headers(self, media: MPVMedia | None = None):
        current_media = self._media if media is None else media
        raw_http_headers = getattr(current_media, "http_headers", None) if current_media is not None else None
        normalized_http_header_fields = []
        if isinstance(raw_http_headers, dict):
            for key, value in raw_http_headers.items():
                normalized_key = str(key or "").strip()
                normalized_value = str(value or "").strip()
                if not normalized_key or not normalized_value:
                    continue
                normalized_http_header_fields.append(f"{normalized_key}: {normalized_value}")

        self._set_option("http-header-fields", normalized_http_header_fields)

    def pause(self):
        self._player.pause = True

    def stop(self):
        self._begin_replacement()
        self._update_silence_state(lambda tracker: tracker.mark_discontinuity())
        try:
            self._player.stop()
        finally:
            self._needs_load = self._media is not None

    def release(self):
        try:
            self._player.stop()
        except Exception:
            pass
        self._player.terminate()

    def is_playing(self):
        try:
            return not bool(self._player.pause) and not self._core_is_idle()
        except Exception:
            return False

    def audio_set_volume(self, volume):
        try:
            self._player.volume = max(0, min(100, int(volume)))
        except Exception:
            pass

    def audio_set_mute(self, muted):
        # A propriedade mute do mpv é separada do volume: silenciar não mexe no volume do usuário.
        try:
            self._player.mute = bool(muted)
        except Exception:
            pass

    def set_rate(self, rate):
        try:
            base_rate = max(0.25, min(4.0, float(rate)))
        except (TypeError, ValueError):
            return
        with self._silence_lock:
            self._base_rate = base_rate
            self._apply_speed_locked()

    def get_rate(self):
        """A velocidade escolhida, sem a aceleração passageira do pular silêncio."""
        return self._base_rate

    def list_audio_output_devices(self) -> list[AudioOutputDevice]:
        raw_devices = self._get_runtime_property("audio-device-list", default=[])
        return self._parse_audio_output_device_list(raw_devices)

    @staticmethod
    def _parse_audio_output_device_list(raw_devices) -> list[AudioOutputDevice]:
        devices: list[AudioOutputDevice] = []
        if not isinstance(raw_devices, list):
            return devices
        for raw_device in raw_devices:
            device = audio_output_device_from_mpv_entry(raw_device)
            if device is not None and device.device_id:
                devices.append(device)
        return devices

    def observe_audio_output_devices(self, callback: Callable[[list[AudioOutputDevice]], None]) -> None:
        def _on_audio_device_list_change(_property_name, raw_value):
            try:
                devices = self._parse_audio_output_device_list(raw_value)
            except Exception:
                return
            try:
                callback(devices)
            except Exception:
                pass

        try:
            self._player.observe_property("audio-device-list", _on_audio_device_list_change)
        except Exception:
            pass

    def get_audio_output_device(self) -> str:
        current_device = str(self._get_option("audio-device", default="") or "").strip()
        if not current_device:
            return ""
        if current_device.casefold() in {"auto", "default"}:
            return ""
        if sys.platform.startswith("win") and current_device.casefold() == "wasapi":
            return ""
        normalized_device = normalize_audio_output_device_id(current_device)
        if not is_selectable_audio_output_device_id(normalized_device):
            return ""
        return normalized_device

    def set_audio_output_device(self, device_id: str):
        normalized_device_id = normalize_audio_output_device_id(device_id)
        if normalized_device_id and not is_selectable_audio_output_device_id(normalized_device_id):
            normalized_device_id = ""
        _logger.debug(
            "Setting audio output device to %r",
            normalized_device_id or "(system default)",
        )
        self._set_option(
            "audio-device",
            normalized_device_id or self._default_audio_output_option_value(),
        )

    def reload_audio_output(self) -> bool:
        """Force MPV to reinitialize the audio output without reloading the
        file.

        MPV exposes the ``ao-reload`` command precisely for this scenario
        (a device was added/removed/changed). Without it, simply writing a new
        value to ``audio-device`` is not always enough, especially when the
        previous AO has fallen back to ``null`` after a device disappeared:
        MPV will keep using the null AO until a reload is requested.
        """
        for command_name in ("ao-reload", "audio-reload"):
            try:
                self._player.command(command_name)
                return True
            except Exception:
                continue
        return False

    _DIAGNOSTIC_PROPERTIES = (
        "pause",
        "core-idle",
        "paused-for-cache",
        "time-pos",
        "demuxer-cache-duration",
        "cache-buffering-state",
        "current-ao",
        "audio-device",
        "audio-out-params",
    )

    def get_diagnostics(self) -> dict:
        """Estado do MPV que ajuda a explicar um corte de áudio (só leitura, nunca levanta erro)."""
        return {name: self._get_runtime_property(name) for name in self._DIAGNOSTIC_PROPERTIES}

    def is_fully_cached(self) -> bool:
        """True quando a mídia inteira (do começo ao fim) já está no cache do MPV.

        Só streams de rede usam o cache; para arquivo local o MPV não informa isso
        e o resultado é False.
        """
        state = self._get_runtime_property("demuxer-cache-state", default=None)
        if not isinstance(state, dict):
            return False
        return bool(state.get("eof-cached")) and bool(state.get("bof-cached"))

    def get_current_audio_output(self) -> str:
        """Return MPV's currently active audio output (e.g. ``wasapi`` or
        ``null``).

        Returns an empty string if the value cannot be read. ``"null"``
        indicates that MPV is silently dropping audio because no real device
        was available, which is what ``audio-fallback-to-null=yes`` produces
        when the active device disappears.
        """
        try:
            value = self._get_runtime_property("current-ao", default="")
        except Exception:
            return ""
        return str(value or "").strip()

    def snapshot_playback_state(self):
        """Return ``(time_pos_seconds, paused)`` for the currently loaded media.

        Returns ``None`` when no media is loaded or the state cannot be read.
        Callers can later replay this snapshot via :meth:`restore_playback_state`
        to recover from MPV's audio-chain reinitialization, which on some
        backends can rewind the file or flip the pause state asynchronously.
        """
        if not self._loaded_media_path:
            return None
        try:
            raw_time_pos = self._player.time_pos
        except Exception:
            raw_time_pos = None
        if raw_time_pos is None:
            time_pos_seconds = None
        else:
            try:
                time_pos_seconds = max(0.0, float(raw_time_pos))
            except (TypeError, ValueError):
                time_pos_seconds = None
        try:
            paused = bool(self._player.pause)
        except Exception:
            paused = None
        if time_pos_seconds is None and paused is None:
            return None
        return (time_pos_seconds, paused)

    def restore_playback_state(self, snapshot) -> bool:
        """Re-apply a snapshot from :meth:`snapshot_playback_state`.

        Returns ``True`` when the live state already matched the snapshot or
        was successfully nudged back toward it. Callers can poll this method a
        few times after changing ``audio-device`` to defeat the asynchronous
        rewind/pause that some MPV audio backends perform when the audio chain
        is reinitialized (e.g. on Bluetooth disconnect/reconnect).
        """
        if not snapshot or not self._loaded_media_path:
            return False
        target_time_pos, target_paused = snapshot
        adjusted = False
        if target_time_pos is not None:
            try:
                current_time_pos = self._player.time_pos
            except Exception:
                current_time_pos = None
            try:
                current_time_pos = float(current_time_pos) if current_time_pos is not None else None
            except (TypeError, ValueError):
                current_time_pos = None
            # Only seek back when MPV has clearly rewound (or jumped backward).
            # A small tolerance avoids fighting the user's own seeking.
            if current_time_pos is None or current_time_pos + 0.75 < target_time_pos:
                try:
                    self._player.time_pos = target_time_pos
                    adjusted = True
                except Exception:
                    pass
        if target_paused is not None:
            try:
                current_paused = bool(self._player.pause)
            except Exception:
                current_paused = None
            if current_paused is not None and current_paused != target_paused:
                try:
                    self._player.pause = target_paused
                    adjusted = True
                except Exception:
                    pass
        return adjusted

    def _position_seconds(self, property_name):
        try:
            raw = self._get_runtime_property(property_name, default=None)
            if raw is None:
                return None
            return max(0.0, float(raw))
        except (TypeError, ValueError):
            return None

    def is_loading(self) -> bool:
        """O MPV recebeu a mídia, mas ainda não terminou de abri-la."""
        return bool(self._file_loading)

    def get_time(self):
        # ``time-pos`` is the seek position. On some network streams it stays at
        # 0 while audio plays and ``duration`` is already known; ``playback-time``
        # is the clock the listener hears. Prefer it only in that case so seeks
        # and local files keep using ``time-pos``.
        if self._file_loading:
            return -1
        time_pos = self._position_seconds("time-pos")
        if time_pos is None or time_pos < 0.5:
            playback_time = self._position_seconds("playback-time")
            if playback_time is not None and (time_pos is None or playback_time > time_pos + 0.5):
                return int(round(playback_time * 1000))
        if time_pos is None:
            return -1
        return int(round(time_pos * 1000))

    def get_public_playback_labels(self) -> tuple[str, str]:
        """Tagged display metadata only; do not fall back to paths or URLs."""
        raw = self._get_runtime_property("metadata", default={})
        if not isinstance(raw, dict):
            return "", ""
        tags = {key.casefold(): value for key, value in raw.items() if isinstance(key, str) and isinstance(value, str)}
        return tags.get("icy-title") or tags.get("title", ""), tags.get("artist", "")

    def get_current_media_title(self) -> str:
        metadata_candidates = (
            self._get_runtime_property("metadata/by-key/icy-title", default=""),
            self._get_runtime_property("metadata/by-key/title", default=""),
            self._get_runtime_property("media-title", default=""),
        )
        for candidate in metadata_candidates:
            normalized_candidate = str(candidate or "").strip()
            if normalized_candidate:
                return normalized_candidate
        return ""

    def get_length(self):
        # MPV reports the DVR window of a live HLS (a few tens of seconds) as its
        # duration. A live has no length, and callers treat "unknown" (-1) as
        # "no end to crossfade into, prefetch for, or resume from".
        if self._media is not None and self._media.is_live:
            return -1
        if self._file_loading:
            return -1
        try:
            duration = self._player.duration
        except Exception:
            return -1
        if duration is None:
            return -1
        try:
            return int(round(float(duration) * 1000))
        except (TypeError, ValueError):
            return -1

    def get_chapter_list(self):
        """A propriedade ``chapter-list`` do MPV: ``[{"title": ..., "time": segundos}]``.

        Vazia enquanto o arquivo carrega, para mídia sem capítulos e para transmissões
        ao vivo, cujos "capítulos" são só os pedaços do HLS.
        """
        if self._media is not None and self._media.is_live:
            return []
        entries = self._get_runtime_property("chapter-list", default=None)
        if not isinstance(entries, (list, tuple)):
            return []
        return [dict(entry) for entry in entries if isinstance(entry, dict)]

    def set_time(self, milliseconds):
        try:
            self._player.time_pos = max(0.0, float(milliseconds) / 1000.0)
        except Exception:
            pass

    def set_position(self, position):
        try:
            percentage = max(0.0, min(1.0, float(position))) * 100.0
            self._player.percent_pos = percentage
        except Exception:
            pass

    def set_audio_filters(self, filter_chain: str, *, replaygain_replaces: str = ""):
        """Escreve a cadeia ``af``.

        *replaygain_replaces* é o filtro da cadeia que o ReplayGain substitui (a
        normalização de volume): ele sai da cadeia enquanto a mídia carregada
        tem ReplayGain e o modo está ligado, para o volume não ser ajustado duas
        vezes.
        """
        with self._filter_lock:
            self._requested_audio_filter_chain = filter_chain or ""
            self._replaygain_replaces = replaygain_replaces or ""
            self._write_audio_filters(self._effective_audio_filter_chain())

    def _effective_audio_filter_chain(self):
        chain = self._requested_audio_filter_chain or ""
        if self._replaygain_mode != "no" and self._media_has_replaygain and self._replaygain_replaces:
            chain = remove_filter_from_chain(chain, self._replaygain_replaces)
        return chain

    def _write_audio_filters(self, filter_chain: str):
        filter_chain = filter_chain or ""
        # Clearing a chain that was never set would still make MPV rebuild the
        # audio chain, an audible glitch on a media that is already playing.
        if not filter_chain and not getattr(self, "_audio_filters_applied", True):
            return
        # The same goes for writing the chain that is already there. Labelled
        # filters are the exception: `af-command` changes them in place, so
        # writing the chain again is how they go back to their initial values.
        # The silence detector is labelled only so its metadata can be read;
        # nothing changes it in place, and writing it again would restart it.
        if filter_chain == getattr(self, "_audio_filter_chain", None) and not _has_commandable_label(filter_chain):
            return
        try:
            self._player["af"] = filter_chain
            self._audio_filters_applied = bool(filter_chain)
            self._audio_filter_chain = filter_chain
        except Exception:
            return
        # A new chain restarts the detector, and the metadata MPV still holds
        # belongs to the old one.
        self._update_silence_state(
            lambda tracker: tracker.set_enabled(chain_has_silence_detect(filter_chain)) | tracker.mark_discontinuity()
        )

    # ------------------------------------------------------------------
    # ReplayGain
    def set_replaygain_mode(self, mode: str):
        """Liga o ReplayGain do MPV (``off``, ``track`` ou ``album``)."""
        value = mpv_replaygain_value(mode)
        with self._filter_lock:
            if value == self._replaygain_mode:
                return
            try:
                self._set_option("replaygain", value)
            except Exception:
                _logger.warning("Could not set MPV replaygain to %s", value)
                return
            self._replaygain_mode = value
            self._rewrite_filters_if_changed()

    def get_replaygain_mode(self) -> str:
        return self._replaygain_mode

    def media_has_replaygain(self) -> bool:
        """Se a mídia carregada tem ReplayGain gravado (só se sabe depois de o MPV abri-la)."""
        return self._media_replaygain_known and self._media_has_replaygain

    def _refresh_replaygain_for_media(self):
        try:
            track_list = self._player.track_list
        except Exception:
            track_list = None
        has_replaygain = track_list_has_replaygain(track_list)
        with self._filter_lock:
            self._media_has_replaygain = has_replaygain
            self._media_replaygain_known = True
            self._rewrite_filters_if_changed()

    def _rewrite_filters_if_changed(self):
        """Reescreve a cadeia só se a parte do ReplayGain mudou: reescrever à toa reinicia os filtros."""
        if self._requested_audio_filter_chain is None:
            return
        effective = self._effective_audio_filter_chain()
        if effective != (getattr(self, "_audio_filter_chain", None) or ""):
            self._write_audio_filters(effective)

    # ------------------------------------------------------------------
    # Repetição A-B
    def set_ab_loop(self, start_ms, end_ms) -> bool:
        """Repete de *start_ms* a *end_ms* (milissegundos) até ``clear_ab_loop``."""
        try:
            start_seconds = max(0.0, float(start_ms) / 1000.0)
            end_seconds = max(0.0, float(end_ms) / 1000.0)
        except (TypeError, ValueError):
            return False
        if end_seconds <= start_seconds:
            return False
        try:
            # B first, then A: with only A set MPV would already loop the whole
            # end of the file back to it.
            self._set_option("ab-loop-b", end_seconds)
            self._set_option("ab-loop-a", start_seconds)
        except Exception:
            _logger.warning("Could not set the A-B loop", exc_info=True)
            self.clear_ab_loop()
            return False
        return True

    def clear_ab_loop(self):
        # B first: with only B set, MPV would loop from the start of the file to B.
        for option_name in ("ab-loop-b", "ab-loop-a"):
            try:
                self._set_option(option_name, "no")
            except Exception:
                pass

    def get_ab_loop(self):
        """``(início, fim)`` em milissegundos, ou ``None`` quando não há repetição A-B."""
        points = []
        for option_name in ("ab-loop-a", "ab-loop-b"):
            value = self._get_option(option_name, default=None)
            try:
                points.append(int(round(float(value) * 1000)))
            except (TypeError, ValueError):
                return None
        start_ms, end_ms = points
        if end_ms <= start_ms:
            return None
        return start_ms, end_ms

    def list_audio_tracks(self) -> list[dict]:
        tracks = self._get_runtime_property("track-list", default=[])
        if not isinstance(tracks, list):
            return []
        return [
            track for track in tracks
            if isinstance(track, dict) and track.get("type") == "audio" and type(track.get("id")) is int
        ]

    def set_audio_track(self, track_id: int) -> None:
        self._set_option("aid", track_id)
        if self._media is not None:
            self._media.audio_track_id = track_id

    def subtitle_epoch(self) -> int:
        """Muda a cada arquivo carregado. Quem fala usa isso para não repetir a fala anterior."""
        return int(getattr(self, "_subtitle_epoch", 0))

    def get_subtitle_text(self) -> str:
        return _subtitle_property_text(self._get_runtime_property("sub-text", default=""))

    def list_subtitle_tracks(self) -> list[dict]:
        raw_tracks = self._get_runtime_property("track-list", default=[]) or []
        tracks = []
        if not isinstance(raw_tracks, list):
            return tracks
        for entry in raw_tracks:
            if not isinstance(entry, dict) or str(entry.get("type") or "") != "sub":
                continue
            tracks.append(
                {
                    "id": entry.get("id"),
                    "title": str(entry.get("title") or ""),
                    "lang": str(entry.get("lang") or ""),
                    "external": bool(entry.get("external")),
                    "selected": bool(entry.get("selected")),
                    "image": bool(entry.get("image")),
                    "codec": str(entry.get("codec") or ""),
                }
            )
        return tracks

    def set_subtitle_track(self, track_id) -> None:
        """Seleciona a legenda. ``None`` desliga (``sid=no``)."""
        if track_id in (None, "", "no"):
            self._set_option("sid", "no")
            return
        self._set_option("sid", int(track_id))

    def _add_sibling_subtitles(self) -> None:
        """Carrega ``nome.srt`` e ``nome.pt-BR.srt`` sem pegar letra nem outro título."""
        media = self._media
        files = sibling_subtitle_files(getattr(media, "path", "") if media is not None else "")
        if not files:
            return
        # A correspondência exata vem primeiro e fica selecionada. As outras
        # entram na lista para o usuário escolher.
        preferred = files[0]
        ordered = [path for path in files if path != preferred] + [preferred]
        for path in ordered:
            try:
                self._player.command("sub-add", path, "select" if path == preferred else "auto")
            except Exception:
                _logger.debug("Could not add sibling subtitle %s", path, exc_info=True)

    def add_subtitle_file(self, path: str) -> None:
        """Carrega um arquivo externo e o torna a legenda ativa."""
        self._player.command("sub-add", str(path), "select")

    def command_audio_filter(self, label, command, argument, target="all"):
        try:
            self._player.command(
                "af-command",
                str(label),
                str(command),
                str(argument),
                str(target),
            )
            return True
        except Exception:
            return False


class MPVInstance:
    def __init__(self, *, video_output_enabled: bool = True, audio_output_device_id: str = ""):
        self._video_output_enabled = video_output_enabled
        self._audio_output_device_id = normalize_audio_output_device_id(audio_output_device_id)

    def media_player_new(self):
        return MPVPlayer(
            video_output_enabled=self._video_output_enabled,
            audio_output_device_id=self._audio_output_device_id,
        )

    def media_new(self, media_path, *, http_headers=None, is_live=False, video=None, audio_track_id=None):
        return MPVMedia(
            path=str(media_path or "").strip(),
            http_headers=dict(http_headers or {}),
            is_live=bool(is_live),
            video=video,
            audio_track_id=audio_track_id,
        )

    def release(self):
        return None


def _subtitle_property_text(value) -> str:
    if value is None:
        return ""
    if isinstance(value, bytes):
        return value.decode("utf-8", errors="replace")
    return str(value)


def create_player_instance(*, video_output_enabled: bool = True, audio_output_device_id: str = ""):
    return MPVInstance(
        video_output_enabled=video_output_enabled,
        audio_output_device_id=audio_output_device_id,
    )
