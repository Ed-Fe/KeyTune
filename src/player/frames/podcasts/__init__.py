"""Podcasts na janela do player.

Como nas rádios online, cada responsabilidade fica num mixin próprio,
recompostos aqui em :class:`FramePodcastsMixin`: a aba (``lifecycle``), a
pilha de listas e a busca (``navigation``), as ações sobre podcasts e episódios
(``actions``), a importação e exportação de OPML (``opml``) e o que acontece
quando um episódio toca (``now_playing``).
"""

from .actions import PodcastActionsMixin
from .lifecycle import PodcastLifecycleMixin
from .navigation import PodcastNavigationMixin
from .now_playing import PodcastNowPlayingMixin
from .opml import PodcastOpmlMixin


class FramePodcastsMixin(
    PodcastLifecycleMixin,
    PodcastNavigationMixin,
    PodcastActionsMixin,
    PodcastOpmlMixin,
    PodcastNowPlayingMixin,
):
    """Aggregate podcasts mixin composed from focused sub-mixins."""


__all__ = ["FramePodcastsMixin"]
