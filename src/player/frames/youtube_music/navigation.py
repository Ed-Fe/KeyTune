"""Navegação da lista da aba do YouTube Music.

A aba tem uma lista só, que é uma pilha de visões: o início fica embaixo e a
busca, a biblioteca e cada canal, artista, álbum ou playlist aberto entram por
cima. Um canal ou artista abre primeiro a lista do que há nele (vídeos,
playlists, álbuns...). Voltar desempilha e chegar ao fim da lista traz a
página seguinte.
"""

from dataclasses import dataclass, field

import wx

from player.youtube_music.folders import (
    ACTION_CHANNEL_ABOUT,
    ACTION_CHANNEL_SEARCH,
    ACTION_CHANNEL_SUBSCRIPTION,
    ACTION_CONNECT_ACCOUNT,
    ACTION_SEND_CHAT_MESSAGE,
    ACTION_WRITE_COMMENT,
    FOLDER_LIBRARY,
    FOLDER_SECTION,
    FOLDER_SHORTS,
    channel_action_items,
    channel_posts_item,
    connect_account_item,
    home_folder_items,
    music_folder_items,
    section_folder_items,
    youtube_folder_items,
)
from player.youtube_music.models import (
    YOUTUBE_ARTIST_SECTIONS,
    YOUTUBE_CHANNEL_SECTIONS,
)

from ... import interface_sounds
from ...i18n import _, ngettext
from ...announcements import ANNOUNCE_ERRORS, ANNOUNCE_NAVIGATION, ANNOUNCE_PROGRESS


VIEW_KIND_HOME = "home"
VIEW_KIND_LIBRARY = "library"
VIEW_KIND_SEARCH = "search"
VIEW_KIND_YOUTUBE_GROUP = "youtube_group"
VIEW_KIND_MUSIC_GROUP = "music_group"
# Os grupos do início cujas pastas dependem da conta.
_ACCOUNT_GROUP_KINDS = (VIEW_KIND_YOUTUBE_GROUP, VIEW_KIND_MUSIC_GROUP)

# "Carregar a lista inteira" numa lista sem fim conhecido: o bloco pedido por vez e onde parar.
_LOAD_ALL_PAGE_SIZE = 100
_LOAD_ALL_MAX_ITEMS = 1000


@dataclass
class YouTubeResultsView:
    title: str
    # ``fetch_page(start, count)`` devolve um YouTubeResultPage; roda fora da thread da interface.
    fetch_page: object = None
    # ``fetch_rest(start)`` devolve de uma vez tudo de *start* em diante, onde a fonte permite.
    fetch_rest: object = None
    results: list = field(default_factory=list)
    has_more: bool = False
    next_start: int = 0
    selected_id: str = ""
    # Resumo pronto, para a lista que não se descreve pela contagem (o início).
    summary: str = ""
    # ``VIEW_KIND_HOME``, ``VIEW_KIND_LIBRARY``, ``VIEW_KIND_YOUTUBE_GROUP`` ou
    # ``VIEW_KIND_MUSIC_GROUP``; vazio nas demais.
    kind: str = ""
    # De que a lista trata, para as ações que valem para ela inteira (comentar num vídeo ou post).
    context: object = None
    # O item em que a lista abre, quando não é o primeiro (a linha de escrever do chat).
    focus_result_id: str = ""
    # Texto da busca principal. Ao sair dela, o campo de busca é esvaziado.
    query: str = ""
    # A playlist da conta que a lista mostra (Assistir mais tarde): dela dá para tirar itens.
    playlist_id: str = ""


def results_view_summary(view, *, with_hint=True):
    if view.summary:
        return view.summary

    # As linhas de ação (escrever um comentário, inscrever-se) não são itens da lista.
    result_count = sum(1 for result in view.results if getattr(result, "result_type", "") != "action")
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


def container_sections(result):
    result_type = getattr(result, "result_type", "")
    if result_type == "channel":
        return YOUTUBE_CHANNEL_SECTIONS
    if result_type == "artist":
        return YOUTUBE_ARTIST_SECTIONS
    return ()


def container_title(result, section_id=""):
    name = str(getattr(result, "title", "") or "").strip()
    title = {
        "channel": _("Canal {name}"),
        "artist": _("Artista {name}"),
        "album": _("Álbum {name}"),
        "playlist": _("Playlist {name}"),
    }.get(getattr(result, "result_type", ""), "{name}").format(name=name)
    for section in container_sections(result):
        if section.section_id == section_id:
            return f"{title} — {section.label}"
    return title


class ResultsNavigationMixin:
    def _youtube_music_home_view(self):
        return YouTubeResultsView(
            title=_("Início"),
            kind=VIEW_KIND_HOME,
            results=home_folder_items(),
            summary=_("Início: escolha uma lista, faça uma busca ou cole um link."),
        )

    def _youtube_music_results_views(self):
        views = getattr(self, "_youtube_music_results_view_stack", None)
        if not views:
            views = [self._youtube_music_home_view()]
            self._youtube_music_results_view_stack = views
        return views

    def _youtube_music_current_results_view(self):
        return self._youtube_music_results_views()[-1]

    def _reset_youtube_music_results_views(self, view):
        """Deixa *view* logo acima do início, de onde Backspace volta para ele."""
        views = self._youtube_music_results_views()
        home = views[0] if views[0].kind == VIEW_KIND_HOME else self._youtube_music_home_view()
        views[:] = [home, view]

    def _build_youtube_music_library_view(self):
        view = YouTubeResultsView(title=_("Suas playlists e mixes"), kind=VIEW_KIND_LIBRARY)
        self._fill_youtube_music_library_view(view)
        return view

    def _fill_youtube_music_library_view(self, view):
        view.results = [playlist.as_result() for playlist in self._youtube_music_library_cache()]
        view.has_more = self._youtube_music_library_has_more_playlists()

    def _sync_youtube_music_library_view(self):
        """A biblioteca mudou (atualizou, carregou mais, excluiu): a lista dela acompanha."""
        for view in self._youtube_music_results_views():
            if view.kind == VIEW_KIND_LIBRARY:
                self._fill_youtube_music_library_view(view)

    def _build_youtube_group_view(self, title, kind):
        """O grupo YouTube ou YouTube Music: sem a conta, a linha de conectar toma o lugar das pastas dela."""
        view = YouTubeResultsView(title=title, kind=kind)
        self._fill_youtube_group_view(view)
        return view

    def _fill_youtube_group_view(self, view):
        # Cookies salvos que o YouTube recusou contam como sem conta: a conexão precisa ser refeita.
        connected = self._get_youtube_music_service().has_saved_browser_auth()
        connected = connected and not getattr(self, "_youtube_music_auth_invalid", False)
        folders = youtube_folder_items() if view.kind == VIEW_KIND_YOUTUBE_GROUP else music_folder_items()
        if connected:
            view.results = folders
            view.summary = ""
            return
        view.results = [folder for folder in folders if not folder.requires_auth] + [connect_account_item()]
        # O resumo diz o que falta, já que a contagem não conta a linha de conectar.
        if view.kind == VIEW_KIND_YOUTUBE_GROUP:
            view.summary = _("{title}: conecte a conta do YouTube para ver as pastas dela.").format(title=view.title)
        else:
            view.summary = _(
                "{title}: conecte a conta do YouTube para ver as suas playlists, as curtidas e o histórico."
            ).format(title=view.title)

    def _sync_youtube_group_views(self):
        """A conta entrou ou saiu: os grupos trocam a linha de conectar pelas pastas da conta, ou o contrário.

        Na lista na tela, o foco vai para a primeira linha que entrou.
        """
        current = self._youtube_music_current_results_view()
        for view in self._youtube_music_results_views():
            if view.kind not in _ACCOUNT_GROUP_KINDS:
                continue
            before = [result.stable_id for result in view.results]
            self._fill_youtube_group_view(view)
            after = [result.stable_id for result in view.results]
            if after == before:
                continue
            added = [stable_id for stable_id in after if stable_id not in before]
            first_id = added[0] if added else (after[0] if after else "")
            if view.selected_id not in after:
                view.selected_id = first_id
            if view is current:
                self._show_youtube_music_results_view(announce=False, selected_id=first_id)

    def _youtube_music_can_go_back_in_results(self):
        return len(self._youtube_music_results_views()) > 1

    def _discard_youtube_music_search(self):
        """Tira a busca da pilha, e o que foi aberto a partir dela.

        Fechar a aba não deve reabrir a pesquisa antiga. O que estava por baixo
        da busca (o início, um canal) permanece.
        """
        views = getattr(self, "_youtube_music_results_view_stack", None) or []
        index = next((i for i, view in enumerate(views) if view.kind == VIEW_KIND_SEARCH), None)
        if index is None:
            return False
        discarded = views[index:]
        del views[index:]
        if not views:
            self._youtube_music_results_view_stack = [self._youtube_music_home_view()]
        if any(view.query for view in discarded):
            self._clear_youtube_music_search_query()
        self._youtube_music_resume_in_results = False
        self._youtube_music_pending_result_selection = ""
        return True

    def _clear_youtube_music_search_query(self):
        panel = self._get_youtube_music_panel()
        clear = getattr(panel, "clear_search_query", None)
        if callable(clear):
            clear()

    def _build_youtube_music_container_view(self, result, section_id=""):
        sections = container_sections(result)
        if sections and not section_id:
            # Canal e artista têm várias listas: primeiro se escolhe qual ver.
            items = section_folder_items(result, sections)
            if getattr(result, "result_type", "") == "channel":
                items.append(channel_posts_item(result))
                items.extend(channel_action_items(result))
            return YouTubeResultsView(title=container_title(result), results=items)
        service = self._get_youtube_music_service()

        def fetch_page(start, count):
            return service.fetch_browse_page(result, section_id=section_id, start=start, count=count)

        fetch_rest = None
        if getattr(result, "result_type", "") == "playlist":
            def fetch_rest(start):
                return service.fetch_browse_page(result, section_id=section_id, start=start, count=None)

        return YouTubeResultsView(
            title=container_title(result, section_id),
            fetch_page=fetch_page,
            fetch_rest=fetch_rest,
        )

    def _load_youtube_music_results_view(self, view, *, mode, error_message=None, focus_results=False):
        """Carrega a primeira página de *view* e a mostra.

        *mode*: ``"reset"`` recomeça a navegação a partir do início (nova busca),
        ``"push"`` abre por cima da lista atual e ``"replace"`` põe no lugar dela
        (a mesma lista em outra ordem). *focus_results* leva o foco à lista
        quando ela chega, para o que é aberto de fora dela (menu, atalho).
        """
        if error_message is None:
            error_message = _("Não foi possível carregar esta lista agora.")

        if view.fetch_page is None:
            # Lista que já vem pronta (continentes, países, a biblioteca em cache).
            self._install_youtube_music_results_view(view, mode, focus_results=focus_results)
            return True

        page_size = self._youtube_music_library_page_size()

        def worker():
            return view.fetch_page(0, page_size)

        def on_success(page):
            view.results = list(page.results)
            view.has_more = bool(page.has_more and page.results)
            view.next_start = page_size
            self._install_youtube_music_results_view(view, mode, focus_results=focus_results)

        def on_error(exc):
            wx.MessageBox(
                error_message + "\n\n" + _("Detalhes: {detail}").format(detail=self._format_youtube_music_error_detail(exc)),
                "KeyTube",
                wx.OK | wx.ICON_ERROR,
                self,
            )

        started = self._run_youtube_music_background_task(worker, on_success, on_error=on_error)
        if not started:
            self._refresh_youtube_music_screen_later()
        return started

    def _install_youtube_music_results_view(self, view, mode, *, focus_results=False):
        views = self._youtube_music_results_views()
        if mode == "push":
            views[-1].selected_id = self._youtube_music_selected_result_id()
            views.append(view)
            interface_sounds.play_for(self, interface_sounds.SOUND_OPEN)
            if focus_results:
                self._youtube_music_pending_results_focus = bool(view.results)
        elif mode == "replace" and len(views) > 1:
            views[-1] = view
            if focus_results:
                self._youtube_music_pending_results_focus = bool(view.results)
        else:
            self._reset_youtube_music_results_views(view)
            # Depois de pesquisar, o foco vai do campo de busca para a lista.
            self._youtube_music_pending_results_focus = bool(view.results)
        if view.focus_result_id:
            self._youtube_music_pending_result_selection = view.focus_result_id
        self._show_youtube_music_results_view(announce=True)

    def _youtube_music_selected_result_id(self):
        panel = self._get_youtube_music_panel()
        if panel is None:
            return ""
        selected_ids = panel.get_selected_search_result_ids()
        return selected_ids[0] if selected_ids else ""

    def _show_youtube_music_results_view(self, *, announce, selected_id=""):
        view = self._youtube_music_current_results_view()
        if selected_id:
            self._youtube_music_pending_result_selection = selected_id
        self._set_youtube_music_search_results(
            view.results,
            status_message=results_view_summary(view) if announce else None,
            view=view,
        )
        if announce:
            self._announce(results_view_summary(view, with_hint=False), ANNOUNCE_NAVIGATION)

    def on_browse_youtube_music_search_result(self, result=None, *, focus_results=False):
        """Abre a pasta, canal, artista, álbum ou playlist selecionado para ver o que há dentro."""
        if result is None:
            result = self._selected_youtube_music_search_result()
        if result is None or not getattr(result, "can_browse", False):
            self._announce(_("Este resultado não tem conteúdo para abrir."), ANNOUNCE_ERRORS)
            return False
        if getattr(result, "result_type", "") == "action":
            return self._run_youtube_music_action_item(result)

        if getattr(result, "kind", "") == FOLDER_SECTION:
            container, section_id = result.payload
            view = self._build_youtube_music_container_view(container, section_id)
        elif getattr(result, "result_type", "") == "folder":
            if result.requires_auth and not self._ensure_youtube_music_authenticated():
                return False
            if result.kind == FOLDER_SHORTS:
                return self.start_youtube_shorts_session()
            view = self._build_youtube_music_folder_view(result)
        elif getattr(result, "result_type", "") == "comment":
            view = self._build_youtube_music_replies_view(result)
        elif getattr(result, "result_type", "") == "post":
            view = self._build_youtube_music_post_comments_view(result)
        elif getattr(result, "result_type", "") == "notification":
            view = self._build_youtube_notification_conversation_view(result)
        else:
            view = self._build_youtube_music_container_view(result)
        if view is None:
            self._announce(_("Este resultado não tem conteúdo para abrir."), ANNOUNCE_ERRORS)
            return False

        if view.fetch_page is not None:
            self._announce(_("Abrindo {title}.").format(title=view.title), ANNOUNCE_NAVIGATION)
        started = self._load_youtube_music_results_view(
            view,
            mode="push",
            error_message=_("Não foi possível abrir este resultado agora."),
            focus_results=focus_results,
        )
        if started and getattr(result, "kind", "") == FOLDER_LIBRARY:
            # Aberta antes de a biblioteca chegar: a lista se preenche quando ela carregar.
            self._auto_load_youtube_music_library_if_needed()
        return started

    def _run_youtube_music_action_item(self, item):
        """Faz o que a linha de ação *item* diz: comentar na lista ou cuidar do canal."""
        if item.kind == ACTION_WRITE_COMMENT:
            return self.write_youtube_music_comment(self._youtube_music_current_results_view().context)
        if item.kind == ACTION_CHANNEL_SUBSCRIPTION:
            return self.manage_youtube_channel_subscription(item.payload)
        if item.kind == ACTION_CHANNEL_ABOUT:
            return self.show_youtube_channel_about(item.payload)
        if item.kind == ACTION_CHANNEL_SEARCH:
            return self.search_youtube_channel(item.payload)
        if item.kind == ACTION_SEND_CHAT_MESSAGE:
            return self.send_youtube_live_chat_message(restriction=item.payload)
        if item.kind == ACTION_CONNECT_ACCOUNT:
            # A conexão termina em segundo plano; o grupo troca a linha pelas pastas quando ela chega.
            return bool(self.on_connect_youtube_music(None))
        return False

    def _replace_youtube_music_result(self, old_result, new_result=None):
        """Troca *old_result* por *new_result* na lista atual, ou o tira dela sem *new_result*."""
        view = self._youtube_music_current_results_view()
        for index, result in enumerate(view.results):
            if result.stable_id != old_result.stable_id:
                continue
            if new_result is None:
                del view.results[index]
                neighbors = view.results[index:index + 1] or view.results[-1:]
                selected_id = neighbors[0].stable_id if neighbors else ""
            else:
                view.results[index] = new_result
                selected_id = new_result.stable_id
            self._show_youtube_music_results_view(announce=False, selected_id=selected_id)
            return True
        return False

    def _reload_youtube_music_results_view(self, view):
        """Busca de novo o começo de *view*, se ela ainda é a lista na tela."""
        if view is not self._youtube_music_current_results_view() or view.fetch_page is None:
            return False
        page_size = self._youtube_music_library_page_size()

        def worker():
            return view.fetch_page(0, page_size)

        def on_success(page):
            if view is not self._youtube_music_current_results_view():
                return
            selected_id = self._youtube_music_selected_result_id()
            view.results = list(page.results)
            view.has_more = bool(page.has_more and page.results)
            view.next_start = page_size
            self._show_youtube_music_results_view(announce=False, selected_id=selected_id)

        # Sem aviso de erro: a ação que pediu a recarga já foi feita e anunciada.
        return self._run_youtube_music_background_task(worker, on_success, on_error=lambda _exc: None)

    def on_youtube_music_results_back(self):
        views = self._youtube_music_results_views()
        if len(views) <= 1:
            self._announce(_("Não há lista anterior para voltar."), ANNOUNCE_ERRORS)
            return False

        leaving = views.pop()
        if leaving.kind == VIEW_KIND_SEARCH and leaving.query:
            self._clear_youtube_music_search_query()
        interface_sounds.play_for(self, interface_sounds.SOUND_BACK)
        self._show_youtube_music_results_view(announce=True, selected_id=views[-1].selected_id)
        return True

    def on_load_more_youtube_music_results(self):
        view = self._youtube_music_current_results_view()
        if view.kind == VIEW_KIND_LIBRARY:
            return self._load_more_youtube_music_playlists()
        if not view.has_more or view.fetch_page is None:
            return False

        start = view.next_start
        page_size = self._youtube_music_library_page_size()
        interface_sounds.play_for(self, interface_sounds.SOUND_LOADING)
        self._announce(_("Carregando mais itens."), ANNOUNCE_PROGRESS)

        def worker():
            page = view.fetch_page(start, page_size)
            return page.results, page.has_more, start + page_size

        return self._run_youtube_music_results_load(view, worker, advance_focus=True)

    def on_load_all_youtube_music_results(self):
        """Traz de uma vez o que falta da lista, em vez de uma página por descida."""
        view = self._youtube_music_current_results_view()
        if view.kind == VIEW_KIND_LIBRARY and self._youtube_music_library_has_more_playlists():
            return self._load_more_youtube_music_playlists(load_all=True)
        if not view.has_more or view.fetch_page is None:
            self._announce(_("Esta lista já está inteira."), ANNOUNCE_ERRORS)
            return False

        start = view.next_start
        self._announce(_("Carregando a lista inteira."), ANNOUNCE_PROGRESS)

        def worker():
            if view.fetch_rest is not None:
                return view.fetch_rest(start).results, False, start
            # Busca e canal não têm fim conhecido: vêm aos blocos, até um teto.
            results = []
            position = start
            has_more = True
            while has_more and len(results) < _LOAD_ALL_MAX_ITEMS:
                page = view.fetch_page(position, _LOAD_ALL_PAGE_SIZE)
                results.extend(page.results)
                position += _LOAD_ALL_PAGE_SIZE
                has_more = bool(page.has_more and page.results)
            return results, has_more, position

        return self._run_youtube_music_results_load(view, worker)

    def _run_youtube_music_results_load(self, view, worker, *, advance_focus=False):
        """Roda *worker*, que devolve ``(itens, se há mais, próximo início)``, e junta o que veio a *view*."""

        def on_success(loaded):
            loaded_results, has_more, next_start = loaded
            if view is not self._youtube_music_current_results_view():
                return
            known_ids = {result.stable_id for result in view.results}
            new_results = []
            for result in loaded_results:
                if result.stable_id not in known_ids:
                    known_ids.add(result.stable_id)
                    new_results.append(result)
            view.results.extend(new_results)
            view.next_start = next_start
            # Uma página sem nada de novo encerra a lista, para não repetir o pedido sem fim.
            view.has_more = bool(has_more and new_results)
            if advance_focus and new_results:
                # Setinha pra baixo no último item pediu a página seguinte sem
                # mexer no foco: sem isto o item novo manteria o foco (e o
                # anúncio) parado no item antigo, e o leitor de tela perderia
                # o primeiro item recém-chegado quando a seta fosse pressionada de novo.
                self._youtube_music_pending_result_selection = new_results[0].stable_id
            self._show_youtube_music_results_view(announce=False)
            if new_results:
                self._announce(
                    ngettext(
                        "Mais {count} item. Total: {total}.",
                        "Mais {count} itens. Total: {total}.",
                        len(new_results),
                    ).format(count=len(new_results), total=len(view.results)),
                    ANNOUNCE_NAVIGATION
                )
            else:
                self._announce(_("Fim da lista: não há mais itens."), ANNOUNCE_NAVIGATION)

        def on_error(exc):
            wx.MessageBox(
                _("Não foi possível carregar mais resultados agora.") + "\n\n" + _("Detalhes: {detail}").format(detail=self._format_youtube_music_error_detail(exc)),
                "KeyTube",
                wx.OK | wx.ICON_ERROR,
                self,
            )

        return self._run_youtube_music_background_task(worker, on_success, on_error=on_error)
