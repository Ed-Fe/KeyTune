"""A aba de podcasts: abrir, achar o painel e mantê-lo em dia."""

import wx

from player.podcasts.folders import FOLDER_SHOW
from player.podcasts.models import PODCASTS_SCREEN_ID, format_duration
from player.podcasts.service import PodcastService
from player.podcasts.store import PodcastLibraryStore
from player.radio.region import default_radio_region
from player.youtube_music.content_locale import CONTENT_REGIONS

from ...i18n import _
from ...playlists import ScreenTabState
from .navigation import podcast_view_summary

PODCAST_COUNTRY_LABELS = dict(CONTENT_REGIONS)

SEARCH_SCOPE_SHOWS = "shows"
SEARCH_SCOPE_EPISODES = "episodes"


def _podcasts_tab_panel_class():
    from player.podcasts.panel import PodcastsTabPanel

    return PodcastsTabPanel


class PodcastLifecycleMixin:
    def _get_podcast_service(self):
        service = getattr(self, "_podcast_service", None)
        if service is None:
            service = PodcastService(PodcastLibraryStore(self._smart_library))
            self._podcast_service = service
        return service

    def _podcast_region(self):
        """O país escolhido para podcasts ou o das rádios online."""
        country_code = getattr(getattr(self, "settings", None), "podcast_country_code", "")
        if country_code in PODCAST_COUNTRY_LABELS:
            return country_code, PODCAST_COUNTRY_LABELS[country_code]
        radio_region = getattr(self, "_radio_region", None)
        if callable(radio_region):
            return radio_region()
        region = getattr(self, "_podcast_default_region", None)
        if region is None:
            region = default_radio_region()
            self._podcast_default_region = region
        return region

    def _handle_podcast_preferences_change(self, previous_region):
        if self._podcast_region() == previous_region or not getattr(self, "_podcast_view_stack", None):
            return
        self._cancel_podcast_task()
        self._podcast_view_stack = [self._podcast_home_view()]
        self._podcast_pending_results_focus = False
        self._podcast_pending_result_selection = ""
        self._refresh_podcasts_screen()

    def _podcast_search_scopes(self):
        return [
            (SEARCH_SCOPE_SHOWS, _("Podcasts")),
            (SEARCH_SCOPE_EPISODES, _("Episódios")),
        ]

    def _create_podcasts_page(self, parent):
        return _podcasts_tab_panel_class()(
            parent,
            search_scope_labels=[label for _scope, label in self._podcast_search_scopes()],
            on_search=self.on_search_podcasts,
            on_activate=self._activate_selected_podcast_episodes,
            on_browse=self.on_browse_podcast_result,
            on_back=self.on_podcast_results_back,
            on_load_more=self.on_load_more_podcast_results,
            on_toggle_subscription=self._toggle_selected_podcast_subscription,
            on_copy_address=self._copy_selected_podcast_address,
            on_refresh=self.on_refresh_podcast_results,
            on_show_actions_menu=self._show_podcast_actions_menu,
            on_import_opml=self._import_podcast_opml,
            on_export_opml=self._export_podcast_opml,
        )

    def _get_podcasts_panel(self):
        if not hasattr(self, "playlists") or not hasattr(self, "notebook"):
            return None

        for index, state in enumerate(self.playlists):
            if isinstance(state, ScreenTabState) and state.screen_id == PODCASTS_SCREEN_ID:
                page = self.notebook.GetPage(index)
                if isinstance(page, _podcasts_tab_panel_class()):
                    return page

        return None

    def _podcast_position_text(self, position_ms):
        formatter = getattr(self, "_format_time_ms", None)
        if callable(formatter):
            return formatter(position_ms)
        return format_duration(position_ms)

    def _podcast_result_labels(self, view):
        """O texto de cada linha: o item e o que a biblioteca sabe dele (assinado, onde parou, ouvido)."""
        service = self._get_podcast_service()
        results = list(view.results)
        episodes = [result for result in results if getattr(result, "result_type", "") == "episode"]
        records = service.records(episodes) if episodes else {}
        subscribed_keys = (
            service.subscription_keys()
            if any(getattr(result, "result_type", "") == "show" for result in results)
            else set()
        )
        # Dentro de um podcast o nome dele seria repetido em cada episódio.
        with_podcast = view.kind != FOLDER_SHOW

        labels = []
        for result in results:
            result_type = getattr(result, "result_type", "")
            if result_type == "episode":
                label = result.describe(with_podcast=with_podcast)
                record = records.get(result.key)
                if record is not None and record.resume_position_ms > 0:
                    label = _("{item} — parou em {position}").format(
                        item=label,
                        position=self._podcast_position_text(record.resume_position_ms),
                    )
                elif record is not None and record.last_played_epoch > 0:
                    label = _("{item} — já ouvido").format(item=label)
                labels.append(label)
            elif result_type == "show" and result.key in subscribed_keys:
                labels.append(_("{item} — assinado").format(item=result.choice_label))
            else:
                labels.append(result.choice_label)
        return labels

    def _refresh_podcasts_screen(self):
        panel = self._get_podcasts_panel()
        if panel is None:
            return

        view = self._podcast_current_view()
        loading = bool(getattr(self, "_podcast_loading", False))
        selected_id = getattr(self, "_podcast_pending_result_selection", "")
        self._podcast_pending_result_selection = ""
        panel.update_view(
            results=view.results,
            labels=self._podcast_result_labels(view),
            summary=_("Carregando…") if loading else podcast_view_summary(view),
            has_more=view.has_more,
            can_go_back=len(self._podcast_views()) > 1,
            loading=loading,
            selected_id=selected_id,
        )
        if getattr(self, "_podcast_pending_results_focus", False):
            self._podcast_pending_results_focus = False
            panel.focus_results()

    def _on_podcasts_screen_activated(self):
        # As assinaturas e o que está pela metade mudam também fora da aba (tocando na playlist).
        self._sync_podcast_local_views()
        self._refresh_podcasts_screen()

    def _on_podcasts_screen_closed(self):
        self._remember_podcasts_place()
        # O que ainda estiver sendo buscado não tem mais onde aparecer.
        self._cancel_podcast_task()

    def _remember_podcasts_place(self):
        """Guarda o item selecionado e se o foco estava na lista, para a aba reabrir ali."""
        panel = self._get_podcasts_panel()
        if panel is None:
            return
        selected_ids = panel.get_selected_result_ids()
        if selected_ids:
            self._podcast_current_view().selected_id = selected_ids[0]
        self._podcast_resume_in_results = bool(selected_ids) and panel.results_have_focus()

    def _prepare_podcasts_reopen(self):
        """A aba vai ser criada de novo: seleciona o item de antes e diz se o foco volta à lista."""
        resume_in_results = bool(getattr(self, "_podcast_resume_in_results", False))
        self._podcast_resume_in_results = False
        selected_id = self._podcast_current_view().selected_id
        if selected_id:
            self._podcast_pending_result_selection = selected_id
        return resume_in_results and bool(selected_id)

    def _focus_podcast_results_after_reopen(self):
        panel = self._get_podcasts_panel()
        if panel is not None and panel.IsShownOnScreen():
            panel.focus_results()

    def on_open_podcasts(self, _event=None):
        self._sync_podcast_local_views()
        # Como nas rádios e no KeyTube: com Esc a aba fecha e, ao reabrir, a lista
        # volta no mesmo item; se o foco estava nela, ele volta para lá.
        resume_in_results = self._get_podcasts_panel() is None and self._prepare_podcasts_reopen()
        self._open_screen_tab(
            PODCASTS_SCREEN_ID,
            _("Podcasts"),
            self._create_podcasts_page,
            select=True,
            activation_message=_("Podcasts. Navegue pela lista, busque um podcast ou cole o endereço de um feed."),
            on_activate=self._on_podcasts_screen_activated,
            on_close=self._on_podcasts_screen_closed,
        )
        if resume_in_results:
            # Depois do wx, que ao mostrar a aba nova dá o foco ao primeiro campo.
            wx.CallAfter(self._focus_podcast_results_after_reopen)
