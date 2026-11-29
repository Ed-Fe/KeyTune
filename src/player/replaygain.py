"""ReplayGain: tocar cada arquivo com o ganho que já vem gravado nas tags dele.

Quem grava o ReplayGain (foobar2000, MusicBrainz Picard, ``rsgain`` e outros)
mede o volume da faixa e do álbum uma vez e guarda o ajuste em decibéis nas tags
(``REPLAYGAIN_TRACK_GAIN``, ``REPLAYGAIN_ALBUM_GAIN`` e, no Opus, ``R128_*``).
Tocar com esse ajuste só muda o volume da faixa inteira: a dinâmica, os
crescendos e as partes quietas ficam como foram gravados.

Quem lê as tags e aplica o ganho é o próprio MPV (opção ``replaygain``); o
KeyTune só escolhe o modo:

- por faixa: cada faixa no mesmo volume, bom para playlists misturadas;
- por álbum: o álbum inteiro sobe ou desce junto, e a diferença entre uma faixa
  calma e uma alta do mesmo disco continua lá. Sem o ganho do álbum, o MPV usa
  o da faixa.

Convivência com a normalização de volume: as duas ajustam o volume, então nunca
agem juntas sobre o mesmo arquivo. Com o ReplayGain ligado, um arquivo que tem
o ganho gravado toca só com ele e a normalização sai da cadeia; um arquivo sem
ReplayGain segue com a normalização, se ela estiver ligada. Quem decide arquivo
a arquivo é o ``MPVPlayer``, quando o MPV termina de abrir a mídia e diz se ela
tem o ganho. Nada aqui depende do wx.
"""

from .i18n import _


REPLAYGAIN_OFF = "off"
REPLAYGAIN_TRACK = "track"
REPLAYGAIN_ALBUM = "album"
REPLAYGAIN_MODES = (REPLAYGAIN_OFF, REPLAYGAIN_TRACK, REPLAYGAIN_ALBUM)
DEFAULT_REPLAYGAIN_MODE = REPLAYGAIN_OFF

# Valor da opção ``replaygain`` do MPV para cada modo.
_MPV_VALUES = {
    REPLAYGAIN_OFF: "no",
    REPLAYGAIN_TRACK: "track",
    REPLAYGAIN_ALBUM: "album",
}


def normalize_replaygain_mode(mode):
    normalized = str(mode or "").strip().lower()
    return normalized if normalized in REPLAYGAIN_MODES else DEFAULT_REPLAYGAIN_MODE


def replaygain_mode_labels():
    return {
        REPLAYGAIN_OFF: _("Desligado"),
        REPLAYGAIN_TRACK: _("Por faixa"),
        REPLAYGAIN_ALBUM: _("Por álbum"),
    }


def replaygain_mode_descriptions():
    return {
        REPLAYGAIN_OFF: _("O ganho gravado nos arquivos é ignorado."),
        REPLAYGAIN_TRACK: _("Cada faixa toca no volume medido para ela."),
        REPLAYGAIN_ALBUM: _("O álbum inteiro sobe ou desce junto, sem mudar a diferença entre as faixas."),
    }


def next_replaygain_mode(mode):
    index = REPLAYGAIN_MODES.index(normalize_replaygain_mode(mode))
    return REPLAYGAIN_MODES[(index + 1) % len(REPLAYGAIN_MODES)]


def mpv_replaygain_value(mode):
    """O valor da opção ``replaygain`` do MPV: ``no``, ``track`` ou ``album``."""
    return _MPV_VALUES[normalize_replaygain_mode(mode)]


def track_list_has_replaygain(track_list):
    """Se a faixa de áudio escolhida em *track_list* (a ``track-list`` do MPV) tem ReplayGain.

    O MPV só aplica o ganho quando há o da faixa (o do álbum, sozinho, não
    basta: sem o da faixa ele ignora os dois), e o põe na entrada da faixa
    como ``replaygain-track-gain``.
    """
    if not isinstance(track_list, (list, tuple)):
        return False
    audio_tracks = [track for track in track_list if isinstance(track, dict) and track.get("type") == "audio"]
    selected = [track for track in audio_tracks if track.get("selected")]
    for track in selected or audio_tracks[:1]:
        if track.get("replaygain-track-gain") is not None:
            return True
    return False


def split_filter_chain(chain):
    """Separa a cadeia ``af`` do MPV nos filtros dela, sem cortar dentro de ``lavfi=[a,b]``."""
    parts = []
    depth = 0
    current = []
    for character in str(chain or ""):
        if character == "[":
            depth += 1
        elif character == "]":
            depth = max(0, depth - 1)
        if character == "," and depth == 0:
            parts.append("".join(current))
            current = []
            continue
        current.append(character)
    if current:
        parts.append("".join(current))
    return [part for part in parts if part]


def remove_filter_from_chain(chain, segment):
    """A cadeia sem o filtro *segment* (comparado inteiro); igual quando ele não está lá."""
    chain = str(chain or "")
    segment = str(segment or "")
    if not segment or segment not in chain:
        return chain
    return ",".join(part for part in split_filter_chain(chain) if part != segment)
