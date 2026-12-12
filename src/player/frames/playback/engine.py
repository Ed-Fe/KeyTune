import contextlib
import queue
import sys
import threading


from ...i18n import _
import wx

from ...library import is_audio_playback_media
from ...radio.media import is_radio_media
from ...youtube_music.live_streams import LiveEndedError
from ...youtube_music.streams import is_missing_javascript_runtime_error_message
from ...youtube_music.youtubejs_runtime import PlaybackRequestSupersededError, stream_resolution_context
from .helpers import is_youtube_music_media
from .monitor import monitoring_enabled, playback_output_volume
from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_TRACK_CHANGE


class PlaybackEngineMixin:
    def _initialize_player_state(self):
        self._bind_player_to_window()
        self._remote_media_metadata_request_serial = 0
        self._last_runtime_stream_title = ""
        self._next_runtime_stream_title_refresh = 0.0
        if self.settings.restore_session_on_startup and self._restore_session():
            return

        self._update_title()
        if getattr(self, "_pending_adopted_playback", None) is None:
            self._announce(_("Nenhuma mídia tocando agora."), ANNOUNCE_ERRORS)

    def _next_playback_request_serial(self):
        self._playback_request_serial += 1
        return self._playback_request_serial

    def _media_start_is_pending(self):
        # The UI is built (and the time bar drawn) before the backend creates
        # the request serials: nothing can be pending yet.
        pending_serial = getattr(self, "_pending_playback_request_serial", None)
        return pending_serial is not None and pending_serial == getattr(self, "_playback_request_serial", None)

    def _active_player_start_is_pending(self):
        """Uma mídia nova ainda está abrindo no player ativo, fora de um crossfade.

        Até ela entrar, o player continua com a anterior (tocando, pausada ou no
        fim): o que ele diz de posição e duração não é da mídia que a playlist
        já mostra como atual.
        """
        if self._media_start_is_pending():
            contexts = getattr(self, "_player_request_contexts", None)
            context = contexts.get(getattr(self, "_active_player_key", None)) if isinstance(contexts, dict) else None
            return (
                isinstance(context, dict)
                and not context.get("crossfade")
                and context.get("serial") == self._pending_playback_request_serial
            )
        # O pedido já foi entregue ao player, mas o MPV ainda está abrindo o
        # arquivo: até lá a posição e a duração ainda não são da mídia nova.
        is_loading = getattr(getattr(self, "player", None), "is_loading", None)
        return callable(is_loading) and is_loading() is True

    def _resolve_playback_request_details(self, request):
        request_serial = request.get("serial")
        allow_youtubejs = request.get("allow_youtubejs")
        if request.get("expect_live") or request.get("live_reconnect"):
            # Já se sabe que é uma transmissão ao vivo, que o YouTube.js não abre:
            # vai direto ao yt-dlp, sem esperar o YouTube.js falhar primeiro.
            allow_youtubejs = False
        with stream_resolution_context(
            channel="playback",
            is_cancelled=lambda: request_serial != self._playback_request_serial,
            allow_youtubejs=allow_youtubejs,
        ):
            return self._resolve_media_for_playback_details(request["media_path"])

    def _resolve_and_enqueue_playback_request(self, request):
        request_serial = request.get("serial")
        if request_serial != self._playback_request_serial:
            return

        try:
            resolved_details = self._resolve_playback_request_details(request)
        except PlaybackRequestSupersededError:
            return
        except Exception as exc:
            if request_serial != self._playback_request_serial:
                return
            request["live_ended"] = isinstance(exc, LiveEndedError)
            wx.CallAfter(
                self._finish_media_start,
                request,
                False,
                str(exc),
            )
            return

        if request_serial != self._playback_request_serial:
            return

        request["resolved_playback_details"] = resolved_details
        request["kind"] = "play_resolved"
        self._playback_queue.put(request)

    def _start_media_resolution(self, request):
        threading.Thread(
            target=self._resolve_and_enqueue_playback_request,
            args=(request,),
            daemon=True,
        ).start()

    def _playback_worker_loop(self):
        while True:
            request = self._playback_queue.get()
            while True:
                try:
                    newer_request = self._playback_queue.get_nowait()
                except queue.Empty:
                    break
                # Streams resolve in parallel, so a stale request may arrive
                # after the one that replaced it: it must not take its place.
                if newer_request.get("kind") == "shutdown" or (
                    request.get("kind") != "shutdown"
                    and newer_request.get("serial", 0) >= request.get("serial", 0)
                ):
                    request = newer_request

            if request.get("kind") == "shutdown":
                return

            if request.get("kind") not in ("play", "play_resolved"):
                continue

            request_serial = request.get("serial")
            if request_serial != self._playback_request_serial:
                continue

            # O arquivo pode estar com as tags sendo gravadas: abri-lo agora leria um
            # arquivo pela metade (e no Windows faria a gravação falhar).
            wait_for_tags = getattr(self, "_wait_until_tags_written", None)
            if callable(wait_for_tags) and not wait_for_tags(
                request.get("media_path"),
                lambda: not self._playback_queue.empty() or request_serial != self._playback_request_serial,
            ):
                continue

            success = True
            error_message = ""
            player_key = request.get("player_key", self._active_player_key)
            try:
                resolved_details = request.get("resolved_playback_details")
                if resolved_details is None:
                    resolved_details = self._resolve_playback_request_details(request)
                (
                    playback_media_path,
                    playback_http_headers,
                    resolved_display_title,
                    resolved_display_artist,
                ) = resolved_details[:4]
                is_live = len(resolved_details) > 4 and resolved_details[4] is True
                if request.get("expect_live") and not is_live:
                    # We were watching a live and it no longer is one (ended or
                    # now a recording): don't restart it from the beginning.
                    raise LiveEndedError()
                if request.get("crossfade") and is_live:
                    # A live has no start to fade into; failing here makes the
                    # crossfade fall back to a regular start of the same media.
                    raise RuntimeError(_("Uma transmissão ao vivo não pode entrar em crossfade."))
                lock = getattr(self, "_playback_backend_lock", None)
                with lock if lock is not None else contextlib.nullcontext():
                    if request_serial != self._playback_request_serial:
                        continue
                    # Re-fetch the player/instance now that we hold the lock: a
                    # concurrent `_reset_player()` on the UI thread may have torn
                    # down and rebuilt the backend while we were resolving the
                    # (possibly network-bound) media path above.
                    player = self._managed_player(player_key)
                    player_instance = self._instance_for_player(player_key)
                    if player_instance is None:
                        raise RuntimeError(_("Instância do backend de reprodução indisponível."))
                    if player is None:
                        raise RuntimeError(_("Player de reprodução indisponível."))
                    if not hasattr(self, "_player_playback_request_serials"):
                        self._player_playback_request_serials = {}
                    self._player_playback_request_serials[player_key] = request_serial
                    media_kwargs = self._playback_media_options(request["media_path"], playback_http_headers)
                    live_video = False
                    if is_live:
                        # A live never resumes and shows its picture when video output is on.
                        # A radio has no picture: asking for video would also mark
                        # the slot to be rebuilt before the next media.
                        live_video = self._video_output_enabled() and not is_radio_media(request["media_path"])
                        media_kwargs.update(is_live=True, video=live_video)
                    media = player_instance.media_new(playback_media_path, **media_kwargs)
                    player.stop()
                    # From here on the previous track is actually stopped: a
                    # later failure (even if set_media/play itself raises)
                    # leaves the backend in an unknown state, so
                    # _finish_media_start must not try to revert the UI back
                    # to "still playing the previous track".
                    request["backend_mutated"] = True
                    player.set_media(media)
                    video_output_handle = request.get("video_output_handle")
                    if sys.platform.startswith("win") and video_output_handle:
                        try:
                            player.set_hwnd(video_output_handle)
                        except Exception:
                            pass
                    self._set_player_loaded_media_path(player_key, request["media_path"])
                    initial_volume = request.get("initial_volume", self.current_volume)
                    if not request.get("crossfade") and (
                        request.get("monitoring") or monitoring_enabled(getattr(self, "settings", None))
                    ):
                        # A stream may take time to resolve. Use the output
                        # level in effect when the slot actually starts.
                        initial_volume = playback_output_volume(self)
                    try:
                        player.audio_set_volume(max(0, min(100, int(initial_volume))))
                    except Exception:
                        pass
                    play_kwargs = {}
                    raw_start_position_ms = (
                        request.get("start_position_ms", 0)
                        if request.get("crossfade")
                        else request.get("restore_position_ms", 0)
                    ) or 0
                    try:
                        normalized_start_position_ms = int(raw_start_position_ms)
                    except (TypeError, ValueError):
                        normalized_start_position_ms = 0
                    if normalized_start_position_ms > 0:
                        play_kwargs["start_seconds"] = normalized_start_position_ms / 1000.0
                    if request.get("pause_after_start"):
                        play_kwargs["pause_on_start"] = True
                    player.play(**play_kwargs)
                    if live_video:
                        self._mark_player_showing_live_video(player_key)
                    if request.get("crossfade"):
                        try:
                            player.audio_set_volume(0)
                        except Exception:
                            pass
                request["is_live"] = is_live
                request["resolved_display_title"] = resolved_display_title
                request["resolved_display_artist"] = resolved_display_artist
            except PlaybackRequestSupersededError:
                continue
            except Exception as exc:
                success = False
                error_message = str(exc)
                request["live_ended"] = isinstance(exc, LiveEndedError)

            wx.CallAfter(
                self._finish_media_start,
                request,
                success,
                error_message,
            )

    def _queue_media_start(
        self,
        media_path,
        *,
        tab_index,
        announce_message=None,
        restore_position_ms=0,
        pause_after_start=False,
        player_key=None,
        initial_volume=None,
        crossfade=False,
        start_position_ms=0,
        expect_live=False,
        live_reconnect=False,
        revert_snapshot=None,
        allow_youtubejs=None,
        auto_skip_direction=0,
    ):
        if not live_reconnect:
            # Anything other than our own reconnect supersedes a pending one.
            cancel_live_reconnect = getattr(self, "_cancel_live_reconnect", None)
            if callable(cancel_live_reconnect):
                cancel_live_reconnect()

        target_player_key = player_key or self._active_player_key
        target_player = self._managed_player(target_player_key)
        # A native video window is bound to the MPV instance that created it, so
        # a slot that showed video must be rebuilt before its next media: either
        # for a local video file, or because it last showed a live's picture.
        needs_fresh_video_slot = (
            self._video_output_enabled() and not is_audio_playback_media(media_path)
        ) or self._player_showed_live_video(target_player_key)
        if (
            sys.platform.startswith("win")
            and needs_fresh_video_slot
            and not crossfade
            and target_player is not None
            and (
                self._player_loaded_media_path(target_player_key)
                or target_player.get_media() is not None
            )
        ):
            self._recreate_player_slot(target_player_key, index=tab_index)

        self._bind_player_to_window(index=tab_index)

        request = {
            "kind": "play",
            "serial": self._next_playback_request_serial(),
            "media_path": media_path,
            "tab_index": tab_index,
            "video_output_handle": self._video_output_handle(tab_index),
            "announce_message": announce_message,
            "restore_position_ms": restore_position_ms,
            "pause_after_start": pause_after_start,
            "player_key": target_player_key,
            "initial_volume": self.current_volume if initial_volume is None else initial_volume,
            "monitoring": monitoring_enabled(getattr(self, "settings", None)),
            "crossfade": bool(crossfade),
            "start_position_ms": start_position_ms,
            "expect_live": bool(expect_live),
            "live_reconnect": bool(live_reconnect),
            "revert_snapshot": revert_snapshot,
            "allow_youtubejs": allow_youtubejs,
            "auto_skip_direction": int(auto_skip_direction or 0),
        }
        self._pending_playback_request_serial = request["serial"]
        self._remember_player_request_context(
            target_player_key,
            serial=request["serial"],
            tab_index=tab_index,
            media_path=media_path,
            crossfade=crossfade,
            auto_skip_direction=auto_skip_direction,
            revert_snapshot=revert_snapshot,
        )
        if (
            not crossfade
            and is_youtube_music_media(media_path)
            and hasattr(self, "_set_status_message")
        ):
            self._set_status_message(
                _("Resolvendo {label}...").format(label=self._media_label(media_path)),
                auto_clear_ms=0,
            )
        self._start_media_resolution(request)
        return request

    def _remember_player_request_context(
        self,
        player_key,
        *,
        serial,
        tab_index,
        media_path,
        crossfade=False,
        auto_skip_direction=0,
        revert_snapshot=None,
    ):
        """Guarda de onde veio a mídia do slot: um erro nela sabe se e para onde pular."""
        if not isinstance(getattr(self, "_player_request_contexts", None), dict):
            self._player_request_contexts = {}
        self._player_request_contexts[player_key] = {
            "serial": serial,
            "tab_index": tab_index,
            "media_path": media_path,
            "crossfade": bool(crossfade),
            "auto_skip_direction": int(auto_skip_direction or 0),
            "revert_snapshot": revert_snapshot,
        }

    def _toggle_video_output(self):
        self.settings.disable_video_output = self._video_output_enabled()
        self._save_settings()
        if self._video_output_enabled():
            message = _("Saída de vídeo ativada.")
        else:
            message = _("Saída de vídeo desativada.")
        self._refresh_player_backend_for_video_output_setting(announce_message=message)

    def _refresh_player_backend_for_video_output_setting(self, announce_message=""):
        self._capture_active_playlist_state()
        active_index = self._get_active_playlist_index()
        active_state = self._get_active_playlist_state()
        current_media_path = getattr(active_state, "current_media_path", None)
        restore_position_ms = int(getattr(active_state, "last_position_ms", 0) or 0) if active_state else 0
        pause_after_restore = not bool(getattr(active_state, "was_playing", False)) if active_state else False

        self._cancel_crossfade_transition(stop_incoming=True, stop_outgoing=True, invalidate_requests=True)
        self._stop_all_players(unload=False)
        self._reset_player()

        if active_state and active_index != wx.NOT_FOUND and current_media_path:
            self._queue_media_start(
                current_media_path,
                tab_index=active_index,
                restore_position_ms=restore_position_ms,
                pause_after_start=pause_after_restore,
                announce_message=announce_message,
            )
            return

        if announce_message:
            self._announce(announce_message, ANNOUNCE_TRACK_CHANGE)
        self._update_title()
        self._update_time_bar()

    def _finish_media_start(self, request, success, error_message):
        if request.get("serial") == getattr(self, "_pending_playback_request_serial", None):
            self._pending_playback_request_serial = None
        player_key = request.get("player_key", self._active_player_key)
        if request.get("preload"):
            self._finish_preload(request, success, error_message)
            return
        if request.get("serial") != self._playback_request_serial:
            # Only stop the stale load if this slot still belongs to it.
            lock = getattr(self, "_playback_backend_lock", None)
            with lock if lock is not None else contextlib.nullcontext():
                owner = getattr(self, "_player_playback_request_serials", {}).get(player_key)
                if success and owner == request.get("serial"):
                    self._stop_player(player_key, unload=True)
            return

        tab_index = request.get("tab_index")
        media_path = request.get("media_path")
        state = self._get_playlist_state(tab_index)
        if not state or state.current_media_path != media_path:
            if request.get("crossfade") or success:
                self._stop_player(player_key, unload=True)
            return

        if not success:
            backend_mutated = bool(request.get("backend_mutated"))
            # Nothing to skip to when a live ended or dropped, when the crossfade
            # still has its own fallback, or when every track would fail alike.
            can_skip = not (
                request.get("crossfade")
                or request.get("live_ended")
                or request.get("live_reconnect")
                or (is_youtube_music_media(media_path) and is_missing_javascript_runtime_error_message(error_message))
            )
            recover = getattr(self, "_recover_after_playback_failure", None)
            if can_skip and callable(recover):
                if backend_mutated:
                    self._set_player_loaded_media_path(player_key, None)
                if recover(
                    tab_index,
                    media_path,
                    direction=request.get("auto_skip_direction", 0),
                    revert_snapshot=request.get("revert_snapshot"),
                ):
                    return
            # _play_media already moved the playlist selection to this media
            # before queuing it. If resolving the stream failed before the
            # backend was touched, the previous track is still the one actually
            # playing: move the selection back to it.
            get_loaded_media_path = getattr(self, "_player_loaded_media_path", None)
            previously_loaded_media_path = (
                get_loaded_media_path(player_key) if callable(get_loaded_media_path) else None
            )
            media_paths_match = getattr(self, "_media_paths_match", None)
            # Only revert when we can land on a real, still-listed item: if
            # the previously playing path was removed from the playlist
            # meanwhile, there is nothing safe to select back to, so fall
            # through to the regular failure announcement instead of leaving
            # current_media_path and current_index pointing at different
            # tracks.
            restored_index = (
                state.index_of_item(previously_loaded_media_path)
                if previously_loaded_media_path
                else None
            )
            reverted_to_previous_media = (
                not backend_mutated
                and not request.get("crossfade")
                and previously_loaded_media_path
                and restored_index is not None
                and callable(media_paths_match)
                and not media_paths_match(state.current_media_path, previously_loaded_media_path)
            )
            if reverted_to_previous_media:
                revert_snapshot = request.get("revert_snapshot")
                if (
                    revert_snapshot
                    and media_paths_match(revert_snapshot.get("current_media_path"), previously_loaded_media_path)
                ):
                    # The caller (e.g. Next/Previous, auto-advance) had
                    # already consumed a queued pick or the AutoDJ hand-off
                    # target via move_in_playback_order before this request
                    # was even queued. A plain index/path revert would leave
                    # that pick silently dropped, so restore everything the
                    # advance could have touched, exactly as the crossfade
                    # path already does for its own transitions.
                    for name, value in revert_snapshot.items():
                        setattr(state, name, value)
                    # current_index/current_media_path are the one exception:
                    # use the values already validated against the *current*
                    # item_index_map above, not the snapshot's. The playlist
                    # itself cannot have changed shape during this request
                    # (nothing here mutates `items`), but this keeps the two
                    # fields from ever disagreeing with what was just looked
                    # up, instead of trusting the pre-move copy twice.
                    state.current_index = restored_index
                    state.current_media_path = previously_loaded_media_path
                else:
                    # No snapshot (e.g. a direct media_path selection that
                    # never consumed the queue): a plain field assignment is
                    # enough. Not select_index(): the previous track never
                    # actually stopped, so none of select_index's "track
                    # changed" side effects apply here — it would zero
                    # last_position_ms again and, in an AutoDJ session,
                    # record the failed (never-played) target into
                    # autodj_history.
                    state.current_index = restored_index
                    state.current_media_path = previously_loaded_media_path
                    state.sync_playback_order()
                self._update_title()
                self._update_time_bar()
                self._refresh_playlist_browser()
            else:
                self._set_player_loaded_media_path(player_key, None)
                if not (
                    request.get("crossfade")
                    or request.get("live_ended")
                    or request.get("live_reconnect")
                ):
                    # Nothing to go back to: the selection stays on the track
                    # that failed, and nothing is playing. _play_media no longer
                    # refreshes the UI before loading, so do it here or the
                    # title keeps naming the track that was stopped.
                    state.was_playing = False
                    self._update_title()
                    self._update_time_bar()
                    self._refresh_playlist_browser()
            if request.get("crossfade"):
                if self._fallback_pending_crossfade_to_regular_playback():
                    return
                self._cancel_crossfade_transition(stop_incoming=True, stop_outgoing=False, invalidate_requests=False)
            if request.get("live_ended"):
                self._handle_live_finished()
                return
            if request.get("live_reconnect"):
                # The re-resolution itself failed (e.g. network still down): try again.
                self._schedule_live_reconnect()
                return
            handled = False
            if error_message:
                if is_youtube_music_media(media_path) and hasattr(self, "_handle_youtube_javascript_runtime_error"):
                    try:
                        handled = bool(self._handle_youtube_javascript_runtime_error(error_message))
                    except Exception:
                        handled = False
            if reverted_to_previous_media and getattr(self, "_loaded_media_ended", False):
                # The previous track ran out while this one was loading: the
                # selection is back on it, but nothing is playing anymore.
                state.was_playing = False
                if not handled:
                    message = _("Não foi possível iniciar a mídia: {error}.").format(error=error_message)
                    if hasattr(self, "_set_status_message"):
                        self._set_status_message(message)
                    self._announce(message, ANNOUNCE_ERRORS)
            elif reverted_to_previous_media:
                # Whether or not a dependency self-heal just kicked off above,
                # the user must hear that playback stayed on the previous
                # track rather than silently inferring it from the title —
                # but the real reason (region block, auth, network…) still
                # matters and must not be swallowed just because we recovered
                # the UI.
                revert_message = _("Não foi possível trocar de faixa; a reprodução continua em {name}.").format(
                    name=self._media_label(previously_loaded_media_path)
                )
                if error_message and not handled:
                    revert_message = f"{revert_message} {_('Detalhes: {error}.').format(error=error_message)}"
                self._announce(revert_message, ANNOUNCE_ERRORS)
                # The "Resolvendo {label}..." status set when queuing the
                # failed switch never auto-clears on its own: correct it back
                # to what is actually playing instead of leaving it stuck on
                # the track that never started.
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(
                        _("Tocando: {name}").format(name=self._media_label(previously_loaded_media_path)),
                        auto_clear_ms=0,
                    )
            elif error_message and not handled:
                self._announce(
                    _("Não foi possível iniciar a mídia: {error}.").format(error=error_message),
                    ANNOUNCE_ERRORS,
                )
            return

        if request.get("crossfade"):
            crossfade_state = getattr(self, "_crossfade_state", None)
            if not crossfade_state:
                self._stop_player(player_key, unload=True)
                return
            if (
                crossfade_state.get("request_serial") != request.get("serial")
                or crossfade_state.get("incoming_key") != player_key
            ):
                self._stop_player(player_key, unload=True)
            else:
                self._apply_equalizer_state_to_player(self._managed_player(player_key), state)
                self._apply_volume_to_player(player_key, 0)
                tempo_ratio = float(crossfade_state.get("tempo_ratio", 1.0) or 1.0)
                self._apply_playback_rate_to_player(
                    player_key,
                    max(0.25, min(4.0, getattr(self, "current_playback_rate", 1.0) * tempo_ratio)),
                )
                crossfade_state["incoming_ready"] = True
                # Carry the resolved title/artist to the crossfade completion so
                # it can refresh the display metadata and lyrics for the incoming
                # track (this early return skips that work below).
                crossfade_state["resolved_display_title"] = str(request.get("resolved_display_title", "") or "").strip()
                crossfade_state["resolved_display_artist"] = str(request.get("resolved_display_artist", "") or "").strip()
                self._maybe_announce_track(request)
            return

        if request.get("is_live"):
            self._live_reconnect_attempts = 0
            self._live_watch_baseline_ms = None
        self._set_active_player(player_key)
        self._pending_track_rollback_snapshot = None
        self._last_track_rollback_snapshot = None
        self._current_track_gain_db = float(getattr(state, "playback_gain_db", 0.0) or 0.0)
        self._apply_equalizer_state()
        self._maybe_announce_track(request)
        self._prepare_youtube_music_history_tracking(media_path)
        self._prepare_smart_library_tracking(media_path)
        remember_radio_playback = getattr(self, "_remember_youtube_music_radio_playback", None)
        if callable(remember_radio_playback):
            remember_radio_playback(media_path)
        remember_podcast_playback = getattr(self, "_remember_podcast_playback", None)
        if callable(remember_podcast_playback):
            remember_podcast_playback(media_path)
        remember_online_radio_playback = getattr(self, "_remember_online_radio_playback", None)
        if callable(remember_online_radio_playback):
            remember_online_radio_playback(media_path)
        self._last_runtime_stream_title = ""
        self._next_runtime_stream_title_refresh = 0.0

        self._apply_current_volume()
        self._apply_current_playback_rate()
        # The MPV backend already applies the resume position and pause-on-start
        # via loadfile options, so we just refresh the UI here. Avoid re-issuing
        # set_time after-the-fact: it raced with the user's first arrow seeks on
        # YouTube Music streams and snapped playback back to the saved position.

        self._update_title()
        self._update_time_bar()
        self._refresh_playlist_browser()
        self._prefetch_upcoming_media_stream(state)
        resolved_display_title = str(request.get("resolved_display_title", "") or "").strip()
        resolved_display_artist = str(request.get("resolved_display_artist", "") or "").strip()
        self._apply_media_display_metadata(media_path, resolved_display_title, resolved_display_artist)
        self._emit_plugin_event(
            "playback.media_changed",
            {
                "media_path": media_path,
                "title": resolved_display_title,
                "artist": resolved_display_artist,
                "playlist_index": tab_index,
            },
        )
        
        # Busca a letra da faixa que acabou de entrar. O caminho de crossfade
        # (_begin_pending_crossfade) chama o mesmo helper, já que ele retorna
        # antes deste ponto durante uma transição.
        # There are no lyrics for a broadcast; an empty title clears the panel.
        if request.get("is_live"):
            self._refresh_lyrics_for_active_media("", "")
        else:
            self._refresh_lyrics_for_active_media(resolved_display_title, resolved_display_artist)

        if not resolved_display_title:
            self._queue_remote_media_metadata_resolution(media_path)

        announce_message = request.get("announce_message")
        if request.get("live_reconnect"):
            announce_message = _("Conexão com a transmissão ao vivo restabelecida.")
        elif request.get("is_live") and announce_message is None:
            announce_message = _("Transmissão ao vivo.")
        if hasattr(self, "_set_status_message"):
            now_playing_label = self._media_label(media_path)
            status_template = _("Ao vivo: {name}") if request.get("is_live") else _("Tocando: {name}")
            self._set_status_message(status_template.format(name=now_playing_label), auto_clear_ms=0)
        if announce_message is not None:
            if announce_message:
                self._announce(announce_message, ANNOUNCE_TRACK_CHANGE)
            return

        self._announce(self._describe_playlist_position(state), ANNOUNCE_TRACK_CHANGE)

    def _refresh_lyrics_for_active_media(self, resolved_display_title, resolved_display_artist):
        """Kick off the lyrics lookup for the media that just became active.

        Shared by the normal start (``_finish_media_start``) and the crossfade
        completion (``_begin_pending_crossfade``) so lyrics follow every track
        change regardless of how the transition happened.
        """
        lyrics_panel = getattr(self, "lyrics_panel", None)
        if lyrics_panel is None:
            return

        title = str(resolved_display_title or "").strip()
        artist = str(resolved_display_artist or "").strip()
        if title:
            # Basta o título; a busca lida com o artista ausente.
            lyrics_panel.load_lyrics_for_track(artist, title)
        else:
            # Título ainda desconhecido: limpa e deixa o media_metadata.py
            # preencher quando ele for resolvido.
            lyrics_panel.reset_loaded_track()
            lyrics_panel.update_lyrics(_("Letra não encontrada para esta mídia."))

    def _load_media(self, media_path):
        player_instance = self._instance_for_player(self._active_player_key)
        if player_instance is None:
            raise RuntimeError(_("Instância do backend de reprodução indisponível."))

        playback_media_path, playback_http_headers = self._resolve_media_for_playback(media_path)
        media = player_instance.media_new(
            playback_media_path, **self._playback_media_options(media_path, playback_http_headers)
        )
        # Um início de repetição A-B marcado vale só para a mídia em que foi marcado.
        self._ab_repeat_pending_start = None
        self.player.set_media(media)
        self._set_player_loaded_media_path(self._active_player_key, media_path)
        self._update_title()
        self._update_time_bar()

    def _playback_media_options(self, media_path, http_headers):
        options = {"http_headers": http_headers}
        choices = getattr(self, "_media_audio_choices", None)
        if choices:
            track_id = choices.get(self._normalize_media_comparison_path(media_path))
            if track_id is not None:
                options["audio_track_id"] = track_id
        return options

    def _player_has_loaded_media(self, media_path):
        if not media_path or not hasattr(self, "player"):
            return False

        if self.player.get_media() is None:
            return False

        loaded_media_path = self._player_loaded_media_path()
        if not loaded_media_path:
            return False

        return self._media_paths_match(media_path, loaded_media_path)

    def _unload_player(self):
        self._cancel_crossfade_transition(stop_incoming=True, stop_outgoing=True, invalidate_requests=True)
        self._flush_smart_library_playback_state()
        self._stop_all_players(unload=False)
        self._clear_youtube_music_history_tracking()
        self._clear_smart_library_tracking()

        # Limpa o painel de letras quando o player parar totalmente
        if hasattr(self, 'lyrics_panel'):
            self.lyrics_panel.reset_loaded_track()
            self.lyrics_panel.update_lyrics(_("Sem mídia"))
            
        try:
            for player_key in getattr(self, "_player_keys", ()):
                player = self._managed_player(player_key)
                if player is None:
                    continue
                player.set_media(None)
                self._set_player_loaded_media_path(player_key, None)
            self._bind_player_to_window()
        except Exception:
            self._reset_player()
        self._update_time_bar()
