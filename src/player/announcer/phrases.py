"""Frases do locutor. O texto em português é a fonte; a variação evita repetir sempre a mesma."""

from ..i18n import _


_WITH_ARTIST = (
    _("Você está ouvindo {title}, de {artist}, na KeyTune FM."),
    _("Na KeyTune FM: {title}, de {artist}."),
    _("É {title}, de {artist}, aqui na KeyTune FM."),
    _("{artist} apresenta {title}, na KeyTune FM."),
)

_TITLE_ONLY = (
    _("Você está ouvindo {title}, na KeyTune FM."),
    _("Na KeyTune FM: {title}."),
    _("É {title}, aqui na KeyTune FM."),
    _("Agora, {title}, na KeyTune FM."),
)


def announcement_text(title, artist="", variant=0):
    """A frase da faixa. Sem artista, a versão que só cita o título."""
    title = str(title or "").strip()
    artist = str(artist or "").strip()
    if not title:
        return ""
    pool = _WITH_ARTIST if artist else _TITLE_ONLY
    template = pool[int(variant) % len(pool)]
    if artist:
        return template.format(title=title, artist=artist)
    return template.format(title=title)
