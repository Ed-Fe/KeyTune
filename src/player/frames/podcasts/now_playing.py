"""O que acontece quando um episódio de podcast começa a tocar no player."""

from player.podcasts.media import is_podcast_media


class PodcastNowPlayingMixin:
    def _remember_podcast_playback(self, media_path):
        """Chamado quando uma mídia começa: o episódio vai para "Ouvidos recentemente".

        A posição de retomada e o histórico ficam com a biblioteca inteligente,
        como os de qualquer mídia longa; aqui só se guardam os dados do episódio
        (podcast, data, descrição), para as listas da aba o reconhecerem.
        """
        if not is_podcast_media(media_path):
            return

        service = self._get_podcast_service()
        episode = service.episode_for_media_path(media_path, self._media_label(media_path))
        if episode is None or not episode.feed_url:
            return
        service.remember_episode(episode)
