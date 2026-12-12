import contextlib
import queue
import sys
import threading
import time


from ...i18n import _
import wx

from ...autodj.sound_effects import transition_sound_path
from ...log import get_logger
from ...mpv_backend import PlayerEventType, create_player_instance
from ...equalizer.loudness import build_mpv_normalization_filter
from ...replaygain import normalize_replaygain_mode
from ...silence_skip import build_silence_detect_filter
from .helpers import is_youtube_music_media
from .live import is_live_media
from .announcer import cut_track_announcement
from .monitor import monitoring_enabled, playback_output_volume, track_output_volume
from ...announcements import ANNOUNCE_ERRORS


_logger = get_logger(__name__)

# Uma faixa que tocou menos que isto (contado enquanto a posição dela anda)
# ainda não pegou: um erro nela pula para a próxima. Tocou mais, o erro é
# avisado, não pulado. Conta pela posição, não pelo ``file-loaded``: a faixa
# pré-carregada abre muito antes de ser ouvida, e um stream pode abrir e travar.
EARLY_PLAYBACK_FAILURE_WINDOW_S = 5.0


class PlayerBackendMixin:
    def _video_output_enabled(self):
        return not bool(getattr(self.settings, "disable_video_output", False))

    def _player_showed_live_video(self, player_key):
        return player_key in getattr(self, "_live_video_player_keys", ())

    def _mark_player_showing_live_video(self, player_key):
        if not hasattr(self, "_live_video_player_keys"):
            self._live_video_player_keys = set()
        self._live_video_player_keys.add(player_key)

    def _create_player_backend(self, adopted=None):
        """Create the two player slots; *adopted* fills the first with a player that is already playing."""
        self._playback_request_serial = 0
        self._pending_playback_request_serial = None
        self._playback_backend_lock = threading.Lock()
        self._playback_queue = queue.Queue()
        self._playback_worker = threading.Thread(target=self._playback_worker_loop, daemon=True)
        self._player_keys = ("primary", "secondary")
        self._player_instances = {}
        self._players = {}
        self._player_event_managers = {}
        self._player_loaded_media_paths = {}
        self._player_playback_request_serials = {}
        self._autodj_sound_instance = None
        self._autodj_sound_player = None
        self._current_track_gain_db = 0.0
        for player_key in self._player_keys:
            adopted_player = None
            if adopted is not None and player_key == self._player_keys[0]:
                instance, adopted_player = adopted.instance, adopted.player
                # Its previous owner's listeners must not hear this window's playback.
                adopted_player.event_manager().clear()
            else:
                instance = self._build_player_instance()
            self._player_instances[player_key] = instance
            player, event_manager = self._create_managed_player(player_key, instance, player=adopted_player)
            self._players[player_key] = player
            self._player_event_managers[player_key] = event_manager
            self._player_loaded_media_paths[player_key] = None

        self._active_player_key = self._player_keys[0]
        self.instance = self._player_instances[self._active_player_key]
        self.player = self._players[self._active_player_key]
        self._create_autodj_sound_player()
        self._crossfade_state = None
        # Cache of the last window binding applied by `_bind_player_to_window`.
        # Keyed by (handle, players_generation) so we skip redundant native
        # re-parenting during EVT_SIZE storms (the handle never changes while
        # dragging the border) and on repeated binds, while still rebinding
        # whenever the active tab's handle changes or the players are rebuilt.
        self._players_generation = 0
        self._bound_video_binding = None
        self._known_audio_output_device_labels = {}
        self._audio_device_observer_installed = False
        self._last_healthy_playback_snapshot = None
        # ``None`` until the first audio-device-list event is processed; this
        # avoids treating the initial population of the device list as a
        # "reconnect" and triggering the SMTC pause-suppression window for no
        # reason on startup.
        self._known_audio_output_device_ids = None
        # When a Bluetooth/USB audio device reconnects, AVRCP-class accessories
        # (Echo/Alexa, headphones, speakers) routinely send a spurious PAUSE
        # via SMTC right after the A2DP link is restored. We ignore SMTC pause
        # commands during a short window after each detected reappearance so
        # the user doesn't have to press play again on every reconnect.
        self._suppress_smtc_pause_until = 0.0
        self._playback_worker.start()
        self._install_audio_output_device_observer()
        self._validate_initial_audio_output_device()
        _logger.info("Playback backend initialized")

    def _build_player_instance(self):
        return create_player_instance(
            video_output_enabled=self._video_output_enabled(),
            audio_output_device_id=self._selected_audio_output_device_id(),
        )

    def _create_autodj_sound_player(self):
        try:
            self._autodj_sound_instance = create_player_instance(
                video_output_enabled=False,
                audio_output_device_id=self._current_audio_output_device_id(),
            )
            self._autodj_sound_player = self._autodj_sound_instance.media_player_new()
            return True
        except Exception as exc:
            self._release_autodj_sound_player()
            _logger.warning("AutoDJ sound player could not be initialized: %s", exc)
            return False

    def _play_autodj_transition_sound(self, profile):
        path = transition_sound_path(profile)
        if path is None or self._autodj_sound_player is None:
            return False

        try:
            media = self._autodj_sound_instance.media_new(str(path))
            self._autodj_sound_player.stop()
            self._autodj_sound_player.set_media(media)
            self._autodj_sound_player.audio_set_volume(playback_output_volume(self))
            self._autodj_sound_player.play()
            return True
        except Exception as exc:
            _logger.debug("AutoDJ transition sound could not be played: %s", exc)
            return False

    def _release_autodj_sound_player(self):
        player = getattr(self, "_autodj_sound_player", None)
        if player is not None:
            try:
                player.release()
            except Exception:
                pass
        instance = getattr(self, "_autodj_sound_instance", None)
        if instance is not None:
            try:
                instance.release()
            except Exception:
                pass
        self._autodj_sound_player = None
        self._autodj_sound_instance = None

    def _instance_for_player(self, player_key=None):
        if player_key is None:
            player_key = getattr(self, "_active_player_key", None)

        player_instances = getattr(self, "_player_instances", None)
        if player_instances:
            instance = player_instances.get(player_key)
            if instance is not None:
                return instance

        return getattr(self, "instance", None)

    def _create_managed_player(self, player_key, instance=None, *, player=None):
        target_instance = instance or self._instance_for_player(player_key)
        if target_instance is None:
            raise RuntimeError(_("Instância do backend de reprodução indisponível para o player."))

        if player is None:
            player = target_instance.media_player_new()
        try:
            player.video_set_key_input(False)
        except Exception:
            pass
        try:
            player.video_set_mouse_input(False)
        except Exception:
            pass
        event_manager = player.event_manager()
        event_manager.event_attach(
            PlayerEventType.MEDIA_PLAYER_END_REACHED,
            self._on_media_end_reached,
            player_key,
        )
        event_manager.event_attach(
            PlayerEventType.MEDIA_PLAYER_PLAYING,
            self._on_media_player_playing,
            player_key,
        )
        event_manager.event_attach(
            PlayerEventType.MEDIA_PLAYER_ERROR,
            self._on_media_player_error,
            player_key,
        )
        event_manager.event_attach(
            PlayerEventType.MEDIA_PLAYER_LIVE_ENDED,
            self._on_media_live_ended,
            player_key,
        )
        on_subtitle_text = getattr(self, "_on_subtitle_text", None)
        if callable(on_subtitle_text):
            event_manager.event_attach(
                PlayerEventType.MEDIA_PLAYER_SUBTITLE_TEXT,
                on_subtitle_text,
                player_key,
            )
        return player, event_manager

    def _managed_player(self, player_key=None):
        if player_key is None:
            player_key = getattr(self, "_active_player_key", None)

        if not hasattr(self, "_players"):
            return None

        return self._players.get(player_key)

    def _inactive_player_key(self):
        for player_key in getattr(self, "_player_keys", ()):
            if player_key != getattr(self, "_active_player_key", None):
                return player_key
        return None

    def _set_active_player(self, player_key):
        player = self._managed_player(player_key)
        if player is None:
            return None

        previous_key = getattr(self, "_active_player_key", None)
        self._active_player_key = player_key
        self.instance = self._instance_for_player(player_key)
        self.player = player
        # Troca de slot (crossfade): a legenda do player que entra já pode estar
        # na tela, sem um evento novo de ``sub-text``.
        if previous_key != player_key:
            note_subtitle_seek = getattr(self, "_note_subtitle_seek", None)
            if callable(note_subtitle_seek):
                note_subtitle_seek()
        return player

    def _player_loaded_media_path(self, player_key=None):
        if player_key is None:
            player_key = getattr(self, "_active_player_key", None)
        return str(getattr(self, "_player_loaded_media_paths", {}).get(player_key) or "").strip() or None

    def _set_player_loaded_media_path(self, player_key, media_path):
        if not hasattr(self, "_player_loaded_media_paths"):
            return
        self._player_loaded_media_paths[player_key] = str(media_path or "").strip() or None

    def _recreate_player_slot(self, player_key, *, index=None):
        lock = getattr(self, "_playback_backend_lock", None)
        with lock if lock is not None else contextlib.nullcontext():
            existing_player = self._managed_player(player_key)
            if existing_player is not None:
                try:
                    existing_player.stop()
                except Exception:
                    pass
                try:
                    existing_player.release()
                except Exception:
                    pass

            existing_instance = getattr(self, "_player_instances", {}).get(player_key)
            if existing_instance is not None:
                try:
                    existing_instance.release()
                except Exception:
                    pass

            instance = self._build_player_instance()
            self._player_instances[player_key] = instance
            player, event_manager = self._create_managed_player(player_key, instance)
            self._players[player_key] = player
            self._player_event_managers[player_key] = event_manager
            self._set_player_loaded_media_path(player_key, None)
            getattr(self, "_player_playback_request_serials", {}).pop(player_key, None)
            getattr(self, "_live_video_player_keys", set()).discard(player_key)
            self._players_generation += 1

            if player_key == getattr(self, "_active_player_key", None):
                self.instance = instance
                self.player = player

        self._bind_player_to_window(index=index)
        return player

    def _video_output_handle(self, index=None):
        if not self._video_output_enabled():
            return None

        video_panel = self._get_video_panel(index)
        if not video_panel:
            return None

        handle = video_panel.GetHandle()
        if not handle:
            return None

        try:
            return int(handle)
        except (TypeError, ValueError):
            return None

    def _on_media_end_reached(self, event, player_key):
        end_epoch = event if isinstance(event, int) else None
        wx.CallAfter(self._handle_player_end_reached, player_key, end_epoch)

    def _on_media_player_playing(self, _event, player_key):
        wx.CallAfter(self._handle_player_started, player_key)
        wx.CallAfter(self._smtc_refresh_if_active, player_key)

    def _on_media_player_error(self, event, player_key):
        error_detail = str(getattr(event, "detail", "") or "").strip()
        wx.CallAfter(self._handle_player_error, player_key, error_detail)

    def _handle_player_end_reached(self, player_key, end_epoch=None):
        player = self._managed_player(player_key) if hasattr(self, "_managed_player") else None
        current_epoch = player.playback_epoch() if player is not None and hasattr(player, "playback_epoch") else None
        if end_epoch is not None and current_epoch is not None and end_epoch != current_epoch:
            _logger.debug(
                "Ignoring end from an earlier load on slot %r (end=%s, current=%s).",
                player_key,
                end_epoch,
                current_epoch,
            )
            return

        pending_adoption = getattr(self, "_pending_adopted_playback", None)
        if pending_adoption is not None:
            # The inherited media ended before it was tied to a playlist.
            pending_adoption.ended = True
            return

        crossfade_state = getattr(self, "_crossfade_state", None)
        if crossfade_state and player_key == crossfade_state.get("outgoing_key"):
            _logger.debug("End reached on outgoing crossfade slot %r; marking ended.", player_key)
            crossfade_state["outgoing_ended"] = True
            return

        active_player_key = getattr(self, "_active_player_key", None)
        if player_key != active_player_key:
            _logger.debug(
                "End reached on non-active slot %r (active=%r); ignoring.", player_key, active_player_key
            )
            return

        self._loaded_media_ended = True
        # Já existe outra música carregando: o fim desta não deve avançar a lista.
        if self._media_start_is_pending():
            _logger.debug("End reached on slot %r while another media loads; not advancing.", player_key)
            return

        _logger.debug("End reached on active slot %r; handling media end.", player_key)
        self._handle_media_end()

    def _player_request_context(self, player_key, media_path):
        """O pedido que pôs ``media_path`` no slot, ou None se ele não é desta mídia."""
        request_contexts = getattr(self, "_player_request_contexts", None)
        context = request_contexts.get(player_key) if isinstance(request_contexts, dict) else None
        if not isinstance(context, dict) or not media_path or context.get("media_path") != media_path:
            return None
        return context

    def _note_active_playback_progress(self):
        """Soma o tempo em que a faixa ativa foi ouvida: a posição dela andou.

        Chamado pelo temporizador de progresso. Parada, pausada ou esperando a
        rede, a posição não anda e o tempo não conta.
        """
        player_key = getattr(self, "_active_player_key", None)
        context = self._player_request_context(player_key, self._player_loaded_media_path(player_key))
        player = self._managed_player(player_key) if context is not None else None
        if player is None:
            return
        try:
            playing = bool(player.is_playing())
            position_ms = player.get_time() if playing else None
        except Exception:
            return
        if position_ms is None or position_ms < 0:
            context.pop("last_position_ms", None)
            return
        now = time.monotonic()
        previous_position_ms = context.get("last_position_ms")
        previous_sample_at = context.get("last_sample_at")
        context["last_position_ms"] = position_ms
        context["last_sample_at"] = now
        if previous_position_ms is None or previous_sample_at is None or position_ms <= previous_position_ms:
            return
        if not context.get("heard_s"):
            # A faixa tocou: um 403 futuro nela merece uma nova tentativa.
            retried_keys = getattr(self, "_http_403_ytdlp_retried_media", None)
            if isinstance(retried_keys, set):
                retried_keys.discard((player_key, context.get("media_path")))
        context["heard_s"] = float(context.get("heard_s") or 0.0) + max(0.0, now - previous_sample_at)

    def _player_failed_before_starting(self, player_key, media_path):
        """True when the failing media had not really started playing yet.

        A track that was heard for a while and then hits an error (a dropped
        connection, say) is reported, not skipped: skipping is for tracks
        that never got going. Only the time its position was seen moving
        counts, so a stream that opens and then stalls, or a preloaded track
        that opened long before it was heard, still skips. Without the
        request of this media there is no way to tell, so it skips, as
        before; the skip counter still stops a run of failures.
        """
        context = self._player_request_context(player_key, media_path)
        if context is None:
            return True
        return float(context.get("heard_s") or 0.0) < EARLY_PLAYBACK_FAILURE_WINDOW_S

    def _handle_player_started(self, player_key):
        if player_key == getattr(self, "_active_player_key", None):
            self._loaded_media_ended = False
            self._refresh_active_runtime_stream_title(force=True)
            warn_image_subtitle = getattr(self, "_warn_image_subtitle_once", None)
            if callable(warn_image_subtitle):
                warn_image_subtitle(player_key)

        crossfade_state = getattr(self, "_crossfade_state", None)
        if not crossfade_state:
            return

        if crossfade_state.get("phase") != "pending":
            return

        if crossfade_state.get("incoming_key") != player_key:
            return

        if crossfade_state.get("autodj"):
            incoming_player = self._managed_player(player_key)
            if incoming_player is None or not incoming_player.is_playing():
                return

        self._begin_pending_crossfade()

    def _resolve_playlist_tab_index_for_media(self, media_path):
        active_index = self._get_active_playlist_index() if hasattr(self, "_get_active_playlist_index") else None
        if active_index is not None and hasattr(self, "_get_playlist_state"):
            active_state = self._get_playlist_state(active_index)
            if active_state and getattr(active_state, "current_media_path", None) == media_path:
                return active_index
        resolve_index = getattr(self, "_resolve_playlist_state_index", None)
        if callable(resolve_index):
            for candidate_state in getattr(self, "playlists", ()):
                if getattr(candidate_state, "current_media_path", None) == media_path:
                    resolved = resolve_index(candidate_state)
                    if resolved is not None and resolved >= 0:
                        return resolved
        return active_index

    def _error_recovery_context(self, player_key, media_path):
        context = self._player_request_context(player_key, media_path)
        if context is not None:
            return (
                context.get("tab_index"),
                int(context.get("auto_skip_direction", 0) or 0),
                context.get("revert_snapshot"),
            )
        return (
            self._resolve_playlist_tab_index_for_media(media_path),
            int(getattr(self, "_last_track_navigation_direction", 0) or 0),
            getattr(self, "_last_track_rollback_snapshot", None),
        )

    def _handle_player_error(self, player_key, error_detail=""):
        _logger.warning(
            "MPV playback error on player slot '%s' (%s)",
            player_key,
            error_detail or "no detail",
        )
        handle_preload_error = getattr(self, "_handle_preload_player_error", None)
        if callable(handle_preload_error) and handle_preload_error(player_key, error_detail):
            return
        crossfade_state = getattr(self, "_crossfade_state", None)
        media_path = self._player_loaded_media_path(player_key)
        tab_index, direction, revert_snapshot = self._error_recovery_context(player_key, media_path)
        is_http_403 = str(error_detail or "").strip().upper() == "HTTP 403"
        if is_http_403 and is_youtube_music_media(media_path):
            service = self._youtube_music_service_for_playback()
            get_cached_playback = getattr(service, "get_cached_stream_playback", None) if service is not None else None
            cached_playback = get_cached_playback(media_path) if callable(get_cached_playback) else None
            cached_resolver = str(getattr(cached_playback, "resolver", "") or "").strip()
            invalidate_cached = getattr(service, "invalidate_cached_stream", None) if service is not None else None
            if callable(invalidate_cached):
                invalidate_cached(media_path)

            next_playback_mode = (
                service.advance_stream_playback_after_http_403()
                if service is not None
                else ""
            )
            retried_keys = getattr(self, "_http_403_ytdlp_retried_media", None)
            if not isinstance(retried_keys, set):
                retried_keys = set()
                self._http_403_ytdlp_retried_media = retried_keys
            retry_key = (player_key, media_path)
            should_retry_without_youtubejs = (
                not next_playback_mode
                and cached_resolver == "youtubejs"
                and retry_key not in retried_keys
            )
            if next_playback_mode or should_retry_without_youtubejs:
                if should_retry_without_youtubejs:
                    retried_keys.add(retry_key)
                if hasattr(self, "_set_status_message"):
                    retry_message = _("O YouTube recusou a reprodução. Tentando outro perfil...")
                    self._set_status_message(
                        retry_message,
                        auto_clear_ms=0,
                    )
                if crossfade_state and crossfade_state.get("incoming_key") == player_key:
                    # O mesmo pedido sem o YouTube.js: senão ele devolve o mesmo link recusado.
                    if self._fallback_pending_crossfade_to_regular_playback(
                        allow_youtubejs=False if cached_resolver == "youtubejs" else None
                    ):
                        return
                elif player_key == getattr(self, "_active_player_key", None):
                    state = self._get_playlist_state(tab_index)
                    if state and state.current_media_path == media_path:
                        queue_kwargs = {
                            "tab_index": tab_index,
                            "announce_message": "",
                            "auto_skip_direction": direction,
                            "revert_snapshot": revert_snapshot,
                        }
                        if cached_resolver == "youtubejs":
                            queue_kwargs["allow_youtubejs"] = False
                        self._queue_media_start(media_path, **queue_kwargs)
                        return

        if not crossfade_state or crossfade_state.get("incoming_key") != player_key:
            active_player = self._managed_player(player_key)
            if (
                player_key == getattr(self, "_active_player_key", None)
                and active_player is not None
                and is_live_media(active_player.get_media())
            ):
                # A dropped connection on a live is worth retrying, unlike a track.
                self._handle_live_ended(player_key)
                return
            if player_key == getattr(self, "_active_player_key", None):
                recover = getattr(self, "_recover_after_playback_failure", None)
                if (
                    callable(recover)
                    and self._player_failed_before_starting(player_key, media_path)
                    and recover(
                        tab_index,
                        media_path,
                        direction=direction,
                        revert_snapshot=revert_snapshot,
                    )
                ):
                    return
                message = _("Não foi possível reproduzir a mídia.")
                if error_detail:
                    message = _("Não foi possível reproduzir a mídia: {detail}.").format(detail=error_detail)
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(message)
                self._announce(message, ANNOUNCE_ERRORS)
            return

        if self._fallback_pending_crossfade_to_regular_playback():
            return
        skip_running_incoming = getattr(self, "_skip_failed_running_crossfade_incoming", None)
        if callable(skip_running_incoming) and skip_running_incoming(
            player_key,
            media_path,
            tab_index=tab_index,
            direction=direction,
            revert_snapshot=revert_snapshot,
        ):
            return

        self._cancel_crossfade_transition(stop_incoming=True, stop_outgoing=False, invalidate_requests=False)
        self._announce(_("Não foi possível iniciar a próxima faixa para o crossfade."), ANNOUNCE_ERRORS)

    def _smtc_refresh_if_active(self, player_key):
        if player_key != getattr(self, "_active_player_key", None):
            return
        refresh_smtc = getattr(self, "_refresh_smtc_state", None)
        if callable(refresh_smtc):
            refresh_smtc()

    def _apply_volume_to_player(self, player_key, volume):
        player = self._managed_player(player_key)
        if player is None:
            return False

        try:
            player.audio_set_volume(max(0, min(100, int(volume))))
        except Exception:
            return False

        return True

    def _apply_current_volume(self):
        if not hasattr(self, "player"):
            return False

        if self._crossfade_state and self._crossfade_state.get("phase") == "running":
            return self._apply_crossfade_volumes()

        return self._apply_volume_to_player(self._active_player_key, track_output_volume(self))

    def _apply_playback_rate_to_player(self, player_key, rate):
        player = self._managed_player(player_key)
        if player is None:
            return False

        try:
            player.set_rate(rate)
        except Exception:
            return False

        return True

    def _apply_current_playback_rate(self):
        if not hasattr(self, "player"):
            return False

        return self._apply_playback_rate_to_player(self._active_player_key, getattr(self, "current_playback_rate", 1.0))

    def _pitch_shift_filter_segment(self):
        # Speed (mpv's `speed` property) already preserves pitch on its own via
        # scaletempo2, so this is a separate, deliberate pitch shift (changing
        # the key) via the rubberband filter's independent pitch-scale option.
        semitones = getattr(self, "current_pitch_semitones", 0)
        if not semitones:
            return ""

        pitch_scale = 2.0 ** (semitones / 12.0)
        return f"rubberband=pitch-scale={pitch_scale:.6f}"

    def _apply_audio_filter_chain_to_player(self, player, equalizer_chain="", extra_lavfi_filters=()):
        if player is None:
            return False

        filter_parts = [equalizer_chain] if equalizer_chain else []
        autodj_filters = [str(part) for part in extra_lavfi_filters if part]
        if autodj_filters:
            filter_parts.append(f"@autodj_mix:lavfi=[{','.join(autodj_filters)}]")
        pitch_filter = self._pitch_shift_filter_segment()
        if pitch_filter:
            filter_parts.append(pitch_filter)
        # Last, right before the speed change MPV adds on its own: the detector
        # has to see what is about to be played, not audio seconds ahead of it.
        silence_filter = build_silence_detect_filter(
            getattr(getattr(self, "settings", None), "audio_skip_silence_enabled", False)
        )
        if silence_filter:
            filter_parts.append(silence_filter)

        settings = getattr(self, "settings", None)
        # ReplayGain: o MPV aplica o ganho das tags, e a normalização sai da
        # cadeia nos arquivos que o têm (o ``MPVPlayer`` decide arquivo a arquivo).
        set_replaygain_mode = getattr(player, "set_replaygain_mode", None)
        if callable(set_replaygain_mode):
            try:
                set_replaygain_mode(normalize_replaygain_mode(getattr(settings, "audio_replaygain_mode", "")))
            except Exception:
                pass
        filter_chain = ",".join(filter_parts)
        normalization_filter = build_mpv_normalization_filter(getattr(settings, "audio_normalization_enabled", False))
        try:
            if callable(set_replaygain_mode):
                player.set_audio_filters(filter_chain, replaygain_replaces=normalization_filter)
            else:
                player.set_audio_filters(filter_chain)
        except Exception:
            return False

        return True

    def _shutdown_player_backend(self):
        self._begin_player_backend_shutdown()
        self._finish_player_backend_shutdown()

    def _begin_player_backend_shutdown(self):
        cut_track_announcement(self)
        self._cancel_crossfade_transition(stop_incoming=True, stop_outgoing=True, invalidate_requests=True)
        if hasattr(self, "_playback_queue"):
            self._playback_queue.put({"kind": "shutdown"})

    def _finish_player_backend_shutdown(self):
        if hasattr(self, "_playback_worker") and self._playback_worker.is_alive():
            self._playback_worker.join(timeout=1.0)
        for player_key in getattr(self, "_player_keys", ()):
            player = self._managed_player(player_key)
            if player is None:
                continue
            try:
                player.stop()
            except Exception:
                pass
            try:
                player.release()
            except Exception:
                pass

        for instance in getattr(self, "_player_instances", {}).values():
            try:
                instance.release()
            except Exception:
                pass

        self._release_autodj_sound_player()
        self._player_instances = {}

    def _stop_player(self, player_key, *, unload=False):
        player = self._managed_player(player_key)
        if player is None:
            return

        try:
            player.stop()
        except Exception:
            pass

        if unload:
            try:
                player.set_media(None)
            except Exception:
                pass
            self._set_player_loaded_media_path(player_key, None)

    def _stop_all_players(self, *, unload=False):
        for player_key in getattr(self, "_player_keys", ()):
            self._stop_player(player_key, unload=unload)

    def _bind_player_to_window(self, index=None):
        handle = self._video_output_handle(index)
        if not handle:
            return

        binding_key = (handle, getattr(self, "_players_generation", 0))
        if getattr(self, "_bound_video_binding", None) == binding_key:
            # Same handle and same player generation: the native surface is
            # already bound, so skip the redundant set_hwnd/set_xwindow calls
            # (this is the common case during resize storms and replays).
            return

        for player_key in getattr(self, "_player_keys", ()):
            player = self._managed_player(player_key)
            if player is None:
                continue

            try:
                if sys.platform.startswith("win"):
                    player.set_hwnd(handle)
                elif sys.platform.startswith("linux"):
                    player.set_xwindow(handle)
                elif sys.platform == "darwin":
                    player.set_nsobject(int(handle))
            except Exception:
                # Leave the cache unset so the next call retries the binding.
                self._bound_video_binding = None
                continue

        self._bound_video_binding = binding_key

    def _reset_player(self):
        active_player_key = getattr(self, "_active_player_key", self._player_keys[0])
        self._release_autodj_sound_player()
        lock = getattr(self, "_playback_backend_lock", None)
        with lock if lock is not None else contextlib.nullcontext():
            for player_key in getattr(self, "_player_keys", ()):
                player = self._managed_player(player_key)
                if player is None:
                    continue
                try:
                    player.release()
                except Exception:
                    pass

            for instance in getattr(self, "_player_instances", {}).values():
                try:
                    instance.release()
                except Exception:
                    pass

            self._player_instances = {}
            self._players = {}
            self._player_event_managers = {}
            self._player_loaded_media_paths = {}
            self._player_playback_request_serials = {}
            for player_key in self._player_keys:
                instance = self._build_player_instance()
                self._player_instances[player_key] = instance
                player, event_manager = self._create_managed_player(player_key, instance)
                self._players[player_key] = player
                self._player_event_managers[player_key] = event_manager
                self._player_loaded_media_paths[player_key] = None

        self._players_generation += 1
        self._crossfade_state = None
        resume_silence_skip = getattr(self, "_set_silence_skip_suspended", None)
        if callable(resume_silence_skip):
            resume_silence_skip(False)
        stop_crossfade_timer = getattr(self, "_stop_crossfade_timer", None)
        if callable(stop_crossfade_timer):
            stop_crossfade_timer()
        self._set_active_player(active_player_key if active_player_key in self._players else self._player_keys[0])
        self._create_autodj_sound_player()
        self._audio_device_observer_installed = False
        if monitoring_enabled(getattr(self, "settings", None)):
            self._refresh_monitor_output()
        self._bind_player_to_window()
        self._apply_equalizer_state()
        self._apply_current_volume()
        self._apply_current_playback_rate()
        self._update_time_bar()
