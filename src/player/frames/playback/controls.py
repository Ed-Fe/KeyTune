from ...constants import PROGRESS_GAUGE_RANGE, REPEAT_OFF
from ...easter_eggs import MaxVolumeCounter, max_volume_message
from ...volume_boost import (
    clamp_user_volume,
    describe_volume,
    peak_limit_message,
    peak_limits_boost,
    safe_boost_gain,
    unknown_peak_message,
    volume_boost_limit,
)
from ...i18n import _
from .live import is_live_media
from .announcer import cut_track_announcement, reset_track_announcement
from .monitor import monitoring_enabled, track_output_volume
from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_PLAYBACK, ANNOUNCE_SPEED_PITCH

PLAYBACK_RATE_STEP = 0.25
PLAYBACK_RATE_MIN = 0.25
PLAYBACK_RATE_MAX = 3.0

PITCH_SEMITONES_MIN = -12
PITCH_SEMITONES_MAX = 12


class PlaybackControlsMixin:
    def _format_time_ms(self, milliseconds):
        if milliseconds is None or milliseconds < 0:
            return _("tempo desconhecido")

        total_seconds = int(milliseconds // 1000)
        hours, remainder = divmod(total_seconds, 3600)
        minutes, seconds = divmod(remainder, 60)

        if hours:
            return f"{hours}:{minutes:02}:{seconds:02}"
        return f"{minutes}:{seconds:02}"

    def _time_bar_accessible_value(self):
        return self.progress_label.GetLabel()

    def _maybe_refresh_player_visual_hints(self):
        # The video overlay hints only depend on the active tab's current media
        # and the video-output setting. Gate the (per-tab, string-building)
        # refresh on a cheap signature so the 500 ms progress timer does not
        # rebuild every page's overlay twice per second while nothing relevant
        # changed. A tab switch refreshes the now-visible page unconditionally
        # (see TabManagementMixin._activate_tab).
        active_state = (
            self._get_active_playlist_state() if hasattr(self, "_get_active_playlist_state") else None
        )
        signature = (
            getattr(active_state, "current_media_path", None),
            bool(getattr(self.settings, "disable_video_output", False)),
            # A live changes what the panel says.
            is_live_media(self.player.get_media()) if hasattr(self, "player") else False,
        )
        if getattr(self, "_last_visual_hints_signature", "__unset__") == signature:
            return
        self._last_visual_hints_signature = signature
        self._refresh_player_visual_hints()

    def _remember_live_watch_baseline(self):
        """Note where the player joined the live, once per start.

        Called on the progress tick; ``_finish_media_start`` clears it so every
        (re)connection measures its own watched time.
        """
        if getattr(self, "_live_watch_baseline_ms", None) is not None:
            return
        current_time = self.player.get_time()
        if current_time is not None and current_time >= 0:
            self._live_watch_baseline_ms = current_time

    def _set_progress_label(self, text):
        # The progress timer refreshes this label twice per second; skip the
        # SetLabel call (and the re-layout/repaint it triggers) when the text
        # has not changed since the last tick.
        if getattr(self, "_last_progress_label_text", None) == text:
            return
        self._last_progress_label_text = text
        self.progress_label.SetLabel(text)

    def _set_progress_gauge_value(self, value):
        bounded_value = max(0, min(PROGRESS_GAUGE_RANGE, int(value)))
        if getattr(self, "_last_progress_gauge_value", None) == bounded_value:
            return
        self._last_progress_gauge_value = bounded_value
        self.progress_gauge.SetValue(bounded_value)

    def _update_time_bar(self):
        if not hasattr(self, "progress_label") or not hasattr(self, "progress_gauge"):
            return

        media = self.player.get_media() if hasattr(self, "player") else None
        if media is None:
            self._set_progress_label(_("Tempo: nenhuma mídia carregada."))
            self._set_progress_gauge_value(0)
            self._maybe_refresh_player_visual_hints()
            return

        if is_live_media(media):
            # A live has no duration to show: a fixed label keeps the screen
            # reader quiet instead of re-announcing a ticking clock.
            self._set_progress_label(_("Tempo: transmissão ao vivo"))
            self._set_progress_gauge_value(PROGRESS_GAUGE_RANGE)
            self._remember_live_watch_baseline()
            self._maybe_refresh_player_visual_hints()
            return

        current_time = self.player.get_time()
        if current_time is None or current_time < 0:
            current_time = 0

        total_time = self.player.get_length()
        current_label = self._format_time_ms(current_time)

        if total_time is None or total_time <= 0:
            self._set_progress_label(_("Tempo: {current} / duração desconhecida").format(current=current_label))
            if self.player.is_playing():
                # Pulse() drives an indeterminate animation, so it must run every
                # tick; invalidate the cached value so a later real SetValue applies.
                self._last_progress_gauge_value = None
                self.progress_gauge.Pulse()
            else:
                self._set_progress_gauge_value(0)
            self._maybe_refresh_player_visual_hints()
            return

        bounded_current_time = max(0, min(current_time, total_time))
        percentage = int(round((bounded_current_time / total_time) * 100)) if total_time > 0 else 0
        gauge_value = int(round((bounded_current_time / total_time) * PROGRESS_GAUGE_RANGE)) if total_time > 0 else 0
        total_label = self._format_time_ms(total_time)

        self._set_progress_label(
            _("Tempo: {current} / {total} ({percent}%)").format(
                current=current_label,
                total=total_label,
                percent=percentage,
            )
        )
        self._set_progress_gauge_value(gauge_value)
        self._maybe_refresh_player_visual_hints()

    def _seek_relative(self, delta_ms):
        if self._crossfade_state:
            if self._crossfade_state.get("phase") == "running":
                self._finish_crossfade()
            else:
                self._cancel_crossfade_transition(
                    stop_incoming=True, stop_outgoing=False, invalidate_requests=True, restore_selection=True,
                )

        media = self.player.get_media()
        if media is None:
            return

        if is_live_media(media):
            self._announce_live_seek_unavailable()
            return

        current_time = self.player.get_time()
        if current_time is None or current_time < 0:
            current_time = 0

        target_time = max(0, current_time + delta_ms)
        self.player.set_time(target_time)
        self._update_time_bar()
        note_subtitle_seek = getattr(self, "_note_subtitle_seek", None)
        if callable(note_subtitle_seek):
            note_subtitle_seek()

    def _change_volume(self, delta, *, announce=False):
        if monitoring_enabled(getattr(self, "settings", None)):
            self._set_monitor_volume(self.monitor_volume + delta)
            self._announce(
                _("Volume da monitoração: {volume}%.").format(volume=self.monitor_volume),
                ANNOUNCE_PLAYBACK,
            )
            return
        counter = getattr(self, "_max_volume_counter", None)
        if counter is None:
            counter = self._max_volume_counter = MaxVolumeCounter()
        limit = volume_boost_limit(getattr(self, "settings", None))
        previous_volume = self.current_volume
        reached_fifth_attempt = counter.feed(previous_volume, delta, maximum=limit)
        self.current_volume = clamp_user_volume(previous_volume + delta, limit)
        self._apply_current_volume()
        if announce:
            self._announce_current_volume()
        elif delta > 0 and self.current_volume > 100:
            self._announce_volume_boost_limit(previous_volume)
        if reached_fifth_attempt:
            self._announce(max_volume_message())

    def _track_peak_state(self):
        player = getattr(self, "player", None)
        known = bool(callable(getattr(player, "track_peak_known", None)) and player.track_peak_known())
        peak = player.track_peak() if known and callable(getattr(player, "track_peak", None)) else None
        return peak, known

    def _announce_volume_boost_limit(self, previous_volume):
        """Avisa quando subir o volume não aumenta o som, porque o pico da faixa segurou."""
        peak, known = self._track_peak_state()
        if not known:
            return
        if peak is None:
            self._announce(unknown_peak_message())
            return
        if peak_limits_boost(peak, self.current_volume) and safe_boost_gain(peak, self.current_volume) <= safe_boost_gain(peak, previous_volume) + 1e-6:
            self._announce(peak_limit_message())

    def _format_playback_rate(self, rate):
        return f"{rate:g}x"

    def _change_playback_rate(self, delta):
        new_rate = round(self.current_playback_rate + delta, 2)
        self.current_playback_rate = max(PLAYBACK_RATE_MIN, min(PLAYBACK_RATE_MAX, new_rate))
        self._apply_current_playback_rate()
        self._announce_current_playback_rate()

    def _reset_playback_rate(self):
        self.current_playback_rate = 1.0
        self._apply_current_playback_rate()
        self._announce_current_playback_rate()

    def _announce_current_playback_rate(self):
        self._announce(
            _("Velocidade de reprodução: {rate}.").format(rate=self._format_playback_rate(self.current_playback_rate)),
            ANNOUNCE_SPEED_PITCH
        )

    def _format_pitch_label(self, semitones):
        if semitones == 0:
            return _("tom original")
        return _("{semitones:+d} semitons").format(semitones=semitones)

    def _change_pitch_semitones(self, delta):
        new_semitones = self.current_pitch_semitones + delta
        self.current_pitch_semitones = max(PITCH_SEMITONES_MIN, min(PITCH_SEMITONES_MAX, new_semitones))
        self._apply_equalizer_state_to_current_playback()
        self._announce_current_pitch()

    def _reset_pitch_semitones(self):
        self.current_pitch_semitones = 0
        self._apply_equalizer_state_to_current_playback()
        self._announce_current_pitch()

    def _announce_current_pitch(self):
        self._announce(
            _("Tom: {pitch}.").format(pitch=self._format_pitch_label(self.current_pitch_semitones)),
            ANNOUNCE_SPEED_PITCH,
        )

    def _seek_to_start(self):
        if self._crossfade_state:
            if self._crossfade_state.get("phase") == "running":
                self._finish_crossfade()
            else:
                self._cancel_crossfade_transition(
                    stop_incoming=True, stop_outgoing=False, invalidate_requests=True, restore_selection=True,
                )

        media = self.player.get_media()
        if media is None:
            return

        if is_live_media(media):
            self._announce_live_seek_unavailable()
            return

        self.player.set_time(0)
        self._update_time_bar()
        note_subtitle_seek = getattr(self, "_note_subtitle_seek", None)
        if callable(note_subtitle_seek):
            note_subtitle_seek()
        self._announce(_("Início do arquivo."), ANNOUNCE_PLAYBACK)

    def _seek_to_end(self):
        if self._crossfade_state:
            if self._crossfade_state.get("phase") == "running":
                # A faixa nova acaba já: o locutor não a anuncia.
                self._finish_crossfade(announce=False)
            else:
                self._cancel_crossfade_transition(
                    stop_incoming=True, stop_outgoing=False, invalidate_requests=True, restore_selection=True,
                )

        media = self.player.get_media()
        if media is None:
            return

        if is_live_media(media):
            self._announce_live_seek_unavailable()
            return

        media_length = self.player.get_length()
        if media_length is None or media_length <= 0:
            self.player.set_position(0.99)
        else:
            self.player.set_time(max(0, media_length - 1000))

        self._update_time_bar()
        note_subtitle_seek = getattr(self, "_note_subtitle_seek", None)
        if callable(note_subtitle_seek):
            note_subtitle_seek()
        self._announce(_("Fim do arquivo."), ANNOUNCE_PLAYBACK)

    def _play_selected_playlist(self):
        # Enter no player: a playlist à vista assume a reprodução, de onde
        # tinha parado. O Espaço continua valendo para o que já está tocando.
        selected_index = self._get_selected_playlist_index()
        state = self._get_playlist_state(selected_index)
        if self._block_sensitive_action_during_youtube_music("track-selection", state=state):
            return

        if not state or state.is_loading or not state.current_media_path:
            self._announce(_("A playlist atual está vazia."), ANNOUNCE_ERRORS)
            return

        if self._is_active_playlist_state(state) and self.player.get_media():
            if not self.player.is_playing():
                self._toggle_play_pause()
            return

        self._resume_playlist_tab(selected_index, announce=False, force_play=True)

    def _toggle_play_pause(self):
        # Espaço controla sempre o que está no player, seja qual for a aba à vista.
        state = self._get_active_playlist_state()
        if not self.player.get_media():
            media_start_is_pending = getattr(self, "_media_start_is_pending", None)
            if callable(media_start_is_pending) and media_start_is_pending():
                self._announce(_("A mídia ainda está carregando."), ANNOUNCE_ERRORS)
                return
            # Player vazio: a playlist à vista retoma de onde tinha parado.
            selected_index = self._get_selected_playlist_index()
            selected_state = self._get_playlist_state(selected_index)
            if selected_state and selected_state.current_media_path and not selected_state.is_loading:
                self._resume_playlist_tab(selected_index, announce=False, force_play=True)
                return
            self.on_open(None)
            return

        if self._crossfade_state:
            if self._crossfade_state.get("phase") == "running":
                # Vai pausar (ou voltar a tocar logo depois): sem fala do locutor.
                self._finish_crossfade(announce=False)
            else:
                self._cancel_crossfade_transition(
                    stop_incoming=True, stop_outgoing=False, invalidate_requests=True, restore_selection=True,
                )

        if self.player.is_playing():
            active_player_key = self._active_player_key
            cut_track_announcement(self)

            def finish_pause():
                reset_track_announcement(self)
                player = self._managed_player(active_player_key)
                if player is not None:
                    try:
                        player.pause()
                    except Exception:
                        pass
                volume = (
                    track_output_volume(self)
                    if monitoring_enabled(getattr(self, "settings", None)) else self.current_volume
                )
                self._apply_volume_to_player(active_player_key, volume)
                if state:
                    state.was_playing = False
                self._update_time_bar()
                self._announce(_("Pausado."), ANNOUNCE_PLAYBACK)
                if hasattr(self, "_set_status_message") and state and state.current_media_path:
                    self._set_status_message(
                        _("Pausado: {name}").format(name=self._media_label(state.current_media_path)),
                        auto_clear_ms=0,
                    )
                refresh_smtc = getattr(self, "_refresh_smtc_state", None)
                if callable(refresh_smtc):
                    refresh_smtc()

            self._perform_short_fade_out(active_player_key, finish_pause)
        else:
            self._bind_player_to_window()
            self.player.play()
            if state:
                state.was_playing = True
            self._update_time_bar()
            self._announce(_("Reprodução retomada."), ANNOUNCE_PLAYBACK)
            if hasattr(self, "_set_status_message") and state and state.current_media_path:
                self._set_status_message(
                    _("Tocando: {name}").format(name=self._media_label(state.current_media_path)),
                    auto_clear_ms=0,
                )
            refresh_smtc = getattr(self, "_refresh_smtc_state", None)
            if callable(refresh_smtc):
                refresh_smtc()

    def _announce_live_seek_unavailable(self):
        self._announce(_("Não é possível avançar ou voltar em uma transmissão ao vivo."), ANNOUNCE_ERRORS)

    def _announce_playback_time(self):
        media = self.player.get_media()
        if not media:
            self._announce(_("Nenhuma mídia carregada."), ANNOUNCE_ERRORS)
            return

        current_time = self.player.get_time()
        if is_live_media(media):
            # MPV joins a live partway into its buffer, so measure from where we started.
            watched_ms = max(0, (current_time or 0) - (getattr(self, "_live_watch_baseline_ms", None) or 0))
            watched_label = self._format_time_ms(watched_ms)
            self._announce(
                _("Transmissão ao vivo. Você está assistindo há {time}.").format(time=watched_label),
            )
            return

        if current_time is None or current_time < 0:
            current_time = 0

        total_time = self.player.get_length()
        current_label = self._format_time_ms(current_time)

        if total_time is None or total_time <= 0:
            self._announce(f"{current_label}.")
            return

        total_label = self._format_time_ms(total_time)
        percentage = int(max(0, min(100, round((max(0, current_time) / total_time) * 100)))) if total_time > 0 else 0
        self._announce(
            _("{current} de {total}. {percent}%.").format(current=current_label, total=total_label, percent=percentage),
        )

    def _playback_volume_status(self):
        if self.current_volume <= 100:
            return _("Volume {volume}%.").format(volume=self.current_volume)
        peak, known = self._track_peak_state()
        return describe_volume(self.current_volume, peak, peak_known=known)

    def _announce_current_volume(self):
        if monitoring_enabled(getattr(self, "settings", None)):
            self._announce(self._monitor_and_broadcast_volume_status())
        else:
            peak, known = self._track_peak_state()
            self._announce(describe_volume(self.current_volume, peak, peak_known=known))

    def _append_sleep_timer_status(self, status_parts):
        sleep_timer_sentence = getattr(self, "_sleep_timer_status_sentence", None)
        if not callable(sleep_timer_sentence):
            return
        sentence = sleep_timer_sentence()
        if sentence:
            status_parts.append(sentence)

    def _status_setting_parts(self, state):
        """O que só vale falar quando não está no padrão: velocidade, tom, aleatório e repetição."""
        parts = []
        if self.current_playback_rate != 1.0:
            parts.append(_("Velocidade {rate}.").format(rate=self._format_playback_rate(self.current_playback_rate)))
        if self.current_pitch_semitones != 0:
            parts.append(_("Tom: {pitch}.").format(pitch=self._format_pitch_label(self.current_pitch_semitones)))
        if state and state.shuffle_enabled:
            parts.append(_("Aleatório ligado."))
        if state and state.repeat_mode != REPEAT_OFF:
            parts.append(self._repeat_mode_message(state.repeat_mode) + ".")
        return parts

    def _announce_player_status(self):
        # Do mais procurado para o menos: o que toca, onde está, volume. O que
        # está no padrão (velocidade 1x, tom original, aleatório e repetição
        # desligados) não é falado.
        current_tab = self._get_tab_state()
        state = self._get_active_playlist_state()
        status_parts = []

        media_path = state.current_media_path if state else None
        if not media_path:
            status_parts.append(_("Nenhuma mídia tocando agora."))
        else:
            playback_state = _("tocando") if self.player.is_playing() else _("pausado")
            status_parts.append(
                _("{name}, {state}.").format(name=self._media_label(media_path), state=playback_state)
            )
            radio_now_playing_sentence = getattr(self, "_radio_now_playing_sentence", None)
            if callable(radio_now_playing_sentence) and radio_now_playing_sentence():
                status_parts.append(radio_now_playing_sentence())

            current_time = self.player.get_time()
            if current_time is None or current_time < 0:
                current_time = 0

            total_time = self.player.get_length()
            if is_live_media(self.player.get_media()):
                status_parts.append(_("Transmissão ao vivo."))
            elif total_time is not None and total_time > 0:
                percentage = int(max(0, min(100, round((current_time / total_time) * 100))))
                status_parts.append(
                    _("{current} de {total}. {percent}%.").format(
                        current=self._format_time_ms(current_time),
                        total=self._format_time_ms(total_time),
                        percent=percentage,
                    )
                )
            else:
                status_parts.append(f"{self._format_time_ms(current_time)}.")

            if state.item_count > 1:
                status_parts.append(
                    _("Item {current} de {total}.").format(current=state.current_index + 1, total=state.item_count)
                )

            ab_repeat_status = getattr(self, "_ab_repeat_status_text", None)
            ab_repeat_text = ab_repeat_status() if callable(ab_repeat_status) else ""
            if ab_repeat_text:
                status_parts.append(ab_repeat_text)

        status_parts.append(
            self._monitor_and_broadcast_volume_status()
            if monitoring_enabled(getattr(self, "settings", None))
            else self._playback_volume_status()
        )
        status_parts.extend(self._status_setting_parts(state))
        if current_tab and current_tab is not state:
            status_parts.append(_("Aba atual: {title}.").format(title=current_tab.title))
        self._append_sleep_timer_status(status_parts)
        self._announce(" ".join(status_parts))
