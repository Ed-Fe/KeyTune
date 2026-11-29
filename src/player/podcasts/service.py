"""Fachada dos podcasts: o diretório da Apple, os feeds e as assinaturas.

As consultas ao diretório e a leitura dos feeds bloqueiam e rodam fora da
thread da interface; as assinaturas e os episódios conhecidos moram na
biblioteca do KeyTune e são lidos e gravados na thread da interface.
"""

import threading
import time
from concurrent.futures import ThreadPoolExecutor

from .directory import (
    SEARCH_RESULT_LIMIT,
    PodcastDirectoryClient,
    episode_from_directory,
    show_from_directory,
)
from .feeds import PodcastFeedError, PodcastFeedReader
from .media import feed_key, is_podcast_media, normalize_feed_url, podcast_enclosure_url
from .models import PodcastEpisode, PodcastResultPage, PodcastShow
from .opml import build_opml, parse_opml

# Um feed lido há pouco não é pedido de novo ao voltar à lista.
FEED_CACHE_SECONDS = 15 * 60
NEW_EPISODES_LIMIT = 100
_PARALLEL_FEEDS = 4
# Feeds guardados na memória durante a sessão; os mais antigos saem primeiro.
_MAX_CACHED_FEEDS = 300


class PodcastService:
    def __init__(self, store, client=None, feed_reader=None):
        self._client = client or PodcastDirectoryClient()
        self._feed_reader = feed_reader or PodcastFeedReader()
        self._store = store
        self._feeds = {}
        self._known_shows = {}
        self._known_episodes = {}
        self._lock = threading.Lock()
        self._new_episodes_lock = threading.Lock()

    # -- Diretório ---------------------------------------------------------------

    def _remember_shows(self, shows):
        with self._lock:
            for show in shows:
                self._known_shows[show.key] = self._known_shows.get(show.key, show).merged_with(show)

    def _remember_episodes(self, episodes):
        with self._lock:
            for episode in episodes:
                self._known_episodes[episode.key] = episode

    @staticmethod
    def _slice_page(items, start, count, raw_count, limit):
        """Uma página de uma lista que o diretório devolve de uma vez, pedida com *limit*."""
        page_items = items[start:start + count]
        has_more = raw_count >= limit and limit < SEARCH_RESULT_LIMIT
        return PodcastResultPage(results=page_items, has_more=has_more and bool(page_items))

    @staticmethod
    def _unique(items):
        unique_items = []
        seen = set()
        for item in items:
            if item is None or item.key in seen:
                continue
            seen.add(item.key)
            unique_items.append(item)
        return unique_items

    def fetch_show_search_page(self, query, *, country_code="", start=0, count=50):
        # A API não pagina: pede-se mais a cada página e corta-se o que já foi mostrado.
        limit = min(SEARCH_RESULT_LIMIT, start + count)
        raw_results = self._client.search_shows(query, country_code=country_code, limit=limit)
        shows = self._unique(show_from_directory(entry) for entry in raw_results)
        self._remember_shows(shows)
        return self._slice_page(shows, start, count, len(raw_results), limit)

    def fetch_episode_search_page(self, query, *, country_code="", start=0, count=50):
        limit = min(SEARCH_RESULT_LIMIT, start + count)
        raw_results = self._client.search_episodes(query, country_code=country_code, limit=limit)
        episodes = self._unique(episode_from_directory(entry) for entry in raw_results)
        self._remember_episodes(episodes)
        return self._slice_page(episodes, start, count, len(raw_results), limit)

    def fetch_top_shows(self, *, country_code=""):
        identifiers = self._client.top_show_ids(country_code=country_code)
        if not identifiers:
            return PodcastResultPage()
        found = {}
        # A consulta por identificador aceita vários de uma vez; em blocos, para o endereço não crescer demais.
        for start in range(0, len(identifiers), 50):
            for entry in self._client.lookup(identifiers[start:start + 50], country_code=country_code):
                show = show_from_directory(entry)
                if show is not None:
                    found[show.collection_id] = show
        shows = self._unique(found.get(identifier) for identifier in identifiers)
        self._remember_shows(shows)
        return PodcastResultPage(results=shows)

    # -- Feeds -------------------------------------------------------------------

    def read_feed(self, show_or_url, *, force=False):
        """O podcast e os episódios do feed, do mais novo para o mais antigo."""
        feed_url = show_or_url.feed_url if isinstance(show_or_url, PodcastShow) else normalize_feed_url(show_or_url)
        key = feed_key(feed_url)
        if not key:
            raise PodcastFeedError("invalid feed address")
        with self._lock:
            cached = self._feeds.get(key)
        if cached is not None and not force and time.monotonic() - cached[0] < FEED_CACHE_SECONDS:
            return cached[1]

        feed = self._feed_reader.read(feed_url)
        with self._lock:
            known_show = self._known_shows.get(key)
        if known_show is not None:
            # O diretório sabe o gênero e o identificador; o feed sabe a descrição e o site.
            feed.show = known_show.merged_with(feed.show)
        with self._lock:
            self._feeds.pop(key, None)
            self._feeds[key] = (time.monotonic(), feed)
            while len(self._feeds) > _MAX_CACHED_FEEDS:
                self._feeds.pop(next(iter(self._feeds)))
        self._remember_shows([feed.show])
        self._remember_episodes(feed.episodes)
        return feed

    def forget_cached_feeds(self, show=None):
        """Faz o próximo pedido ler o feed de novo: o de *show* ou, sem ele, todos."""
        with self._lock:
            if show is None:
                self._feeds.clear()
            else:
                self._feeds.pop(show.key, None)

    def known_show(self, show):
        """*show* com o que o diretório e o feed já disseram dele (nome, descrição, site)."""
        with self._lock:
            known_show = self._known_shows.get(show.key)
        # O que já foi lido ganha: o nome de um feed colado é o endereço até o feed chegar.
        return show.merged_with(known_show)

    def fetch_show_episodes(self, show, *, force=False):
        return PodcastResultPage(results=list(self.read_feed(show, force=force).episodes))

    def new_episodes(self, shows=None, *, limit=NEW_EPISODES_LIMIT):
        """Os episódios mais novos de todas as assinaturas, juntos. Devolve ``(episódios, podcasts que falharam)``."""
        subscribed = list(shows if shows is not None else self.subscriptions())
        if not subscribed:
            return [], []

        def read(show):
            try:
                return show, self.read_feed(show), None
            except PodcastFeedError as exc:
                return show, None, exc

        episodes = []
        failed = []
        # Um pedido de cada vez: reabrir a pasta ou apertar F5 várias vezes não
        # empilha leituras de todas as assinaturas ao mesmo tempo.
        with self._new_episodes_lock, ThreadPoolExecutor(max_workers=_PARALLEL_FEEDS) as executor:
            for show, feed, error in executor.map(read, subscribed):
                if error is not None or feed is None:
                    failed.append(show)
                    continue
                episodes.extend(feed.episodes)
        episodes = self._unique(sorted(episodes, key=lambda episode: episode.published_epoch, reverse=True))
        return episodes[:max(1, int(limit))], failed

    # -- Assinaturas -------------------------------------------------------------

    def subscriptions(self):
        return self._store.subscriptions()

    def subscription_keys(self):
        return self._store.subscription_keys()

    def is_subscribed(self, show):
        return self._store.is_subscribed(show)

    def subscribe(self, show):
        """Assina; devolve se deu para gravar."""
        with self._lock:
            known_show = self._known_shows.get(show.key)
        return self._store.subscribe(known_show.merged_with(show) if known_show is not None else show)

    def unsubscribe(self, show):
        return self._store.unsubscribe(show)

    def toggle_subscription(self, show):
        """Devolve o novo estado da assinatura, ou ``None`` quando não deu para gravar."""
        if not self._store.is_available:
            return None
        if self._store.is_subscribed(show):
            return False if self._store.unsubscribe(show) else None
        return True if self.subscribe(show) else None

    def refresh_subscription(self, show):
        """Atualiza a assinatura com o que o feed acabou de dizer (nome, descrição)."""
        return self._store.update(show)

    def show_for_episode(self, episode):
        """O podcast de onde o episódio veio; sem o feed, ``None``."""
        key = feed_key(episode.feed_url)
        if not key:
            return None
        with self._lock:
            known_show = self._known_shows.get(key)
        if known_show is not None:
            return known_show
        return PodcastShow(title=episode.podcast_title or episode.feed_url, feed_url=episode.feed_url)

    @staticmethod
    def custom_show(feed_url):
        """Um podcast que não está no diretório: o endereço do feed colado pelo usuário."""
        normalized_url = normalize_feed_url(feed_url)
        if not normalized_url:
            return None
        return PodcastShow(title=normalized_url, feed_url=normalized_url)

    def import_opml(self, content):
        """Assina os podcasts do OPML. Devolve ``(novos, já assinados, que não deu para gravar)``."""
        shows = parse_opml(content)
        known_keys = self.subscription_keys()
        added, already, failed = [], [], []
        for show in shows:
            if show.key in known_keys:
                already.append(show)
            elif self._store.subscribe(show):
                added.append(show)
                known_keys.add(show.key)
            else:
                failed.append(show)
        return added, already, failed

    def export_opml(self):
        return build_opml(self.subscriptions())

    # -- Episódios ---------------------------------------------------------------

    def in_progress(self):
        return self._store.in_progress()

    def recents(self):
        return self._store.recents()

    def records(self, episodes):
        return self._store.records(episodes)

    def remember_episode(self, episode):
        self._remember_episodes([episode])
        return self._store.remember_episode(episode)

    def episode_for_media_path(self, media_path, fallback_name=""):
        """O episódio de um item de playlist; sem registro dele, um só com nome e endereço."""
        if not is_podcast_media(media_path):
            return None
        with self._lock:
            episode = self._known_episodes.get(str(media_path or "").strip().casefold())
        if episode is None:
            episode = self._store.find_episode(media_path)
        if episode is not None:
            return episode
        enclosure_url = podcast_enclosure_url(media_path)
        return PodcastEpisode(title=str(fallback_name or "").strip() or enclosure_url, enclosure_url=enclosure_url)
