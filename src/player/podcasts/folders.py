"""Itens da aba de podcasts que só servem para entrar, e o que cada um mostra.

Como na aba de rádios, há uma lista só: o início traz as assinaturas, os
episódios novos, o que está pela metade e os mais populares; cada item abre por
cima, como uma pasta, e um podcast aberto mostra os episódios dele.
"""

from dataclasses import dataclass

from ..i18n import _, ngettext
from ..youtube_music.content_locale import CONTENT_REGIONS
from .models import PodcastFolderItem, PodcastResultPage, PodcastShow


FOLDER_SUBSCRIPTIONS = "subscriptions"
FOLDER_NEW_EPISODES = "new_episodes"
FOLDER_IN_PROGRESS = "in_progress"
FOLDER_RECENTS = "recents"
FOLDER_TOP = "top"
FOLDER_COUNTRIES = "countries"
FOLDER_COUNTRY = "country"
# Um podcast aberto: a lista dos episódios do feed.
FOLDER_SHOW = "show"

# Listas que moram na biblioteca e são refeitas quando ela muda.
LOCAL_FOLDERS = frozenset({FOLDER_SUBSCRIPTIONS, FOLDER_IN_PROGRESS, FOLDER_RECENTS})


class NewEpisodesUnavailable(Exception):
    """Nenhuma assinatura respondeu ao montar os episódios novos."""


@dataclass
class PodcastFolderContent:
    title: str
    # Lista pronta, para a pasta que não precisa ir à internet.
    results: list = None
    # ``fetch_page(start, count)`` devolve um PodcastResultPage; roda fora da thread da interface.
    fetch_page: object = None
    kind: str = ""
    # O podcast aberto, quando a pasta é a lista de episódios de um.
    show: PodcastShow = None
    country_code: str = ""


def _podcast_count_text(count):
    if count <= 0:
        return ""
    return ngettext("{count} podcast", "{count} podcasts", count).format(count=count)


def _episode_count_text(count):
    if count <= 0:
        return ""
    return ngettext("{count} episódio", "{count} episódios", count).format(count=count)


def home_folder_items(service, region):
    _country_code, country_name = region
    items = [
        PodcastFolderItem(
            FOLDER_SUBSCRIPTIONS,
            _("Minhas assinaturas"),
            _podcast_count_text(len(service.subscriptions())),
        ),
        PodcastFolderItem(FOLDER_NEW_EPISODES, _("Episódios novos das assinaturas")),
        PodcastFolderItem(
            FOLDER_IN_PROGRESS,
            _("Continuar ouvindo"),
            _episode_count_text(len(service.in_progress())),
        ),
        PodcastFolderItem(FOLDER_RECENTS, _("Ouvidos recentemente")),
    ]
    if country_name:
        items.append(PodcastFolderItem(FOLDER_TOP, _("Mais populares em {country}").format(country=country_name)))
    else:
        items.append(PodcastFolderItem(FOLDER_TOP, _("Mais populares")))
    items.append(PodcastFolderItem(FOLDER_COUNTRIES, _("Países")))
    return items


def _single_page(build_items):
    """Uma lista que chega inteira: só existe a primeira página."""

    def fetch_page(start, _count):
        return PodcastResultPage(results=build_items() if start == 0 else [])

    return fetch_page


def show_folder_content(show, service):
    return PodcastFolderContent(
        title=show.title,
        fetch_page=_single_page(lambda: service.fetch_show_episodes(show).results),
        kind=FOLDER_SHOW,
        show=show,
    )


def open_podcast_folder(item, service, region):
    """O que a pasta *item* mostra; ``None`` quando ela não é conhecida."""
    if isinstance(item, PodcastShow):
        return show_folder_content(item, service)

    kind = getattr(item, "kind", "")
    country_code, _country_name = region

    if kind == FOLDER_SUBSCRIPTIONS:
        return PodcastFolderContent(title=_("Minhas assinaturas"), results=service.subscriptions(), kind=kind)
    if kind == FOLDER_IN_PROGRESS:
        return PodcastFolderContent(title=_("Continuar ouvindo"), results=service.in_progress(), kind=kind)
    if kind == FOLDER_RECENTS:
        return PodcastFolderContent(title=_("Ouvidos recentemente"), results=service.recents(), kind=kind)

    if kind == FOLDER_NEW_EPISODES:
        def build_new_episodes():
            episodes, failed = service.new_episodes()
            if failed and not episodes and len(failed) == len(service.subscriptions()):
                # Nenhum feed respondeu (sem internet, quase sempre): uma lista
                # vazia daria a entender que não há episódios novos.
                raise NewEpisodesUnavailable(
                    _("Nenhuma das suas assinaturas respondeu. Confira a conexão com a internet.")
                )
            return episodes

        return PodcastFolderContent(
            title=_("Episódios novos das assinaturas"),
            fetch_page=_single_page(build_new_episodes),
            kind=kind,
        )

    if kind == FOLDER_COUNTRIES:
        return PodcastFolderContent(
            title=item.title,
            results=[
                PodcastFolderItem(FOLDER_COUNTRY, name, payload=code)
                for code, name in CONTENT_REGIONS
            ],
            kind=kind,
        )

    if kind == FOLDER_COUNTRY:
        return PodcastFolderContent(
            title=_("Mais populares em {country}").format(country=item.title),
            fetch_page=_single_page(lambda: service.fetch_top_shows(country_code=item.payload).results),
            kind=kind,
            country_code=item.payload,
        )

    if kind == FOLDER_TOP:
        return PodcastFolderContent(
            title=item.title,
            fetch_page=_single_page(lambda: service.fetch_top_shows(country_code=country_code).results),
            kind=kind,
        )

    return None
