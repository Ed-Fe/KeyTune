"""Navegação da lista da aba de podcasts.

Como na aba de rádios, a lista é uma pilha de visões: o início fica embaixo e a
busca, cada pasta e cada podcast aberto entram por cima. Voltar desempilha e
chegar ao fim da lista traz a página seguinte.
"""

import threading
from dataclasses import dataclass, field

import wx

from player.podcasts.feeds import PodcastFeedError
from player.podcasts.folders import (
    FOLDER_COUNTRY,
    FOLDER_IN_PROGRESS,
    FOLDER_NEW_EPISODES,
    FOLDER_RECENTS,
    FOLDER_SHOW,
    FOLDER_SUBSCRIPTIONS,
    home_folder_items,
    open_podcast_folder,
    show_folder_content,
)
from player.podcasts.models import PODCAST_RESULTS_PAGE_SIZE

from ... import interface_sounds
from ...i18n import _, ngettext
from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_NAVIGATION, ANNOUNCE_PROGRESS


VIEW_KIND_HOME = "home"


@dataclass
class PodcastResultsView:
    title: str
    # ``fetch_page(start, count)`` devolve um PodcastResultPage; roda fora da thread da interface.
    fetch_page: object = None
    results: list = field(default_factory=list)
    has_more: bool = False
    next_start: int = 0
    selected_id: str = ""
    # Resumo pronto, para a lista que não se descreve pela contagem (o início).
    summary: str = ""
    # ``VIEW_KIND_HOME`` ou um dos ``FOLDER_*``; vazio na busca.
    kind: str = ""
    # O podcast aberto, na lista de episódios de um.
    show: object = None
    country_code: str = ""


def podcast_view_summary(view, *, with_hint=True):
    if view.summary:
        return view.summary

    result_count = len(view.results)
    if result_count == 0:
        return _("{title}: nenhum item.").format(title=view.title)

    summary = ngettext(
        "{title}: {count} item.",
        "{title}: {count} itens.",
        result_count,
    ).format(title=view.title, count=result_count)
    if with_hint and view.has_more:
        summary = summary + " " + _("Desça até o fim da lista para carregar mais.")
    return summary


class PodcastNavigationMixin:
    def _podcast_home_view(self):
        return PodcastResultsView(
            title=_("Início"),
            kind=VIEW_KIND_HOME,
            results=home_folder_items(self._get_podcast_service(), self._podcast_region()),
            summary=_("Início dos podcasts: escolha uma lista, busque um podcast ou cole o endereço de um feed."),
        )

    def _podcast_views(self):
        views = getattr(self, "_podcast_view_stack", None)
        if not views:
            views = [self._podcast_home_view()]
            self._podcast_view_stack = views
        return views

    def _podcast_current_view(self):
        return self._podcast_views()[-1]

    def _sync_podcast_local_views(self):
        """As assinaturas ou os episódios ouvidos mudaram: o início e as listas deles acompanham."""
        service = self._get_podcast_service()
        for view in self._podcast_views():
            if view.kind == VIEW_KIND_HOME:
                view.results = home_folder_items(service, self._podcast_region())
            elif view.kind == FOLDER_SUBSCRIPTIONS:
                view.results = service.subscriptions()
            elif view.kind == FOLDER_IN_PROGRESS:
                view.results = service.in_progress()
            elif view.kind == FOLDER_RECENTS:
                view.results = service.recents()

    def _run_podcast_task(self, worker, on_success, on_error):
        """Roda *worker* fora da thread da interface; só o pedido mais recente é entregue."""
        task_id = int(getattr(self, "_podcast_task_sequence", 0)) + 1
        self._podcast_task_sequence = task_id
        self._podcast_loading = True
        self._refresh_podcasts_screen()

        def finish(result, error):
            if task_id != getattr(self, "_podcast_task_sequence", 0):
                return
            self._podcast_loading = False
            self._refresh_podcasts_screen()
            if error is not None:
                on_error(error)
            else:
                on_success(result)

        def runner():
            try:
                result = worker()
            except Exception as exc:
                wx.CallAfter(finish, None, exc)
                return
            wx.CallAfter(finish, result, None)

        threading.Thread(target=runner, daemon=True, name="podcasts").start()

    def _cancel_podcast_task(self):
        self._podcast_task_sequence = int(getattr(self, "_podcast_task_sequence", 0)) + 1
        self._podcast_loading = False

    def _show_podcast_error(self, message, error):
        if isinstance(error, PodcastFeedError):
            message = message + "\n\n" + _("O endereço não trouxe um feed de podcast que o KeyTune consiga ler.")
        detail = str(error or "").strip()
        if detail:
            message = message + "\n\n" + _("Detalhes: {detail}").format(detail=detail)
        wx.MessageBox(message, _("Podcasts"), wx.OK | wx.ICON_ERROR, self)

    def _after_podcast_show_loaded(self, view):
        """O feed chegou: o podcast ganha o nome e os dados que o feed traz."""
        if view.kind != FOLDER_SHOW or view.show is None:
            return
        service = self._get_podcast_service()
        view.show = service.known_show(view.show)
        view.title = view.show.title
        if service.is_subscribed(view.show):
            # A assinatura acompanha o feed: nome, descrição e site novos.
            service.refresh_subscription(view.show)

    def _load_podcast_view(self, view, *, mode, error_message, focus_results=False):
        """Carrega a primeira página de *view* e a mostra.

        *mode*: ``"reset"`` recomeça a navegação a partir do início (nova busca),
        ``"push"`` abre por cima da lista atual e ``"replace"`` troca a lista atual
        pela mesma lista carregada de novo (F5).
        """
        if view.fetch_page is None:
            self._install_podcast_view(view, mode, focus_results=focus_results)
            return

        def worker():
            return view.fetch_page(0, PODCAST_RESULTS_PAGE_SIZE)

        def on_success(page):
            view.results = list(page.results)
            view.has_more = bool(page.has_more and page.results)
            view.next_start = PODCAST_RESULTS_PAGE_SIZE
            self._after_podcast_show_loaded(view)
            self._install_podcast_view(view, mode, focus_results=focus_results)

        self._run_podcast_task(worker, on_success, lambda error: self._show_podcast_error(error_message, error))

    def _install_podcast_view(self, view, mode, *, focus_results=False, announce=True):
        views = self._podcast_views()
        if mode == "push":
            views[-1].selected_id = self._podcast_selected_result_id()
            views.append(view)
            interface_sounds.play_for(self, interface_sounds.SOUND_OPEN)
        elif mode == "replace":
            view.selected_id = self._podcast_selected_result_id() or views[-1].selected_id
            views[-1] = view
            self._show_podcast_view(announce=True, selected_id=view.selected_id)
            return
        else:
            views[:] = [views[0], view]
            # Depois de pesquisar, o foco vai do campo de busca para a lista.
            focus_results = True
        self._podcast_pending_results_focus = bool(focus_results and view.results)
        self._show_podcast_view(announce=announce)

    def _podcast_selected_result_id(self):
        panel = self._get_podcasts_panel()
        if panel is None:
            return ""
        selected_ids = panel.get_selected_result_ids()
        return selected_ids[0] if selected_ids else ""

    def _show_podcast_view(self, *, announce, selected_id=""):
        if selected_id:
            self._podcast_pending_result_selection = selected_id
        self._refresh_podcasts_screen()
        if announce:
            self._announce(podcast_view_summary(self._podcast_current_view(), with_hint=False), ANNOUNCE_NAVIGATION)

    def _podcast_view_from_content(self, content):
        view = PodcastResultsView(
            title=content.title,
            fetch_page=content.fetch_page,
            kind=content.kind,
            show=content.show,
            country_code=content.country_code,
        )
        if content.fetch_page is None:
            view.results = list(content.results or [])
        return view

    def on_browse_podcast_result(self, result=None):
        """Abre a pasta ou o podcast selecionado para ver o que há dentro."""
        if getattr(self, "_podcast_loading", False):
            return False
        if result is None:
            result = self._selected_podcast_result()
        content = (
            open_podcast_folder(result, self._get_podcast_service(), self._podcast_region())
            if result is not None and getattr(result, "can_browse", False)
            else None
        )
        if content is None:
            self._announce(_("Este item não tem conteúdo para abrir."), ANNOUNCE_ERRORS)
            return False

        view = self._podcast_view_from_content(content)
        if view.fetch_page is not None:
            self._announce(_("Abrindo {title}.").format(title=view.title), ANNOUNCE_NAVIGATION)
        if view.kind == FOLDER_COUNTRY:
            self._podcast_loading = True
            self._install_podcast_view(view, "push", announce=False)
        self._load_podcast_view(
            view,
            mode="replace" if view.kind == FOLDER_COUNTRY else "push",
            error_message=_("Não foi possível abrir esta lista de podcasts agora."),
        )
        return True

    def on_podcast_results_back(self):
        views = self._podcast_views()
        if len(views) <= 1:
            self._announce(_("Não há lista anterior para voltar."), ANNOUNCE_ERRORS)
            return False

        self._cancel_podcast_task()
        views.pop()
        interface_sounds.play_for(self, interface_sounds.SOUND_BACK)
        # O que se ouviu dentro da pasta pode ter mudado o início (continuar ouvindo).
        self._sync_podcast_local_views()
        self._show_podcast_view(announce=True, selected_id=views[-1].selected_id)
        return True

    def on_refresh_podcast_results(self):
        """F5: lê de novo a lista atual (o feed do podcast aberto, os episódios novos)."""
        if getattr(self, "_podcast_loading", False):
            return False
        view = self._podcast_current_view()
        service = self._get_podcast_service()
        if view.fetch_page is None:
            self._sync_podcast_local_views()
            self._show_podcast_view(announce=True)
            return True

        if view.kind == FOLDER_SHOW and view.show is not None:
            service.forget_cached_feeds(view.show)
        elif view.kind == FOLDER_NEW_EPISODES:
            service.forget_cached_feeds()

        fresh_view = PodcastResultsView(
            title=view.title,
            fetch_page=view.fetch_page,
            kind=view.kind,
            show=view.show,
            country_code=view.country_code,
            selected_id=view.selected_id,
        )
        interface_sounds.play_for(self, interface_sounds.SOUND_LOADING)
        self._announce(_("Atualizando {title}.").format(title=view.title), ANNOUNCE_PROGRESS)
        self._load_podcast_view(
            fresh_view,
            mode="replace",
            error_message=_("Não foi possível atualizar esta lista agora."),
        )
        return True

    def on_load_more_podcast_results(self):
        view = self._podcast_current_view()
        if not view.has_more or view.fetch_page is None:
            return False

        start = view.next_start
        interface_sounds.play_for(self, interface_sounds.SOUND_LOADING)
        self._announce(_("Carregando mais itens."), ANNOUNCE_PROGRESS)

        def worker():
            return view.fetch_page(start, PODCAST_RESULTS_PAGE_SIZE)

        def on_success(page):
            if view is not self._podcast_current_view():
                return
            known_ids = {result.stable_id for result in view.results}
            new_results = []
            for result in page.results:
                if result.stable_id not in known_ids:
                    known_ids.add(result.stable_id)
                    new_results.append(result)
            view.results.extend(new_results)
            view.next_start = start + PODCAST_RESULTS_PAGE_SIZE
            # Uma página sem nada de novo encerra a lista, para não repetir o pedido sem fim.
            view.has_more = bool(page.has_more and new_results)
            if new_results:
                # Como nas rádios: o primeiro item novo ganha a seleção, para o leitor de tela anunciá-lo.
                self._podcast_pending_result_selection = new_results[0].stable_id
            self._show_podcast_view(announce=False)
            if new_results:
                self._announce(
                    ngettext(
                        "Mais {count} item. Total: {total}.",
                        "Mais {count} itens. Total: {total}.",
                        len(new_results),
                    ).format(count=len(new_results), total=len(view.results)),
                    ANNOUNCE_NAVIGATION,
                )
            else:
                self._announce(_("Fim da lista: não há mais itens."), ANNOUNCE_NAVIGATION)

        self._run_podcast_task(
            worker,
            on_success,
            lambda error: self._show_podcast_error(_("Não foi possível carregar mais itens agora."), error),
        )
        return True

    def _open_podcast_feed_address(self, address):
        """Abre o podcast de um feed colado na busca, como se tivesse vindo do diretório."""
        show = self._get_podcast_service().custom_show(address)
        if show is None:
            return False
        content = show_folder_content(show, self._get_podcast_service())
        self._announce(_("Abrindo o feed."), ANNOUNCE_PROGRESS)
        self._load_podcast_view(
            self._podcast_view_from_content(content),
            mode="reset",
            error_message=_("Não foi possível abrir este feed agora."),
        )
        return True

    def on_search_podcasts(self):
        panel = self._get_podcasts_panel()
        if panel is None:
            return False

        query = panel.get_search_query()
        if not query:
            self._announce(_("Digite o nome de um podcast para pesquisar."), ANNOUNCE_ERRORS)
            return False

        if self._open_podcast_feed_address(query):
            return True

        service = self._get_podcast_service()
        scope = self._podcast_search_scopes()[panel.get_search_scope_index()][0]
        country_view = next((view for view in reversed(self._podcast_views()) if view.country_code), None)
        country_code = country_view.country_code if country_view else self._podcast_region()[0]
        self._announce(_("Pesquisando {query}.").format(query=query), ANNOUNCE_PROGRESS)

        if scope == "episodes":
            def fetch_page(start, count):
                return service.fetch_episode_search_page(query, country_code=country_code, start=start, count=count)

            title = _("Episódios com {query}").format(query=query)
        else:
            def fetch_page(start, count):
                return service.fetch_show_search_page(query, country_code=country_code, start=start, count=count)

            title = _("Busca por {query}").format(query=query)

        self._load_podcast_view(
            PodcastResultsView(title=title, fetch_page=fetch_page),
            mode="push" if country_view else "reset",
            focus_results=True,
            error_message=_("Não foi possível concluir a busca de podcasts agora."),
        )
        return True
