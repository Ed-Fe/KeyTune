import wx

from ...about import AboutDialog
from ...changelog import ChangelogDialog
from ...exit_watchdog import SHUTDOWN_DEADLINE_SECONDS, arm_exit_watchdog
from ... import interface_sounds
from ...interface_sounds.custom import remove_unused_custom_sounds
from ...i18n import _
from ...log import get_logger, setup_logging
from ...playlists.queue_dialog import QueueManagerDialog
from ...preferences import AudioOutputDialog, PreferencesDialog
from ...restart import request_restart
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PLAYBACK

_logger = get_logger(__name__)


class AppCommandsMixin:
    def on_open_about(self, _event):
        dialog = AboutDialog(self, on_open_credits=self._open_credits_document)
        try:
            dialog.ShowModal()
        finally:
            dialog.Destroy()

    def on_open_changelog(self, _event):
        dialog = ChangelogDialog(self)
        try:
            dialog.ShowModal()
        finally:
            dialog.Destroy()

    def on_open_preferences(self, _event):
        previous_settings = self.settings
        previous_podcast_region = self._podcast_region()
        dialog = PreferencesDialog(
            self,
            self.settings,
            audio_output_devices=self._audio_output_devices(),
            monitor_volume=self.monitor_volume,
        )
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return
            self.settings = dialog.get_settings()
            monitor_volume = dialog.get_monitor_volume()
        finally:
            dialog.Destroy()

        setup_logging(self.settings.logging_enabled, self.settings.logging_level)
        # Os arquivos de som trocados ou abandonados na tela não servem mais para nada.
        remove_unused_custom_sounds(self.settings.interface_sounds_custom)

        if not self.settings.remember_last_folder:
            self.settings.last_open_dir = ""

        if self.current_volume == previous_settings.default_volume:
            self.current_volume = self.settings.default_volume
            self._apply_current_volume()

        if self.settings.disable_video_output != previous_settings.disable_video_output:
            self._refresh_player_backend_for_video_output_setting()

        audio_output_updated = True
        if self.settings.audio_output_device_id != previous_settings.audio_output_device_id:
            audio_output_updated = self._set_audio_output_device(
                self.settings.audio_output_device_id,
                announce=True,
                previous_device_id=previous_settings.audio_output_device_id,
            )
            if not audio_output_updated:
                self._save_settings()
        else:
            self._save_settings()

        monitor_announcement = self._apply_monitor_preferences(previous_settings, monitor_volume)
        self._refresh_tray_icon()

        handle_youtube_music_preferences_change = getattr(self, "_handle_youtube_music_preferences_change", None)
        if callable(handle_youtube_music_preferences_change):
            handle_youtube_music_preferences_change(previous_settings)

        handle_smart_library_preferences_change = getattr(self, "_handle_smart_library_preferences_change", None)
        if callable(handle_smart_library_preferences_change):
            handle_smart_library_preferences_change(previous_settings)

        handle_autodj_preferences_change = getattr(self, "_handle_autodj_preferences_change", None)
        if callable(handle_autodj_preferences_change):
            handle_autodj_preferences_change(previous_settings)

        handle_radio_preferences_change = getattr(self, "_handle_radio_preferences_change", None)
        if callable(handle_radio_preferences_change):
            handle_radio_preferences_change(previous_settings)

        self._handle_podcast_preferences_change(previous_podcast_region)
        handle_subtitle_preferences_change = getattr(self, "_handle_subtitle_preferences_change", None)
        if callable(handle_subtitle_preferences_change):
            handle_subtitle_preferences_change(previous_settings)

        if monitor_announcement:
            self._announce(monitor_announcement, ANNOUNCE_PLAYBACK)
        elif audio_output_updated:
            self._announce(_("Preferências salvas."), ANNOUNCE_CONFIRMATIONS)
        else:
            self._announce(
                _("Preferências salvas, mas o dispositivo de áudio anterior foi mantido."),
                ANNOUNCE_CONFIRMATIONS,
            )

        if self.settings.language != previous_settings.language:
            self._offer_restart_for_language()

    def _offer_restart_for_language(self):
        """O idioma da interface só muda com o player aberto de novo: oferece reabri-lo já."""
        interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
        with wx.MessageDialog(
            self,
            _("O idioma da interface muda quando o KeyTune é aberto de novo. Deseja reiniciar o KeyTune agora?"),
            _("Idioma da interface"),
            wx.YES_NO | wx.YES_DEFAULT | wx.ICON_QUESTION,
        ) as dialog:
            if dialog.ShowModal() != wx.ID_YES:
                return
        self._app_restart_pending = True
        request_restart()
        self.Close()

    def on_cycle_audio_output_device(self, _event):
        dialog = AudioOutputDialog(
            self,
            self._audio_output_devices(),
            self._current_audio_output_device_id(),
        )
        try:
            if dialog.ShowModal() != wx.ID_OK:
                return
            selected_device_id = dialog.selected_device_id()
        finally:
            dialog.Destroy()

        self._set_audio_output_device(selected_device_id)

    def on_show_keyboard_help(self, _event):
        self._show_keyboard_help_dialog()

    def on_tab_changed(self, event):
        if self._suppress_tab_change_event:
            event.Skip()
            return

        # A tela cheia mostra só o vídeo da aba em que foi aberta.
        self._exit_video_fullscreen(announce=False)

        old_index = event.GetOldSelection()
        if old_index != wx.NOT_FOUND:
            if self._get_playlist_state(old_index):
                self._capture_tab_state(old_index)
            else:
                self._capture_active_playlist_state()

        new_index = event.GetSelection()
        if new_index != wx.NOT_FOUND:
            self._activate_tab(new_index, announce=True)
            self._emit_plugin_event("tab.changed", {"index": new_index})

        event.Skip()

    def on_progress_timer(self, _event):
        # Antes da barra de tempo: se ela falhar, o tempo ouvido (que decide se
        # uma faixa com erro é pulada) continua contando.
        note_playback_progress = getattr(self, "_note_active_playback_progress", None)
        if callable(note_playback_progress):
            try:
                note_playback_progress()
            except Exception:
                _logger.debug("Counting the time heard failed.", exc_info=True)
        self._update_time_bar()
        record_snapshot = getattr(self, "_record_playback_state_snapshot", None)
        if callable(record_snapshot):
            record_snapshot()
        refresh_runtime_stream_title = getattr(self, "_refresh_active_runtime_stream_title", None)
        if callable(refresh_runtime_stream_title):
            refresh_runtime_stream_title()
        maybe_report_youtube_music_history = getattr(self, "_maybe_report_youtube_music_history", None)
        if callable(maybe_report_youtube_music_history):
            maybe_report_youtube_music_history()
        maybe_report_youtube_watch_time = getattr(self, "_maybe_report_youtube_watch_time", None)
        if callable(maybe_report_youtube_watch_time):
            maybe_report_youtube_watch_time()
        maybe_handle_sponsorblock = getattr(self, "_maybe_handle_sponsorblock_segment", None)
        if callable(maybe_handle_sponsorblock):
            maybe_handle_sponsorblock()
        maybe_announce_chapter = getattr(self, "_maybe_announce_chapter_change", None)
        if callable(maybe_announce_chapter):
            maybe_announce_chapter()
        maybe_prefetch_related = getattr(self, "_maybe_prefetch_related_youtube_music", None)
        if callable(maybe_prefetch_related):
            maybe_prefetch_related()
        maybe_keepalive_smtc = getattr(self, "_maybe_keepalive_smtc", None)
        if callable(maybe_keepalive_smtc):
            maybe_keepalive_smtc()
        # Com um trecho em repetição A-B a faixa não chega ao fim: nada de
        # preparar a próxima, nem de começar o crossfade perto do fim.
        ab_repeat_active = getattr(self, "_ab_repeat_active", None)
        if callable(ab_repeat_active) and ab_repeat_active():
            # Pode ter sido ligada já perto do fim, com o pular silêncio seguro para a
            # transição; o trecho repetido volta a pular as pausas.
            release_hold = getattr(self, "_release_silence_skip_transition_hold", None)
            if callable(release_hold):
                release_hold()
            return
        maybe_prepare_autodj = getattr(self, "_maybe_prepare_autodj_transition", None)
        if callable(maybe_prepare_autodj):
            maybe_prepare_autodj()
        # Poll for the automatic crossfade start window here, on the slower
        # progress timer, instead of on the high-frequency crossfade timer.
        # The crossfade window already includes startup headroom, so 500 ms
        # granularity is plenty to decide when to begin the transition — and
        # the 15 ms timer can stay idle until a crossfade is actually running.
        maybe_preload_next_track = getattr(self, "_maybe_preload_next_track", None)
        if callable(maybe_preload_next_track):
            maybe_preload_next_track()
        update_silence_hold = getattr(self, "_update_silence_skip_transition_hold", None)
        if callable(update_silence_hold):
            update_silence_hold()
        maybe_start_crossfade = getattr(self, "_maybe_start_automatic_crossfade", None)
        if callable(maybe_start_crossfade) and getattr(self, "_crossfade_state", None) is None:
            maybe_start_crossfade()

    def on_crossfade_timer(self, _event):
        self._handle_playback_timer_tick()

    def on_video_panel_resize(self, _event):
        self._bind_player_to_window()
        self._refresh_player_visual_hints()

    def on_video_panel_focus(self, event, video_panel=None):
        # Keep keyboard focus on the wx video panel — a real, screen-reader
        # labelled child that wx can restore on window activation — instead of
        # bouncing to the frame (which, not being its own child, wx can't
        # restore, so focus fell onto the tab switcher). SetFocusIgnoringChildren
        # focuses the panel itself rather than delegating down to the native MPV
        # surface, which must never hold keyboard focus. When wx restores focus
        # via the delegating SetFocus() (e.g. on activation), the surface briefly
        # gets it and this handler pulls it back up to the panel.
        if video_panel is not None and wx.Window.FindFocus() is not video_panel:
            wx.CallAfter(self._focus_player_surface, video_panel)
        event.Skip()

    def _focus_player_surface(self, video_panel=None):
        """Move keyboard focus to the player area (the wx video panel).

        With no argument, targets the current page's video panel. Returns True
        when a panel was focused, False if it fell back to the frame.
        """
        if video_panel is None:
            page = self.notebook.GetCurrentPage() if hasattr(self, "notebook") else None
            video_panel = getattr(page, "video_panel", None) if page is not None else None

        if isinstance(video_panel, wx.Window) and bool(video_panel) and video_panel.IsShownOnScreen():
            video_panel.SetFocusIgnoringChildren()
            return True

        self.SetFocus()
        return False

    def on_exit(self, _event):
        # Arquivo > Sair encerra de fato, mesmo com "fechar para a bandeja" ligado.
        self._exit_requested = True
        self.Close()

    def on_close(self, event):
        close_to_tray_requested = getattr(self, "_close_to_tray_requested", None)
        if callable(close_to_tray_requested) and close_to_tray_requested(event):
            return

        # Reiniciando (atualização ou troca de idioma) não há o que confirmar nem som de despedida.
        restarting = getattr(self, "_update_restart_pending", False) or getattr(self, "_app_restart_pending", False)
        if not restarting and self.settings.confirm_on_exit and event.CanVeto():
            interface_sounds.play_for(self, interface_sounds.SOUND_QUESTION)
            with wx.MessageDialog(
                self,
                _("Deseja realmente sair do KeyTune?"),
                _("Confirmar saída"),
                wx.YES_NO | wx.NO_DEFAULT | wx.ICON_QUESTION,
            ) as dialog:
                if dialog.ShowModal() != wx.ID_YES:
                    self._exit_requested = False
                    event.Veto()
                    return

        _logger.info("Shutting down (update restart: %s)", bool(getattr(self, "_update_restart_pending", False)))
        arm_exit_watchdog(SHUTDOWN_DEADLINE_SECONDS)

        # Cada etapa roda isolada: uma exceção em uma delas não pode impedir as
        # seguintes nem o Destroy(), senão o processo fica vivo sem janela.
        def step(action, *args):
            try:
                action(*args)
            except Exception:
                _logger.exception("Shutdown step failed: %s", getattr(action, "__name__", action))

        def stop_timers():
            for name in ("progress_timer", "crossfade_timer", "sleep_timer"):
                timer = getattr(self, name, None)
                if timer is not None and timer.IsRunning():
                    timer.Stop()

        def stop_plugins():
            if hasattr(self, "plugin_service"):
                self.plugin_service.stop_all()

        step(stop_timers)
        for name in (
            "_stop_youtube_notification_checks",
            "_stop_youtube_live_chat_updates",
            "_cancel_youtube_music_browser_login",
        ):
            stopper = getattr(self, name, None)
            if stopper is not None:
                step(stopper)
        step(self._dispose_equalizer_ui_cache)
        step(stop_plugins)
        step(self._shutdown_autodj_service)
        step(self._shutdown_download)
        step(self._shutdown_convert)
        step(self._shutdown_tag_editor)

        # Signal every background worker to stop up front so their shutdown
        # waits overlap instead of stacking. The session save (disk I/O) then
        # runs while those workers wind down, and the joins happen afterwards.
        # A posição de retomada precisa ser gravada antes de a fila da
        # biblioteca ser fechada, senão a última faixa perde o ponto de parada.
        step(self._flush_smart_library_playback_state)

        step(self._begin_library_loader_shutdown)
        step(self._close_monitor_output)
        step(self._begin_player_backend_shutdown)
        step(self._begin_smart_library_shutdown)
        closing_sound = not restarting and interface_sounds.play_for(self, interface_sounds.SOUND_APP_CLOSED)
        step(self.announcer.request_close)

        step(self._save_session)

        step(self._finish_library_loader_shutdown)
        step(self._finish_player_backend_shutdown)
        step(self._finish_smart_library_shutdown)
        step(self._finish_tag_editor_shutdown)
        step(self._shutdown_smtc_service)
        step(self._unregister_global_hotkeys)
        step(self._shutdown_tray)
        step(self.announcer.close)
        if closing_sound:
            # O som toca enquanto o resto fecha; a janela some já e só o fim dele é esperado.
            self.Hide()
            interface_sounds.wait_until_played()
        self.Destroy()
        _logger.info("Shutdown finished; window destroyed")

    def _enqueue_selected_item(self):
        # A fila pertence sempre à playlist que está tocando (opção a): assim
        # "adicionar à fila" afeta o que toca a seguir, não a aba navegada.
        state = self._get_active_playlist_state()
        if not state:
            self._announce(_("Nenhuma playlist ativa."), ANNOUNCE_ERRORS)
            return

        browser = self._get_browser_panel()
        paths = []

        # Tenta pegar as músicas que estão selecionadas na lista, ignorando o foco
        if browser:
            paths = browser.get_selected_item_paths()

        # Se nada foi selecionado na lista, usa a música que está tocando agora
        if not paths and state.current_media_path:
            paths = [state.current_media_path]

        if not paths:
            self._announce(_("Nenhum item selecionado para adicionar à fila."), ANNOUNCE_ERRORS)
            return

        added = 0
        removed = 0
        last_added_label = ""
        last_removed_label = ""

        # Alterna cada caminho: se já está na fila, remove; caso contrário, enfileira.
        for path in paths:
            label = self._queue_entry_label(state, path)
            if state.is_queued(path):
                if state.dequeue_item(path):
                    removed += 1
                    last_removed_label = label
            elif state.enqueue_item(path, label):
                added += 1
                last_added_label = label

        self._announce_queue_toggle(added, removed, last_added_label, last_removed_label)

    def _enqueue_media_paths(self, media_paths):
        """Põe *media_paths* na fila da playlist que está tocando, sem alternar."""
        state = self._get_active_playlist_state()
        if not state or state.is_loading:
            self._announce(_("Nenhuma playlist ativa."), ANNOUNCE_ERRORS)
            return False

        added = 0
        last_added_label = ""
        for path in media_paths:
            label = self._queue_entry_label(state, path)
            if state.enqueue_item(path, label):
                added += 1
                last_added_label = label

        if added and self._is_current_playlist_state(state):
            self._refresh_playlist_browser()
        if added:
            self._announce_queue_toggle(added, 0, last_added_label, "")
        else:
            self._announce(_("Os itens selecionados já estão na fila de reprodução."), ANNOUNCE_ERRORS)
        return added > 0

    def _announce_queue_toggle(self, added, removed, added_label, removed_label):
        if added:
            interface_sounds.play_for(self, interface_sounds.SOUND_QUEUE_ADDED)
        elif removed:
            interface_sounds.play_for(self, interface_sounds.SOUND_QUEUE_REMOVED)
        if added and removed:
            self._announce(
                _("{added} itens adicionados e {removed} removidos da fila de reprodução.").format(
                    added=added, removed=removed
                ),
                ANNOUNCE_CONFIRMATIONS
            )
        elif added == 1:
            self._announce(
                _("{item} adicionado à fila de reprodução.").format(item=added_label),
                ANNOUNCE_CONFIRMATIONS,
            )
        elif added > 1:
            self._announce(
                _("{count} itens adicionados à fila de reprodução.").format(count=added),
                ANNOUNCE_CONFIRMATIONS,
            )
        elif removed == 1:
            self._announce(
                _("{item} removido da fila de reprodução.").format(item=removed_label),
                ANNOUNCE_CONFIRMATIONS,
            )
        elif removed > 1:
            self._announce(
                _("{count} itens removidos da fila de reprodução.").format(count=removed),
                ANNOUNCE_CONFIRMATIONS,
            )
        else:
            self._announce(_("Nenhum item pôde ser adicionado à fila."), ANNOUNCE_ERRORS)

    def _queue_entry_label(self, state, path):
        label = self._media_label_from_playlist_state(state, path)
        return label or self._media_label(path)

    def _open_queue_manager(self):
        state = self._get_active_playlist_state()
        if not state:
            self._announce(_("Nenhuma playlist ativa."), ANNOUNCE_ERRORS)
            return

        if not state.queue_paths():
            self._announce(
                _("A fila de reprodução está vazia. Use Ctrl+Shift+F para adicionar itens."),
                ANNOUNCE_ERRORS,
            )
            return

        dialog = QueueManagerDialog(
            self,
            get_entries=lambda: [(path, self._queue_entry_label(state, path)) for path in state.queue_paths()],
            on_remove=state.remove_queue_entry,
            on_move=state.move_queue_entry,
            on_clear=state.clear_queue,
            announce=self._announce,
        )
        try:
            dialog.ShowModal()
        finally:
            dialog.Destroy()

    def toggle_lyrics_panel(self):
        """Toggle the lyrics panel visibility and sync the UI checkbox.

        Opening moves focus to the lyrics text so a screen-reader user lands
        directly on the lyrics; closing returns focus to wherever it was before
        opening (the player, the item list, ...) instead of jumping to the tab
        switcher.
        """
        lyrics_panel = getattr(self, "lyrics_panel", None)
        if lyrics_panel is None:
            return

        is_shown = lyrics_panel.IsShown()

        if not is_shown:
            # Remember the pre-open focus so closing can restore it.
            focused = wx.Window.FindFocus()
            self._focus_before_lyrics = focused if isinstance(focused, wx.Window) else None

        if not is_shown:
            prepare = getattr(lyrics_panel, "prepare_for_focus", None)
            if callable(prepare):
                prepare()
        lyrics_panel.Show(not is_shown)

        lyrics_checkbox = getattr(self, "lyrics_checkbox", None)
        if lyrics_checkbox is not None:
            lyrics_checkbox.SetValue(not is_shown)

        self.Layout()

        if not is_shown:
            text_ctrl = getattr(lyrics_panel, "lyrics_text_ctrl", None)
            if text_ctrl is not None:
                text_ctrl.SetFocus()
        else:
            self._restore_focus_before_lyrics()

    def _restore_focus_before_lyrics(self):
        """Return focus to the control that had it before the lyrics opened.

        Falls back to the active item list, then the frame (player area), so
        focus never gets stranded on the now-hidden panel or the tab switcher.
        """
        lyrics_panel = getattr(self, "lyrics_panel", None)
        target = getattr(self, "_focus_before_lyrics", None)
        self._focus_before_lyrics = None

        if (
            isinstance(target, wx.Window)
            and bool(target)
            and target is not lyrics_panel
            and not self._window_is_descendant_of(target, lyrics_panel)
            and target.IsShownOnScreen()
            and target.IsEnabled()
        ):
            target.SetFocus()
            return

        browser = self._get_browser_panel()
        items_list = getattr(browser, "items_list", None) if browser is not None else None
        if items_list is not None:
            items_list.SetFocus()
        else:
            self._focus_player_surface()
