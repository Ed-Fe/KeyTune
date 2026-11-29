"""O que se faz com os podcasts e os episódios da lista: tocar, assinar, baixar e ver detalhes."""

import wx

from player.download.plan import safe_folder_name
from player.podcasts.folders import FOLDER_SHOW
from player.podcasts.media import is_podcast_media
from player.podcasts.models import format_date, format_duration

from ...i18n import _, ngettext
from ...links import open_link
from ...playlists import PlaylistState
from ...announcements import ANNOUNCE_CONFIRMATIONS, ANNOUNCE_ERRORS, ANNOUNCE_NAVIGATION


def _size_text(size_bytes):
    if size_bytes <= 0:
        return ""
    return _("{size} MB").format(size=f"{size_bytes / (1024 * 1024):.1f}".replace(".", ","))


class PodcastActionsMixin:
    def _selected_podcast_results(self):
        panel = self._get_podcasts_panel()
        return panel.get_selected_results() if panel is not None else []

    def _selected_podcast_result(self):
        selected_results = self._selected_podcast_results()
        return selected_results[0] if len(selected_results) == 1 else None

    def _selected_podcast_episodes(self):
        return [
            result
            for result in self._selected_podcast_results()
            if getattr(result, "result_type", "") == "episode"
        ]

    def _selected_podcast_shows(self):
        return [
            result
            for result in self._selected_podcast_results()
            if getattr(result, "result_type", "") == "show"
        ]

    def _podcast_show_in_focus(self):
        """O podcast de que se fala agora: o selecionado, o do episódio selecionado ou o aberto."""
        result = self._selected_podcast_result()
        service = self._get_podcast_service()
        if getattr(result, "result_type", "") == "show":
            return service.known_show(result)
        if getattr(result, "result_type", "") == "episode":
            return service.show_for_episode(result)
        view = self._podcast_current_view()
        if view.kind == FOLDER_SHOW and view.show is not None and not self._selected_podcast_results():
            return view.show
        return None

    def _podcast_playlist_target(self):
        candidates = [
            self._get_playlist_state(self._get_current_tab_index()),
            self._get_active_playlist_state(),
        ]
        for candidate in candidates:
            if isinstance(candidate, PlaylistState) and not candidate.is_folder_tab and not candidate.is_loading:
                return candidate

        return self._get_playlist_state(self._create_empty_playlist_tab(select=False))

    def _activate_selected_podcast_episodes(self, play=True):
        episodes = self._selected_podcast_episodes()
        if not episodes:
            self._announce(_("Selecione ao menos um episódio."), ANNOUNCE_ERRORS)
            return False
        return self._play_podcast_episodes(episodes, play=play)

    def _play_podcast_episodes(self, episodes, *, play):
        """Põe *episodes* na playlist atual; com *play*, toca o primeiro deles.

        O episódio retoma de onde parou: a posição fica na biblioteca, como a de
        qualquer mídia longa.
        """
        target_state = self._podcast_playlist_target()
        if not isinstance(target_state, PlaylistState):
            self._announce(_("Não foi possível localizar uma playlist de destino no player."), ANNOUNCE_ERRORS)
            return False

        # Antes de entrarem na playlist, para ela já mostrar o nome do episódio e do podcast.
        service = self._get_podcast_service()
        for episode in episodes:
            service.remember_episode(episode)

        added_count, play_item = self._append_prepared_items_to_playlist(
            [episode.media_path for episode in episodes],
            target_state,
            browser_item_labels=[episode.playlist_label for episode in episodes],
        )
        if not play_item:
            return False

        target_state.sync_playback_order()
        target_index = self._resolve_playlist_state_index(target_state)

        if play and target_index != wx.NOT_FOUND:
            play_index = target_state.index_of_item(play_item)
            if play_index is not None:
                target_state.select_index(play_index)
                self._play_media(
                    index=target_index,
                    announce_message=_("Tocando {name}.").format(name=episodes[0].title),
                )
        elif added_count:
            self._announce(
                ngettext(
                    "{count} episódio adicionado a {title}, sem tocar.",
                    "{count} episódios adicionados a {title}, sem tocar.",
                    added_count,
                ).format(count=added_count, title=target_state.title),
                ANNOUNCE_CONFIRMATIONS,
            )
        else:
            self._announce(
                _("Os episódios selecionados já estavam em {title}.").format(title=target_state.title),
                ANNOUNCE_ERRORS,
            )

        self._refresh_playlist_browser()
        self._update_title()
        return True

    def _toggle_podcast_subscription(self, show):
        service = self._get_podcast_service()
        subscribed = service.toggle_subscription(show)
        if subscribed is None:
            self._announce_smart_library_unavailable()
            return None
        self._sync_podcast_local_views()
        self._refresh_podcasts_screen()
        if subscribed:
            self._announce(_("Assinatura de {name} feita.").format(name=show.title), ANNOUNCE_CONFIRMATIONS)
        else:
            self._announce(_("Assinatura de {name} cancelada.").format(name=show.title), ANNOUNCE_CONFIRMATIONS)
        return subscribed

    def _toggle_selected_podcast_subscription(self):
        show = self._podcast_show_in_focus()
        if show is None:
            self._announce(_("Selecione um podcast ou um episódio para assinar."), ANNOUNCE_ERRORS)
            return False
        self._toggle_podcast_subscription(show)
        return True

    def _copy_selected_podcast_address(self):
        result = self._selected_podcast_result()
        result_type = getattr(result, "result_type", "")
        if result_type == "show":
            address, message = result.feed_url, _("Endereço do feed copiado.")
        elif result_type == "episode":
            address, message = result.enclosure_url, _("Endereço do episódio copiado.")
        else:
            self._announce(_("Selecione um podcast ou um episódio para copiar o endereço."), ANNOUNCE_ERRORS)
            return False
        if not self._copy_text_to_clipboard(address):
            self._announce(_("Não foi possível copiar para a área de transferência."), ANNOUNCE_ERRORS)
            return False
        self._announce(message, ANNOUNCE_CONFIRMATIONS)
        return True

    def _open_podcast_link(self, address, name):
        # O endereço vem do feed ou do diretório: só um site http(s) vai para o navegador.
        if not open_link(address):
            self._announce(_("Não foi possível abrir esta página."), ANNOUNCE_ERRORS)
            return False
        self._announce(_("Abrindo a página de {name} no navegador.").format(name=name), ANNOUNCE_NAVIGATION)
        return True

    def _show_podcast_details(self, show):
        show = self._get_podcast_service().known_show(show)
        lines = [_("Nome: {value}").format(value=show.title)]
        for template, value in (
            (_("Autor: {value}"), show.author),
            (_("Gênero: {value}"), show.genre),
            (_("Episódios: {value}"), show.episode_count or ""),
            (_("Site: {value}"), show.website),
            (_("Feed: {value}"), show.feed_url),
        ):
            if value:
                lines.append(template.format(value=value))
        if self._get_podcast_service().is_subscribed(show):
            lines.append(_("Você assina este podcast."))
        if show.description:
            lines.extend(["", show.description])

        actions = []
        if show.website:
            actions.append((_("Abrir o &site"), lambda: self._open_podcast_link(show.website, show.title)))
        self._show_reading_dialog(
            title=_("Detalhes de {title}").format(title=show.title),
            text="\n".join(lines),
            label=_("Detalhes"),
            actions=actions,
        )

    def _show_podcast_episode_details(self, episode):
        lines = [_("Episódio: {value}").format(value=episode.title)]
        for template, value in (
            (_("Podcast: {value}"), episode.podcast_title),
            (_("Publicado em: {value}"), format_date(episode.published_epoch)),
            (_("Duração: {value}"), format_duration(episode.duration_ms)),
            (_("Tipo: {value}"), _("áudio") if episode.is_audio else _("vídeo")),
            (_("Tamanho: {value}"), _size_text(episode.size_bytes)),
            (_("Página do episódio: {value}"), episode.link),
            (_("Arquivo: {value}"), episode.enclosure_url),
        ):
            if value:
                lines.append(template.format(value=value))
        if episode.description:
            lines.extend(["", episode.description])

        actions = []
        if episode.link:
            actions.append((_("Abrir a &página do episódio"), lambda: self._open_podcast_link(episode.link, episode.title)))
        self._show_reading_dialog(
            title=_("Detalhes de {title}").format(title=episode.title),
            text="\n".join(lines),
            label=_("Detalhes"),
            actions=actions,
        )

    def _show_selected_podcast_details(self):
        result = self._selected_podcast_result()
        result_type = getattr(result, "result_type", "")
        if result_type == "episode":
            self._show_podcast_episode_details(result)
            return True
        show = self._podcast_show_in_focus()
        if show is None:
            self._announce(_("Selecione um podcast ou um episódio para ver os detalhes."), ANNOUNCE_ERRORS)
            return False
        self._show_podcast_details(show)
        return True

    def _forget_selected_podcast_positions(self):
        """Faz os episódios selecionados recomeçarem do início."""
        episodes = self._selected_podcast_episodes()
        if not episodes:
            self._announce(_("Selecione ao menos um episódio."), ANNOUNCE_ERRORS)
            return False
        for episode in episodes:
            self._forget_resume_position(episode.media_path)

        def refresh():
            self._sync_podcast_local_views()
            self._refresh_podcasts_screen()

        # As posições são apagadas na fila da biblioteca: a lista só é relida
        # depois disso, senão ainda mostraria "parou em" logo após a confirmação.
        library = self._smart_library() if callable(getattr(self, "_smart_library", None)) else None
        schedule = getattr(library, "call_after_pending_writes", None)
        if not callable(schedule) or not schedule(refresh):
            refresh()
        self._announce(
            ngettext(
                "{count} episódio vai recomeçar do início.",
                "{count} episódios vão recomeçar do início.",
                len(episodes),
            ).format(count=len(episodes)),
            ANNOUNCE_CONFIRMATIONS,
        )
        return True

    def download_selected_podcast_episodes(self):
        """Ctrl+Shift+B na lista: baixa os episódios selecionados, cada um na pasta do podcast."""
        episodes = self._selected_podcast_episodes()
        if not episodes:
            self._announce(_("Selecione ao menos um episódio para baixar."), ANNOUNCE_ERRORS)
            return False
        self.download_media_entries(
            [
                (episode.media_path, episode.title, safe_folder_name(episode.podcast_title, _("Podcasts")))
                for episode in episodes
            ]
        )
        return True

    def _current_podcast_episode(self):
        """O episódio que está na playlist ativa agora, ou ``None``."""
        state = self._get_active_playlist_state()
        media_path = getattr(state, "current_media_path", None)
        if not media_path or not is_podcast_media(media_path):
            return None
        return self._get_podcast_service().episode_for_media_path(media_path, self._media_label(media_path))

    def _open_current_podcast(self):
        """Abre na aba o podcast do episódio que está tocando."""
        episode = self._current_podcast_episode()
        show = self._get_podcast_service().show_for_episode(episode) if episode is not None else None
        if show is None:
            self._announce(_("Nenhum episódio de podcast tocando agora."), ANNOUNCE_ERRORS)
            return False
        self.on_open_podcasts()
        return self.on_browse_podcast_result(show)

    def _show_podcast_actions_menu(self, anchor_window=None):
        episodes = self._selected_podcast_episodes()
        single_result = self._selected_podcast_result()
        single_episode = single_result if getattr(single_result, "result_type", "") == "episode" else None
        focus_show = self._podcast_show_in_focus()
        can_go_back = len(self._podcast_views()) > 1
        service = self._get_podcast_service()

        menu = wx.Menu()

        def append(label, handler, enabled=True):
            menu_item = menu.Append(wx.ID_ANY, label)
            menu_item.Enable(bool(enabled))
            menu.Bind(wx.EVT_MENU, lambda _event: handler(), id=menu_item.GetId())

        append(_("Tocar (Enter)"), lambda: self._activate_selected_podcast_episodes(play=True), episodes)
        append(
            _("Adicionar sem tocar (Shift+Enter)"),
            lambda: self._activate_selected_podcast_episodes(play=False),
            episodes,
        )
        append(
            _("Ver conteúdo (Seta para a direita)"),
            self.on_browse_podcast_result,
            single_result is not None and getattr(single_result, "can_browse", False),
        )
        append(_("Voltar à lista anterior (Backspace)"), self.on_podcast_results_back, can_go_back)
        append(_("Atualizar a lista (F5)"), self.on_refresh_podcast_results, True)
        menu.AppendSeparator()

        if focus_show is not None and service.is_subscribed(focus_show):
            subscription_label = _("Cancelar a assinatura de {name} (Ctrl+D)")
        else:
            subscription_label = _("Assinar {name} (Ctrl+D)")
        append(
            subscription_label.format(name=getattr(focus_show, "title", "") or _("podcast")).replace("&", "&&"),
            self._toggle_selected_podcast_subscription,
            focus_show,
        )
        append(
            _("Ver detalhes"),
            self._show_selected_podcast_details,
            single_episode is not None or focus_show is not None,
        )
        append(
            _("Copiar o endereço (Ctrl+C)"),
            self._copy_selected_podcast_address,
            getattr(single_result, "result_type", "") in ("show", "episode"),
        )
        append(_("Baixar os episódios selecionados (Ctrl+Shift+B)"), self.download_selected_podcast_episodes, episodes)
        append(_("Recomeçar do início os episódios selecionados"), self._forget_selected_podcast_positions, episodes)
        menu.AppendSeparator()

        append(_("Importar assinaturas (OPML)..."), self._import_podcast_opml, True)
        append(_("Exportar assinaturas (OPML)..."), self._export_podcast_opml, True)
        append(
            _("Abrir o podcast do episódio que está tocando"),
            self._open_current_podcast,
            self._current_podcast_episode() is not None,
        )

        popup_parent = anchor_window or self._get_podcasts_panel() or self
        try:
            popup_parent.PopupMenu(menu)
        finally:
            menu.Destroy()
        return True
