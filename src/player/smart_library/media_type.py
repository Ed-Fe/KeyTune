"""Que tipo de mídia é um item do histórico, deduzido do próprio endereço.

O tipo é calculado na hora de exibir, e não lido da coluna ``source`` do banco,
para que entradas antigas (gravadas quando todo link do YouTube virava "YouTube
Music") também apareçam com o tipo certo. Os classificadores são os mesmos que
o resto do player usa para podcasts, rádios e YouTube.
"""

from ..podcasts.media import is_podcast_media
from ..radio.media import is_radio_media
from .models import is_remote_media


MEDIA_TYPE_LOCAL = "local"
MEDIA_TYPE_YOUTUBE_VIDEO = "youtube_video"
MEDIA_TYPE_YOUTUBE_MUSIC = "youtube_music"
MEDIA_TYPE_PODCAST = "podcast"
MEDIA_TYPE_RADIO = "radio"
MEDIA_TYPE_LINK = "link"
MEDIA_TYPES = (
    MEDIA_TYPE_LOCAL,
    MEDIA_TYPE_YOUTUBE_VIDEO,
    MEDIA_TYPE_YOUTUBE_MUSIC,
    MEDIA_TYPE_PODCAST,
    MEDIA_TYPE_RADIO,
    MEDIA_TYPE_LINK,
)

_LOCAL_URL_PREFIX = "file://"


def _youtube_type(media_path):
    # Importado aqui: o pacote do YouTube carrega a interface dele junto, e o
    # histórico precisa só das funções que reconhecem os endereços.
    from ..youtube_music.playlists import (
        YTMUSIC_SOURCE_PREFIX,
        is_music_youtube_url,
        is_regular_youtube_media,
    )

    if is_music_youtube_url(media_path) or media_path.lower().startswith(YTMUSIC_SOURCE_PREFIX):
        return MEDIA_TYPE_YOUTUBE_MUSIC
    if is_regular_youtube_media(media_path):
        return MEDIA_TYPE_YOUTUBE_VIDEO
    return None


def classify_media_type(media_path):
    """Devolve uma das constantes ``MEDIA_TYPE_*`` para o endereço da mídia.

    A ordem importa: podcasts e rádios são URLs comuns com uma marca no
    fragmento, então são reconhecidos antes do YouTube e do link genérico.
    """
    normalized_path = str(media_path or "").strip()
    if not normalized_path:
        return MEDIA_TYPE_LOCAL

    if is_podcast_media(normalized_path):
        return MEDIA_TYPE_PODCAST
    if is_radio_media(normalized_path):
        return MEDIA_TYPE_RADIO

    if not is_remote_media(normalized_path) or normalized_path.lower().startswith(_LOCAL_URL_PREFIX):
        return MEDIA_TYPE_LOCAL

    return _youtube_type(normalized_path) or MEDIA_TYPE_LINK
