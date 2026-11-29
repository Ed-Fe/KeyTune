"""Assinaturas e episódios de podcasts, guardados na biblioteca do KeyTune.

O mesmo banco das rádios favoritas: as assinaturas ficam numa tabela própria e
o episódio é uma mídia da biblioteca, com histórico e posição de retomada. Aqui
fica só a ponte, porque a biblioteca pode não estar disponível (preferência
desligada, banco que não abriu).
"""

from .media import feed_key
from .models import PodcastEpisode, PodcastShow

RECENT_EPISODES_LIMIT = 50


class PodcastLibraryStore:
    def __init__(self, library_provider):
        # Uma função, e não o serviço: a janela liga e desliga a biblioteca em uso.
        self._library_provider = library_provider

    def _library(self):
        return self._library_provider() if callable(self._library_provider) else None

    @property
    def is_available(self):
        return self._library() is not None

    @staticmethod
    def _read(factory, raw_items):
        items = (factory(raw_item) for raw_item in raw_items)
        return [item for item in items if item is not None]

    def subscriptions(self):
        library = self._library()
        return self._read(PodcastShow.from_dict, library.podcast_subscriptions()) if library is not None else []

    def subscription_keys(self):
        library = self._library()
        return set(library.podcast_subscription_keys()) if library is not None else set()

    def is_subscribed(self, show):
        library = self._library()
        return bool(library is not None and library.is_podcast_subscribed(show.key))

    def subscribe(self, show):
        library = self._library()
        if library is None:
            return False
        return bool(library.subscribe_podcast(show.key, show.feed_url, show.title, show.to_dict()))

    def update(self, show):
        """Guarda o que o feed trouxe de novo sobre um podcast já assinado."""
        library = self._library()
        if library is None or not self.is_subscribed(show):
            return False
        return bool(library.update_podcast_subscription(show.key, show.title, show.to_dict()))

    def unsubscribe(self, show):
        library = self._library()
        if library is None:
            return False
        return bool(library.unsubscribe_podcast(show.key))

    def remember_episode(self, episode):
        """Guarda os dados do episódio, para ele ser reconhecido na playlist e em "Continuar ouvindo"."""
        library = self._library()
        if library is None:
            return False
        return bool(
            library.save_podcast_episode(
                episode.media_path,
                episode.playlist_label,
                feed_key(episode.feed_url),
                episode.to_dict(),
            )
        )

    def find_episode(self, media_path):
        library = self._library()
        if library is None:
            return None
        return PodcastEpisode.from_dict(library.podcast_episode(media_path))

    def in_progress(self):
        library = self._library()
        if library is None:
            return []
        return self._read(PodcastEpisode.from_dict, library.podcast_episodes_in_progress(limit=RECENT_EPISODES_LIMIT))

    def recents(self):
        library = self._library()
        if library is None:
            return []
        return self._read(PodcastEpisode.from_dict, library.recent_podcast_episodes(limit=RECENT_EPISODES_LIMIT))

    def records(self, episodes):
        """O que a biblioteca sabe de cada episódio (posição, se já tocou), pela chave do caminho."""
        library = self._library()
        if library is None or not episodes:
            return {}
        return library.get_records([episode.media_path for episode in episodes])
