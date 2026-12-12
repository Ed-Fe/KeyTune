from dataclasses import replace

import wx

from ...constants import (
    APP_TITLE,
    PLAYBACK_RESTART_THRESHOLD_MS,
    REPEAT_ALL,
    REPEAT_MODE_LABELS,
    REPEAT_MODES,
    REPEAT_OFF,
    REPEAT_ONE,
    REPEAT_STOP,
)
from ...i18n import _
from ...log import get_logger
from ...playlists import ScreenTabState
from ...youtube_music.playlists import is_youtube_music_media
from ...announcements import (
    ANNOUNCE_CONFIRMATIONS,
    ANNOUNCE_ERRORS,
    ANNOUNCE_NAVIGATION,
    ANNOUNCE_PLAYBACK,
    ANNOUNCE_STATE,
)


_logger = get_logger(__name__)

# Faixas seguidas que podem falhar antes de a reprodução parar e avisar.
MAX_CONSECUTIVE_AUTO_SKIPS = 5


class PlaylistPlaybackMixin:
    def _repeat_mode_message(self, repeat_mode):
        return REPEAT_MODE_LABELS.get(repeat_mode, REPEAT_MODE_LABELS[REPEAT_OFF])

    def _describe_playlist_position(self, state):
        """Complemento falado ao trocar de aba ou de item."""
        if not state.current_media_path:
            return _("Nenhuma mídia tocando agora.")

        media_name = self._media_label(state.current_media_path)
        if state.item_count <= 1 or not 0 <= state.current_index < state.item_count:
            return media_name

        return _("{name}. Item {current} de {total}.").format(name=media_name, current=state.current_index + 1, total=state.item_count)

    @staticmethod
    def _snapshot_playlist_state_for_revert(state):
        """Capture everything ``move_in_playback_order`` can consume before
        advancing, so a failed switch can be undone as if it never happened."""
        return state.snapshot_playback_position()

    def _play_media(
        self,
        media_path=None,
        index=None,
        announce_message=None,
        allow_crossfade=False,
        autodj_transition=None,
        revert_snapshot=None,
        auto_skip_direction=0,
    ):
        self._suppress_next_auto_advance = False
        self._consecutive_playback_failures = 0
        self._last_track_navigation_direction = int(auto_skip_direction or 0)
        # Sem índice, toca na playlist que o usuário está vendo.
        target_index = self._get_selected_playlist_index() if index is None else index
        state = self._get_playlist_state(target_index)
        if revert_snapshot is None:
            # Fallback for any move_in_playback_order()->_play_media() call
            # site that doesn't explicitly snapshot first: move_in_playback_order
            # always stashes one right before it consumes custom_queue/
            # autodj_next_path, so there is still something to recover from
            # if the switch this call starts ends up failing.
            revert_snapshot = getattr(state, "_last_move_snapshot", None)
        self._last_track_rollback_snapshot = revert_snapshot
        if not state:
            return
        # Tocar algo numa playlist é o que passa o player para ela.
        self._set_active_playlist(target_index)
        state.autodj_waiting_for_next = False

        if media_path is not None and state.current_media_path != media_path:
            media_index = state.index_of_item(media_path)
            if media_index is not None:
                state.select_index(media_index)
            else:
                state.current_media_path = media_path

        if not state.current_media_path:
            return

        if self._youtube_music_media_is_disliked(state.current_media_path):
            skipped_media_name = self._media_label(state.current_media_path)
            if not self._select_next_allowed_youtube_music_media(state):
                self._pending_track_rollback_snapshot = None
                self._last_track_rollback_snapshot = None
                state.was_playing = False
                stop_all_players = getattr(self, "_stop_all_players", None)
                if callable(stop_all_players):
                    stop_all_players(unload=False)
                self._announce(
                    _("Nenhuma faixa disponível: as músicas restantes estão marcadas como não gostei."),
                    ANNOUNCE_ERRORS,
                )
                self._update_title()
                self._refresh_playlist_browser()
                return
            self._announce(
                _("Faixa marcada como não gostei ignorada: {name}.").format(name=skipped_media_name),
                ANNOUNCE_PLAYBACK
            )

        crossfade_state = getattr(self, "_crossfade_state", None)
        self._cancel_crossfade_transition(
            stop_incoming=True,
            stop_outgoing=bool(
                crossfade_state
                and (crossfade_state.get("phase") == "running" or not allow_crossfade)
            ),
            invalidate_requests=bool(crossfade_state),
        )

        # A faixa que estava tocando ainda tem a posição na memória do backend;
        # grava-a antes de o player ser reaproveitado pela nova mídia.
        flush_library_state = getattr(self, "_flush_smart_library_playback_state", None)
        if callable(flush_library_state):
            flush_library_state()

        state.was_playing = True
        state.last_position_ms = 0
        if autodj_transition is None:
            state.playback_gain_db = 0.0
        transition_duration_ms = (
            self._autodj_transition_duration_ms(autodj_transition)
            if autodj_transition is not None
            else None
        )
        chapter_pending = getattr(self, "_youtube_chapter_start_pending", None)
        chapter_is_pending = bool(callable(chapter_pending) and chapter_pending(state.current_media_path))
        if allow_crossfade and not chapter_is_pending and self._can_crossfade_to_media(
            state.current_media_path,
            duration_override_ms=transition_duration_ms,
        ):
            if self._start_crossfade(
                state.current_media_path,
                tab_index=target_index,
                announce_message=announce_message,
                autodj_transition=autodj_transition,
                auto_skip_direction=auto_skip_direction,
                revert_snapshot=revert_snapshot,
            ):
                # Entrou pelo crossfade, do começo: a posição da lista do YouTube não vale mais.
                take_youtube_resume_hint = getattr(self, "_take_youtube_resume_hint_ms", None)
                if callable(take_youtube_resume_hint):
                    take_youtube_resume_hint(state.current_media_path)
                return

        # Mídias longas (podcasts, audiolivros, vídeos) voltam de onde pararam.
        resume_position_ms = 0
        library_resume_position = getattr(self, "_library_resume_position_ms", None)
        if callable(library_resume_position):
            resume_position_ms = library_resume_position(state.current_media_path)
            if resume_position_ms > 0:
                state.last_position_ms = resume_position_ms
                if not chapter_is_pending:
                    self._announce_resume_position(state.current_media_path, resume_position_ms)
        take_youtube_resume_hint = getattr(self, "_take_youtube_resume_hint_ms", None)
        if callable(take_youtube_resume_hint):
            # Vídeo do YouTube já assistido em parte pela conta: retoma de onde ela parou,
            # se a biblioteca não souber de uma posição mais nova. A dica é gasta de todo jeito.
            youtube_resume_position_ms = take_youtube_resume_hint(state.current_media_path)
            if resume_position_ms <= 0 and youtube_resume_position_ms > 0:
                resume_position_ms = youtube_resume_position_ms
                state.last_position_ms = resume_position_ms
                if not chapter_is_pending:
                    self._announce_resume_position(state.current_media_path, resume_position_ms)
        take_chapter_start = getattr(self, "_take_youtube_chapter_start_ms", None)
        if callable(take_chapter_start):
            chapter_start_ms = take_chapter_start(state.current_media_path)
            if chapter_start_ms is not None:
                # Capítulo escolhido manda sobre qualquer posição guardada.
                resume_position_ms = chapter_start_ms
                state.last_position_ms = chapter_start_ms

        self._queue_media_start(
            state.current_media_path,
            tab_index=target_index,
            announce_message=announce_message,
            restore_position_ms=resume_position_ms,
            revert_snapshot=revert_snapshot,
            auto_skip_direction=auto_skip_direction,
        )

    def _youtube_music_media_is_disliked(self, media_path):
        if not is_youtube_music_media(media_path):
            return False

        youtube_music_service = self._youtube_music_service_for_playback()
        if youtube_music_service is None:
            return False
        if not getattr(youtube_music_service, "has_saved_browser_auth", lambda: False)():
            return False

        try:
            return bool(youtube_music_service.is_media_disliked(media_path))
        except Exception:
            return False

    def _select_next_allowed_youtube_music_media(self, state):
        should_wrap = state.repeat_mode == REPEAT_ALL
        for _attempt in range(max(0, state.item_count - 1)):
            target = state.move_in_playback_order(1, wrap=should_wrap)
            if not target:
                return False
            if not self._youtube_music_media_is_disliked(target):
                return True
        return False

    def _maybe_start_automatic_crossfade(self):
        if getattr(self, "_crossfade_state", None) is not None:
            return False

        state = self._get_active_playlist_state()
        if not state or state.is_folder_tab or not state.current_media_path or state.repeat_mode in (REPEAT_ONE, REPEAT_STOP):
            return False

        if self._autoplay_next_is_off(state):
            return False

        if self.player.get_media() is None or not self.player.is_playing():
            return False

        current_time = self.player.get_time()
        total_time = self.player.get_length()
        if current_time is None or current_time < 0 or total_time is None or total_time <= 0:
            return False

        prepared_autodj = getattr(self, "_prepared_autodj_transition", lambda _state: None)(state)
        if prepared_autodj is not None:
            plan = prepared_autodj["plan"]
            crossfade_window_ms = self._autodj_transition_duration_ms(prepared_autodj)
            if crossfade_window_ms <= 0:
                return False
            if bool(getattr(plan, "fallback_crossfade", False)):
                # The rhythmic plan is unavailable, but an AutoDJ session must
                # still overlap its prepared next track.  Schedule a safe
                # end-of-track fade rather than delegating to the optional
                # global crossfade setting (which is commonly disabled).
                transition_start_ms = max(0, int(total_time - crossfade_window_ms))
                prepared_autodj = {
                    **prepared_autodj,
                    "plan": replace(
                        plan,
                        outgoing_start_ms=transition_start_ms,
                        outgoing_end_ms=int(total_time),
                        incoming_start_ms=0,
                    ),
                }
            else:
                transition_start_ms = plan.outgoing_start_ms
            preload_lead_ms = self._autodj_preload_lead_ms(prepared_autodj["pair"][1])
            if transition_start_ms is None or current_time < max(0, transition_start_ms - preload_lead_ms):
                return False
        else:
            configured_crossfade_ms = self._crossfade_duration_ms()
            if configured_crossfade_ms <= 0:
                return False
            startup_headroom_ms = self._crossfade_startup_headroom_ms()
            crossfade_window_ms = configured_crossfade_ms + startup_headroom_ms

        remaining_time = total_time - max(0, current_time)
        if prepared_autodj is None and remaining_time > crossfade_window_ms:
            return False
        if remaining_time <= 0:
            return False

        should_wrap = state.repeat_mode == REPEAT_ALL
        next_media_path = state.peek_in_playback_order(1, wrap=should_wrap)
        expected_autodj_path = prepared_autodj["pair"][1] if prepared_autodj is not None else None
        if expected_autodj_path is not None and next_media_path != expected_autodj_path:
            return False
        transition_duration_ms = (
            self._autodj_transition_duration_ms(prepared_autodj)
            if prepared_autodj is not None
            else None
        )
        if not next_media_path or not self._can_crossfade_to_media(
            next_media_path,
            duration_override_ms=transition_duration_ms,
        ):
            return False

        wrapped_cycle = False
        if should_wrap:
            state.sync_playback_order()
            if state.shuffle_enabled:
                wrapped_cycle = state.playback_order_position == len(state.playback_order) - 1
            else:
                wrapped_cycle = state.current_index == state.item_count - 1

        playlist_before_transition = self._snapshot_playlist_state_for_revert(state)
        target = state.move_in_playback_order(1, wrap=should_wrap)
        if not target:
            return False

        loop_prefix = _("Nova volta da playlist. ") if wrapped_cycle else ""
        self._play_media(
            index=self._get_active_playlist_index(),
            announce_message=f"{loop_prefix}{self._describe_playlist_position(state)}",
            allow_crossfade=True,
            autodj_transition=prepared_autodj,
            # Also covers the plain (non-crossfade) fallback _play_media can
            # take when _start_crossfade() itself fails to begin.
            revert_snapshot=playlist_before_transition,
            # Avanço automático, como no fim da faixa: uma que falhar é pulada.
            auto_skip_direction=1,
        )
        if self._crossfade_state is not None:
            self._crossfade_state["playlist_before_transition"] = playlist_before_transition
        return True

    def _update_title(self):
        current_tab = self._get_tab_state()
        if isinstance(current_tab, ScreenTabState):
            active_state = self._get_active_playlist_state()
            if active_state and active_state.current_media_path:
                media_name = self._media_label(active_state.current_media_path)
                self.SetTitle(f"{APP_TITLE} — {media_name}")
            else:
                self.SetTitle(f"{APP_TITLE} — {current_tab.title}")
            return

        # O título diz o que toca, seja qual for a playlist à vista.
        state = self._get_active_playlist_state()
        if not state:
            self.SetTitle(APP_TITLE)
            return

        if state.is_loading:
            self.SetTitle(f"{APP_TITLE} — {state.title}")
            return

        if not state.current_media_path:
            if state.is_folder_tab and state.folder_current_path:
                self.SetTitle(f"{APP_TITLE} — {state.title}")
                return

            self.SetTitle(APP_TITLE)
            return

        media_name = self._media_label(state.current_media_path)
        self.SetTitle(f"{APP_TITLE} — {media_name}")
        refresh_smtc = getattr(self, "_refresh_smtc_state", None)
        if callable(refresh_smtc):
            refresh_smtc()

    def _resolve_playlist_tab_index(self, state):
        resolve_index = getattr(self, "_resolve_playlist_state_index", None)
        if callable(resolve_index):
            resolved = resolve_index(state)
            if resolved is not None and resolved != wx.NOT_FOUND:
                return resolved
        return self._get_active_playlist_index()

    def _recover_after_playback_failure(self, tab_index, media_path, *, direction=0, revert_snapshot=None):
        """Skip past a track that failed to play, in the direction the user was going.

        Returns False when there is nowhere left to skip to; the caller then
        reports the failure.
        """
        state = self._get_playlist_state(tab_index)
        if not state or not media_path or state.current_media_path != media_path:
            return False

        failures = int(getattr(self, "_consecutive_playback_failures", 0) or 0)
        max_auto_skips = min(MAX_CONSECUTIVE_AUTO_SKIPS, max(0, state.item_count - 1))
        if direction and failures < max_auto_skips:
            # Se não houver para onde pular, tudo o que mexermos abaixo volta
            # ao que era: a seleção fica na faixa que falhou, e o histórico também.
            take_snapshot = getattr(state, "snapshot_playback_position", None)
            before_skip = take_snapshot() if callable(take_snapshot) else None
            # No aleatório, a faixa que falhou não foi ouvida: sai do histórico
            # para que Anterior volte à que tocou antes dela.
            forget_failed = getattr(state, "forget_failed_shuffle_entry", None)
            if callable(forget_failed):
                forget_failed(media_path, direction)
            target = state.move_in_playback_order(direction, wrap=state.repeat_mode == REPEAT_ALL)
            if target and target != media_path:
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(
                        _("Falha ao reproduzir {name}. Pulando para a próxima...").format(
                            name=self._media_label(media_path)
                        )
                    )
                self._play_media(
                    index=tab_index,
                    revert_snapshot=revert_snapshot,
                    auto_skip_direction=direction,
                )
                # Depois de _play_media, que zera a contagem: só os pulos
                # automáticos seguidos se somam.
                self._consecutive_playback_failures = failures + 1
                return True
            if before_skip is not None:
                state.restore_playback_position(before_skip)

        self._consecutive_playback_failures = 0
        self._pending_track_rollback_snapshot = None
        self._last_track_rollback_snapshot = None
        return False

    def _capture_navigation_rollback_snapshot(self, state, tab_index):
        if not hasattr(state, "snapshot_playback_position"):
            return None
        pending = getattr(self, "_pending_track_rollback_snapshot", None)
        get_loaded_path = getattr(self, "_player_loaded_media_path", None)
        match_paths = getattr(self, "_media_paths_match", None)
        if isinstance(pending, tuple) and len(pending) == 2 and pending[0] == tab_index:
            saved_snapshot = pending[1]
            saved_path = saved_snapshot.get("current_media_path") if isinstance(saved_snapshot, dict) else None
            loaded_path = get_loaded_path(getattr(self, "_active_player_key", None)) if callable(get_loaded_path) else None
            if (
                saved_path
                and loaded_path
                and (match_paths(loaded_path, saved_path) if callable(match_paths) else loaded_path == saved_path)
                and not (match_paths(loaded_path, state.current_media_path) if callable(match_paths) else loaded_path == state.current_media_path)
            ):
                return saved_snapshot
        snapshot = state.snapshot_playback_position()
        self._pending_track_rollback_snapshot = (tab_index, snapshot)
        return snapshot

    def _play_adjacent_item(self, direction):
        state = self._get_active_playlist_state()
        if not state or not state.items:
            self._announce(_("Nenhuma playlist carregada."), ANNOUNCE_ERRORS)
            return

        if self._block_sensitive_action_during_youtube_music("track-navigation", state=state):
            return

        if direction < 0 and self.player.get_media() is not None:
            current_time = self.player.get_time()
            if current_time is not None and current_time > PLAYBACK_RESTART_THRESHOLD_MS:
                self.player.set_time(0)
                self._update_time_bar()
                self._announce(_("Início do item atual."), ANNOUNCE_PLAYBACK)
                return

        nav_direction = -1 if direction < 0 else 1
        tab_index = self._resolve_playlist_tab_index(state)
        revert_snapshot = self._capture_navigation_rollback_snapshot(state, tab_index)
        should_wrap = state.repeat_mode == REPEAT_ALL
        manual_autodj_transition = (
            self._prepared_autodj_transition_for_manual_advance(state)
            if direction > 0
            else None
        )
        target = state.move_in_playback_order(nav_direction, wrap=should_wrap)
        if not target:
            defer_autodj_advance = getattr(self, "_defer_autodj_advance", None)
            if direction > 0 and callable(defer_autodj_advance) and defer_autodj_advance(state):
                return
            if direction > 0 and getattr(state, "shorts_session", False):
                self._shorts_session_refill(state, force=True)
                return
            if direction > 0 and self._try_autoplay_related_youtube_music(state):
                return
            boundary_message = _("Você já está no primeiro item.") if direction < 0 else _("Você já está no último item.")
            self._announce(boundary_message, ANNOUNCE_NAVIGATION)
            return

        if getattr(state, "shorts_session", False):
            self._shorts_session_refill(state)
        allow_manual_crossfade = manual_autodj_transition is not None or bool(
            getattr(self.settings, "crossfade_on_manual_track_change", False)
        )
        stream_needs_resolution = getattr(self, "_youtube_music_media_requires_prefetched_stream", None)
        if (
            allow_manual_crossfade
            and callable(stream_needs_resolution)
            and stream_needs_resolution(state.current_media_path)
        ):
            # O crossfade espera a faixa nova tocar antes de trocar título e
            # anúncio; com o stream ainda por resolver, isso leva vários segundos
            # sem resposta nenhuma ao pulo. O pulo manual entra direto.
            allow_manual_crossfade = False
            manual_autodj_transition = None
        self._play_media(
            index=tab_index,
            allow_crossfade=allow_manual_crossfade,
            autodj_transition=manual_autodj_transition,
            revert_snapshot=revert_snapshot,
            auto_skip_direction=nav_direction,
        )
        crossfade_state = getattr(self, "_crossfade_state", None)
        if crossfade_state is not None and crossfade_state.get("phase") == "pending":
            # Espaço ou Home durante a espera cancelam a transição: a seleção
            # volta para a faixa que continua tocando.
            crossfade_state.setdefault("playlist_before_transition", revert_snapshot)

    def _prepared_autodj_transition_for_manual_advance(self, state):
        if getattr(self, "_crossfade_state", None) is not None:
            return None

        prepared_transition = getattr(self, "_prepared_autodj_transition", lambda _state: None)(state)
        if prepared_transition is None:
            return None

        pair = prepared_transition.get("pair")
        should_wrap = state.repeat_mode == REPEAT_ALL
        next_media_path = state.peek_in_playback_order(1, wrap=should_wrap)
        if not pair or pair[0] != state.current_media_path or pair[1] != next_media_path:
            return None

        if self.player.get_media() is None or not self.player.is_playing():
            return None
        current_time = self.player.get_time()
        total_time = self.player.get_length()
        if current_time is None or current_time < 0 or total_time is None or total_time <= current_time:
            return None

        transition_duration_ms = self._autodj_transition_duration_ms(prepared_transition)
        if transition_duration_ms <= 0:
            return None

        outgoing = prepared_transition.get("outgoing")
        beats_ms = tuple(getattr(outgoing, "beats_ms", ()) or ())
        transition_start_ms = next(
            (int(beat_ms) for beat_ms in beats_ms if current_time <= beat_ms < total_time),
            int(current_time),
        )
        transition_end_ms = min(int(total_time), transition_start_ms + transition_duration_ms)
        if transition_end_ms <= transition_start_ms:
            return None

        return {
            **prepared_transition,
            "plan": replace(
                prepared_transition["plan"],
                outgoing_start_ms=transition_start_ms,
                outgoing_end_ms=transition_end_ms,
            ),
        }

    def _jump_to_playlist_boundary(self, to_last=False):
        state = self._get_active_playlist_state()
        if self._block_sensitive_action_during_youtube_music("track-selection", state=state):
            return

        if not state or not state.items:
            self._announce(_("Nenhuma playlist carregada."), ANNOUNCE_ERRORS)
            return

        target_index = len(state.items) - 1 if to_last else 0
        if state.current_index == target_index:
            boundary_message = _("Você já está no último item.") if to_last else _("Você já está no primeiro item.")
            self._announce(boundary_message, ANNOUNCE_NAVIGATION)
            return

        tab_index = self._resolve_playlist_tab_index(state)
        revert_snapshot = self._capture_navigation_rollback_snapshot(state, tab_index)
        state.select_index(target_index)
        self._play_media(
            index=tab_index,
            revert_snapshot=revert_snapshot,
            auto_skip_direction=-1 if to_last else 1,
        )

    def _move_current_item(self, direction):
        state = self._get_playlist_state()
        if self._block_sensitive_action_during_youtube_music("playback-order", state=state):
            return

        if not state or not state.items:
            self._announce(_("Nenhuma playlist carregada."), ANNOUNCE_ERRORS)
            return

        if state.is_folder_tab:
            self._announce(_("Não é possível reordenar arquivos no navegador de pastas."), ANNOUNCE_ERRORS)
            return

        if len(state.items) < 2:
            self._announce(_("A playlist precisa de pelo menos dois itens para reordenar."), ANNOUNCE_ERRORS)
            return

        current_index = state.current_index
        if current_index < 0 or current_index >= len(state.items):
            media_index = state.index_of_item(state.current_media_path)
            if media_index is not None:
                current_index = media_index
                state.current_index = current_index
            else:
                self._announce(_("Nenhum item atual para reordenar."), ANNOUNCE_ERRORS)
                return

        target_index = current_index + direction
        if not 0 <= target_index < len(state.items):
            boundary_message = _("O item já está no topo da playlist.") if direction < 0 else _("O item já está no final da playlist.")
            self._announce(boundary_message, ANNOUNCE_NAVIGATION)
            return

        moved_item = state.items.pop(current_index)
        state.items.insert(target_index, moved_item)
        state.refresh_browser_item_labels()
        state.current_index = target_index
        state.current_media_path = moved_item
        state.reset_playback_order(preferred_index=target_index)
        self._refresh_playlist_browser()
        self._announce(
            _("Item movido para a posição {pos} de {total}: {name}.").format(pos=target_index + 1, total=state.item_count, name=self._media_label(moved_item)),
            ANNOUNCE_CONFIRMATIONS
        )

    def _playback_order_playlist_state(self):
        # Como o Espaço: vale para o que está no player; com o player vazio,
        # para a playlist à vista, que é a que o Espaço retomaria.
        if self.player.get_media():
            return self._get_active_playlist_state()
        return self._get_playlist_state(self._get_selected_playlist_index())

    def _toggle_shuffle(self):
        state = self._playback_order_playlist_state()
        if self._block_sensitive_action_during_youtube_music("playback-order", state=state):
            return

        if not state:
            self._announce(_("Nenhuma playlist ativa."), ANNOUNCE_ERRORS)
            return

        state.shuffle_enabled = not state.shuffle_enabled
        preferred_index = state.current_index if state.current_index >= 0 else 0
        state.reset_playback_order(preferred_index=preferred_index)
        if state.shuffle_enabled and state.items and 0 <= preferred_index < len(state.items):
            state.shuffle_history = [state.items[preferred_index]]
            state.shuffle_history_cursor = 0
        else:
            state.shuffle_history = []
            state.shuffle_history_cursor = -1
        status = _("ativado") if state.shuffle_enabled else _("desativado")
        self._announce(_("Modo aleatório {status}.").format(status=status), ANNOUNCE_STATE)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("Aleatório: {status}.").format(status=status))
        self._refresh_playlist_browser()

    def _cycle_repeat_mode(self):
        state = self._playback_order_playlist_state()
        if self._block_sensitive_action_during_youtube_music("playback-order", state=state):
            return

        if not state:
            self._announce(_("Nenhuma playlist ativa."), ANNOUNCE_ERRORS)
            return

        current_mode_index = REPEAT_MODES.index(state.repeat_mode)
        state.repeat_mode = REPEAT_MODES[(current_mode_index + 1) % len(REPEAT_MODES)]
        self._announce(self._repeat_mode_message(state.repeat_mode) + ".", ANNOUNCE_STATE)
        if hasattr(self, "_set_status_message"):
            mode_label = REPEAT_MODE_LABELS.get(state.repeat_mode, state.repeat_mode)
            self._set_status_message(_("Repetir: {mode}.").format(mode=mode_label))
        self._refresh_playlist_browser()

    def _autoplay_next_is_off(self, state):
        """Reprodução automática desligada: o item escolhido toca e para.

        A sessão AutoDJ é pedida pelo usuário e segue sozinha de propósito.
        """
        if getattr(state, "autodj_session", None):
            return False
        return not getattr(getattr(self, "settings", None), "autoplay_next", True)

    def _toggle_autoplay_next(self, _event=None):
        self.settings.autoplay_next = not self.settings.autoplay_next
        status = _("ativada") if self.settings.autoplay_next else _("desativada")
        self._announce(_("Reprodução automática {status}.").format(status=status), ANNOUNCE_STATE)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("Reprodução automática: {status}.").format(status=status))
        menu_item = getattr(self, "menu_autoplay_next_item", None)
        if menu_item is not None:
            menu_item.Check(self.settings.autoplay_next)
        self._save_settings()

    def _toggle_related_autoplay(self):
        self.settings.youtube_music_autoplay_related = not self.settings.youtube_music_autoplay_related
        status = _("ativado") if self.settings.youtube_music_autoplay_related else _("desativado")
        self._announce(_("Conteúdo relacionado do YouTube Music {status}.").format(status=status), ANNOUNCE_STATE)
        if hasattr(self, "_set_status_message"):
            self._set_status_message(_("Conteúdo relacionado: {status}.").format(status=status))
        self._save_settings()

    def _handle_media_end(self):
        # O temporizador "fim da faixa" tem prioridade sobre repetição, fila e
        # avanço automático: a sessão termina aqui, com a posição preservada.
        if self._sleep_timer_should_stop_at_media_end():
            _logger.debug("Media end: sleep timer armed for end of track; stopping playback.")
            end_state = self._get_active_playlist_state()
            if end_state:
                end_state.was_playing = False
                end_state.last_position_ms = 0
            self._handle_sleep_timer_media_end()
            self._update_time_bar()
            self._refresh_playlist_browser()
            return

        state = self._get_active_playlist_state()
        if not state:
            _logger.debug("Media end: no active playlist state.")
            self._announce(_("Mídia finalizada."), ANNOUNCE_PLAYBACK)
            return

        # Chegou ao fim: a marca de retomada dessa mídia deixa de fazer sentido.
        forget_resume_position = getattr(self, "_forget_resume_position", None)
        if callable(forget_resume_position) and state.current_media_path:
            forget_resume_position(state.current_media_path)

        state.was_playing = False
        state.last_position_ms = 0

        if state.is_folder_tab:
            _logger.debug("Media end: folder tab, no auto-advance.")
            self._update_time_bar()
            self._refresh_playlist_browser()
            return

        if state.repeat_mode == REPEAT_ONE and state.current_media_path:
            _logger.debug("Media end: repeat-one, replaying current track.")
            self._play_media(
                index=self._get_active_playlist_index(),
                announce_message=_("Repetindo faixa atual. {position}").format(position=self._describe_playlist_position(state)),
            )
            return

        if state.repeat_mode == REPEAT_STOP or self._autoplay_next_is_off(state):
            _logger.debug("Media end: no automatic next track, stopping.")
            self._suppress_next_auto_advance = False
            self._update_time_bar()
            self._refresh_playlist_browser()
            self._announce(_("Faixa finalizada."), ANNOUNCE_PLAYBACK)
            return

        if getattr(self, "_suppress_next_auto_advance", False):
            _logger.debug("Media end: auto-advance suppressed for this end event.")
            self._suppress_next_auto_advance = False
            self._update_time_bar()
            self._refresh_playlist_browser()
            return

        should_wrap = state.repeat_mode == REPEAT_ALL
        wrapped_cycle = False
        if should_wrap:
            state.sync_playback_order()
            if state.shuffle_enabled:
                wrapped_cycle = state.playback_order_position == len(state.playback_order) - 1
            else:
                wrapped_cycle = state.current_index == state.item_count - 1

        revert_snapshot = self._snapshot_playlist_state_for_revert(state)
        target = state.move_in_playback_order(1, wrap=should_wrap)
        if target:
            _logger.debug("Media end: advancing to next track in playback order.")
            loop_prefix = _("Nova volta da playlist. ") if wrapped_cycle else ""
            self._play_media(
                index=self._resolve_playlist_tab_index(state),
                announce_message=f"{loop_prefix}{self._describe_playlist_position(state)}",
                revert_snapshot=revert_snapshot,
                auto_skip_direction=1,
            )
            return

        defer_autodj_advance = getattr(self, "_defer_autodj_advance", None)
        if callable(defer_autodj_advance) and defer_autodj_advance(state):
            return

        _logger.debug("Media end: no next track; attempting related autoplay.")
        if self._try_autoplay_related_youtube_music(state):
            return

        self._announce(_("Playlist {title} finalizada.").format(title=state.title), ANNOUNCE_PLAYBACK)
