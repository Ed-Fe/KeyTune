from ...i18n import _, ngettext
import os
import threading

import wx

from player.youtube_music.models import YOUTUBE_MUSIC_SCREEN_ID
from player.youtube_music.playlists import (
    extract_playlist_id_from_source,
    extract_playlist_id_from_text,
    extract_video_id_from_text,
)

from ...playlists import PlaylistState
from ._helpers import _youtube_music_has_saved_auth
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_PROGRESS


class LifecycleMixin:
    def _remember_restored_youtube_music_states(self, restored_states):
        pending_states = []
        for state in restored_states or []:
            if self._youtube_music_state_needs_label_refresh(state):
                pending_states.append(state)
        self._restored_youtube_music_states_pending_refresh = pending_states

    def _youtube_music_state_needs_label_refresh(self, state):
        if not isinstance(state, PlaylistState) or not state.items:
            return False

        if not extract_playlist_id_from_source(getattr(state, "source_path", None)):
            return False

        if len(state.browser_item_labels) != len(state.items):
            return True

        return all(
            str(label or "").strip() == (os.path.basename(item) or item)
            for item, label in zip(state.items, state.browser_item_labels)
        )

    def _merge_restored_youtube_music_labels(self, state, playlist_content):
        if not isinstance(state, PlaylistState) or not state.items:
            return False

        labels_by_url = {}
        for item_url, item_label in zip(playlist_content.item_urls, playlist_content.item_labels):
            normalized_label = str(item_label or "").strip()
            if not normalized_label:
                continue
            labels_by_url.setdefault(item_url, []).append(normalized_label)

        updated_labels = []
        for index, item in enumerate(state.items):
            existing_label = state.browser_item_labels[index] if index < len(state.browser_item_labels) else ""
            matching_labels = labels_by_url.get(item)
            if matching_labels:
                updated_labels.append(matching_labels.pop(0))
                continue

            normalized_existing_label = str(existing_label or "").strip()
            updated_labels.append(normalized_existing_label or (os.path.basename(item) or item))

        if updated_labels == state.browser_item_labels:
            return False

        state.browser_item_labels = updated_labels
        state.refresh_browser_item_labels()
        return True

    def _refresh_pending_restored_youtube_music_tabs(self):
        pending_states = [
            state
            for state in getattr(self, "_restored_youtube_music_states_pending_refresh", [])
            if self._youtube_music_state_needs_label_refresh(state)
        ]
        if not pending_states:
            self._restored_youtube_music_states_pending_refresh = []
            return False

        service = self._get_youtube_music_service()

        def worker():
            refreshed_states = []
            for state in pending_states:
                playlist_id = extract_playlist_id_from_source(getattr(state, "source_path", None))
                if not playlist_id:
                    continue

                try:
                    playlist_content = service.get_playlist_content(
                        playlist_id,
                        fallback_title=state.title,
                    )
                except Exception:
                    continue

                refreshed_states.append((state, playlist_content))

            return refreshed_states

        def on_success(refreshed_states):
            self._restored_youtube_music_states_pending_refresh = []
            active_state = self._get_active_playlist_state()
            refreshed_visible_state = False

            for state, playlist_content in refreshed_states:
                if self._merge_restored_youtube_music_labels(state, playlist_content):
                    if state is active_state:
                        refreshed_visible_state = True

            if refreshed_visible_state:
                self._update_title()
                self._refresh_playlist_browser()
            self._auto_load_youtube_music_library_if_needed()

        def on_error(_error):
            self._restored_youtube_music_states_pending_refresh = []
            self._auto_load_youtube_music_library_if_needed()

        return self._run_youtube_music_background_task(worker, on_success, on_error=on_error)

    def on_open_youtube_music(self, _event):
        if not self._youtube_music_integration_enabled():
            return self._announce_youtube_music_integration_disabled()

        if getattr(self, "_youtube_music_dependency_update_in_progress", False):
            message = _(
                "Os recursos adicionais do YouTube Music ainda estão sendo atualizados. "
                "Aguarde a conclusão para abrir a central."
            )
            self._youtube_music_library_status_message = message
            self._refresh_youtube_music_screen_later()
            if hasattr(self, "_set_status_message"):
                self._set_status_message(message)
            self._announce(message, ANNOUNCE_ERRORS)
            return False

        # Building the panel for the first time can take a moment (widget
        # construction). Announce as early as possible so screen-reader users
        # know the shortcut was registered.
        service = self._get_youtube_music_service()
        if (
            service.has_saved_browser_auth()
            and not self._youtube_music_library_has_loaded()
        ):
            if getattr(self, "_youtube_music_dependency_update_in_progress", False):
                self._announce(
                    _("Atualizando recursos adicionais do YouTube Music. A biblioteca será carregada em seguida."),
                    ANNOUNCE_PROGRESS
                )
            else:
                self._announce(
                    _("Carregando conta e biblioteca do YouTube Music. Por favor, aguarde."),
                    ANNOUNCE_PROGRESS
                )

        # Com Esc a aba fecha; ao reabrir, a lista volta no mesmo item e, se o
        # foco estava nela, ele volta para lá em vez de cair na busca.
        resume_in_results = self._get_youtube_music_panel() is None and self._prepare_youtube_music_reopen()
        self._open_screen_tab(
            YOUTUBE_MUSIC_SCREEN_ID,
            "KeyTube",
            self._create_youtube_music_page,
            select=True,
            activation_message=_(
                "Central do KeyTube. Navegue pela lista, faça uma busca ou cole um link."
            ),
            on_activate=self._refresh_youtube_music_screen_later,
            on_close=self._on_youtube_music_tab_closed,
        )
        if resume_in_results:
            # Depois do wx, que ao mostrar a aba nova dá o foco ao primeiro campo,
            # e depois da atualização da aba, que põe a seleção de volta.
            wx.CallAfter(self._focus_youtube_music_results_after_reopen)

        # Library auto-load. Dependency auto-update no longer runs here: it
        # was moved to startup so it can finish (or fail) before the user even
        # opens the tab, instead of stalling tab opening for several seconds.
        self._auto_load_youtube_music_library_if_needed()

    def _on_youtube_music_tab_closed(self):
        if not self._discard_youtube_music_search():
            self._remember_youtube_music_place()
        self._on_youtube_music_screen_closed()

    def _remember_youtube_music_place(self):
        """Guarda o item selecionado e se o foco estava na lista, para a aba reabrir ali.

        A pilha de listas já sobrevive ao fechamento da aba; só a seleção e o
        foco morriam com o painel. É o mesmo que a aba de rádios faz.
        """
        panel = self._get_youtube_music_panel()
        if panel is None:
            return
        selected_ids = panel.get_selected_search_result_ids()
        if selected_ids:
            self._youtube_music_current_results_view().selected_id = selected_ids[0]
        self._youtube_music_resume_in_results = bool(selected_ids) and panel.search_results_have_focus()

    def _prepare_youtube_music_reopen(self):
        """A aba vai ser criada de novo: seleciona o item de antes e diz se o foco volta à lista."""
        resume_in_results = bool(getattr(self, "_youtube_music_resume_in_results", False))
        self._youtube_music_resume_in_results = False
        selected_id = self._youtube_music_current_results_view().selected_id
        if selected_id:
            self._youtube_music_pending_result_selection = selected_id
        return resume_in_results and bool(selected_id)

    def _focus_youtube_music_results_after_reopen(self):
        panel = self._get_youtube_music_panel()
        if panel is not None and panel.IsShownOnScreen():
            panel.focus_search_results()

    def _auto_load_youtube_music_library_if_needed(self):
        service = self._get_youtube_music_service()
        if not service.has_saved_browser_auth():
            return
        if self._youtube_music_library_has_loaded():
            return

        # If the dependency auto-update is still running, don't touch the
        # YouTube Music runtime yet. The dep update's on_success path will
        # trigger this auto-load when it finishes.
        if getattr(self, "_youtube_music_dependency_update_in_progress", False):
            self._youtube_music_library_status_message = (
                _("Atualizando recursos adicionais do YouTube Music. A biblioteca será carregada em seguida.")
            )
            self._refresh_youtube_music_screen_later()
            return

        # If another YouTube Music background task is already running (typically
        # the startup _verify_youtube_music_connection account-name fetch),
        # don't drop the auto-load: queue it so the library refresh fires as
        # soon as the running task finishes.
        if self._is_youtube_music_operation_in_progress():
            self._queue_youtube_music_post_operation_callback(
                self._auto_load_youtube_music_library_if_needed
            )
            return

        self.on_refresh_youtube_music_library(None, announce=False)

    def _continue_youtube_music_startup_after_dependency_setup(self):
        service = self._get_youtube_music_service()
        if not service.has_saved_browser_auth():
            return False

        self._prewarm_youtube_music_client()
        if getattr(self, "_restored_youtube_music_states_pending_refresh", None):
            if self._refresh_pending_restored_youtube_music_tabs():
                return True

        self._auto_load_youtube_music_library_if_needed()
        return True

    def _on_youtube_music_connect_button(self):
        self.on_connect_youtube_music(None)

    def _on_youtube_music_disconnect_button(self):
        self.on_disconnect_youtube_music(None)

    def _on_youtube_music_refresh_button(self):
        self.on_refresh_youtube_music_library(None, announce=True)

    def _open_youtube_music_link(self, link):
        """Abre o link de playlist, mix ou vídeo colado no campo de busca."""
        link = str(link or "").strip()
        playlist_id = extract_playlist_id_from_text(link)
        if playlist_id:
            playlist = self._playlist_summary_by_id(playlist_id)
            fallback_title = playlist.title if playlist is not None else f"Playlist {playlist_id}"
            return self._load_youtube_music_playlist_by_id(playlist_id, fallback_title=fallback_title)

        video_id = extract_video_id_from_text(link)
        if video_id:
            self._open_youtube_music_manual_video(link, video_id)
            return True

        wx.MessageBox(
            _("Informe um link válido de playlist, mix ou vídeo do YouTube Music/YouTube."),
            "KeyTube",
            wx.OK | wx.ICON_INFORMATION,
            self,
        )
        return False

    def _open_youtube_music_manual_video(self, video_url, video_id):
        title = _("Vídeo do YouTube ({id})").format(id=video_id)
        self._open_prepared_media_playlist(
            [video_url],
            title,
            browser_item_labels=[title],
            source_path=video_url,
            announce_message=_("Vídeo do YouTube aberto: {title}.").format(title=title),
        )

    def _open_keytube_on_startup_if_enabled(self):
        if not getattr(self.settings, "open_keytube_on_startup", False):
            return
        if not self._youtube_music_integration_enabled():
            return
        if getattr(self, "_youtube_music_dependency_update_in_progress", False):
            # A atualização automática dos recursos roda na abertura, no primeiro
            # uso de cada dia com conta salva, e a central recusa abrir enquanto
            # ela dura. Esperar o fim dela, em vez de desistir.
            self._open_keytube_after_dependency_update = True
            return
        wx.CallAfter(self.on_open_youtube_music, None)

    def _open_keytube_after_dependency_update_if_pending(self):
        if not getattr(self, "_open_keytube_after_dependency_update", False):
            return
        if getattr(self, "_youtube_music_dependency_update_in_progress", False):
            return
        self._open_keytube_after_dependency_update = False
        # Se a pessoa já abriu o KeyTube enquanto esperava, não tira o foco dela de novo.
        if self._get_youtube_music_panel() is not None:
            return
        wx.CallAfter(self.on_open_youtube_music, None)

    def _initialize_youtube_music_startup_state(self):
        # Avoid an eager network round trip on startup just to fetch the
        # account name. The account is validated lazily when the user opens
        # the YouTube Music tab (the library refresh already authenticates
        # and updates the displayed account name). Restored YouTube Music
        # playlist tabs that need their item labels refreshed are still
        # handled here, since their refresh cannot wait for user action.
        self._cleanup_leftover_browser_login_profiles()
        self._refresh_youtube_music_menu_state()
        self._schedule_youtube_notification_check(first=True)
        if (
            bool(getattr(self.settings, "youtube_music_manage_dependencies", False))
            and bool(getattr(self.settings, "youtube_music_use_youtubejs", True))
        ):
            from player.youtube_music.youtubejs_runtime import youtubejs_dependencies_available

            if not youtubejs_dependencies_available():
                if self._start_youtube_music_dependency_update(
                    force_update=False,
                    manual=False,
                    announce_start=True,
                ):
                    return
        if not _youtube_music_has_saved_auth():
            return
        service = self._get_youtube_music_service()

        # If a dependency auto-update is due, kick it off now (in its own
        # background thread, no operation lock). It must run BEFORE the
        # pre-warm, otherwise pre-warm would import ytmusicapi and keep the
        # package loaded while an update is trying to refresh its files on
        # Windows. When a dep update kicks off, the pre-warm is deferred and
        # will run from the dep update's on_success.
        dep_update_started = self._maybe_auto_update_youtube_music_dependencies()
        if dep_update_started:
            return

        self._continue_youtube_music_startup_after_dependency_setup()

    def _cleanup_leftover_browser_login_profiles(self):
        # An interrupted sign-in through KeyTune's browser may have left a temporary
        # browser profile holding a Google session; remove it off the UI thread.
        from player.youtube_music.browser_login import cleanup_leftover_login_profiles

        def cleanup():
            try:
                cleanup_leftover_login_profiles()
            except Exception:
                pass

        threading.Thread(target=cleanup, daemon=True, name="ytmusic-login-cleanup").start()

    def _prewarm_youtube_music_client(self):
        if getattr(self, "_youtube_music_client_prewarm_started", False):
            return
        self._youtube_music_client_prewarm_started = True
        service = self._get_youtube_music_service()

        def warm():
            try:
                client = service.get_client()
                # Touching base_headers forces the visitor-id round trip
                # that ytmusicapi otherwise defers until the first real call.
                _ = getattr(client, "base_headers", None)
            except Exception:
                pass

        threading.Thread(target=warm, daemon=True, name="ytmusic-prewarm").start()

    def _verify_youtube_music_connection(self):
        service = self._get_youtube_music_service()
        if not service.has_saved_browser_auth():
            self._refresh_youtube_music_menu_state()
            return

        def worker():
            return service.get_connected_account_name()

        def on_success(account_name):
            self._set_youtube_music_account_name(account_name)
            if account_name:
                self._youtube_music_library_status_message = _("Conta conectada: {name}.").format(name=account_name)
            self._refresh_youtube_music_menu_state()
            if account_name:
                self._announce(_("YouTube reconectado: {name}.").format(name=account_name), ANNOUNCE_CONFIRMATIONS)
                if hasattr(self, "_set_status_message"):
                    self._set_status_message(_("YouTube conectado como {name}.").format(name=account_name))
            self._refresh_pending_restored_youtube_music_tabs()

        def on_error(_error):
            self._handle_youtube_music_auth_validation_failure(service, _error, announce=False)

        self._run_youtube_music_background_task(worker, on_success, on_error=on_error)

    def on_open_youtube_music_playlist(self, _event):
        self.on_open_youtube_music(None)
        if self._get_youtube_music_service().has_saved_browser_auth():
            self.on_refresh_youtube_music_library(None, announce=False)

    def _load_youtube_music_playlist(self, selected_playlist):
        self._load_youtube_music_playlist_by_id(
            selected_playlist.playlist_id,
            fallback_title=selected_playlist.title,
            require_auth=True,
        )

    def _load_youtube_music_playlist_by_id(self, playlist_id, *, fallback_title="", require_auth=False):
        service = self._get_youtube_music_service()
        normalized_playlist_id = str(playlist_id or "").strip()
        if not normalized_playlist_id:
            return False

        display_title = str(fallback_title or normalized_playlist_id).strip() or normalized_playlist_id
        self._announce(
            _("Carregando playlist do YouTube Music: {title}.").format(title=display_title),
            ANNOUNCE_PROGRESS,
        )

        def worker():
            return service.get_playlist_content(
                normalized_playlist_id,
                fallback_title=display_title,
                require_auth=require_auth,
            )

        def on_success(playlist_content):
            self._refresh_youtube_music_menu_state()
            if not playlist_content.item_urls:
                wx.MessageBox(
                    _("A playlist selecionada não tem faixas reproduzíveis no momento."),
                    "YouTube Music",
                    wx.OK | wx.ICON_INFORMATION,
                    self,
                )
                return

            self._open_prepared_media_playlist(
                playlist_content.item_urls,
                playlist_content.title,
                browser_item_labels=playlist_content.item_labels,
                source_path=service.build_playlist_source(normalized_playlist_id),
                announce_message=ngettext(
                    "Playlist do YouTube Music carregada: {title}. {count} item.",
                    "Playlist do YouTube Music carregada: {title}. {count} itens.",
                    len(playlist_content.item_urls),
                ).format(title=playlist_content.title, count=len(playlist_content.item_urls)),
            )

        def on_error(exc):
            service.clear_client_cache()
            self._refresh_youtube_music_menu_state()
            wx.MessageBox(
                _("Não foi possível carregar a playlist do YouTube Music.") + "\n\n" + _("Detalhes: {detail}").format(detail=self._format_youtube_music_error_detail(exc)),
                "YouTube Music",
                wx.OK | wx.ICON_ERROR,
                self,
            )

        return self._run_youtube_music_background_task(worker, on_success, on_error=on_error)
