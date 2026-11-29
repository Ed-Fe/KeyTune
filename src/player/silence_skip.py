"""Pular silêncio: o MPV detecta o silêncio e o player passa por ele acelerado.

O ``silencedetect`` do FFmpeg só observa o áudio: deixa o som passar como
está e marca nos metadados do filtro onde um silêncio começou e terminou. O
player lê esses metadados (``af-metadata/<rótulo>``) e, enquanto dura o
silêncio, toca a mídia a ``SKIP_SPEED``. Quando o som volta, a velocidade
volta à escolhida pelo usuário.

Acelerar, em vez de cortar o silêncio com ``silenceremove``, mantém a posição
da mídia certa: o ``silenceremove`` tira amostras do áudio, e o MPV passa a
mostrar uma posição atrasada (num teste, o fim de um arquivo de 10 s com 4 s
de silêncio apareceu como 6,9 s), salva a retomada no ponto errado e
dessincroniza o vídeo.

O detector fica no fim da cadeia de filtros. Filtros que leem à frente,
como a normalização de volume, fazem o MPV processar o começo da cadeia
segundos antes de o som tocar; um detector ali veria o silêncio cedo demais
e aceleraria a fala que ainda está tocando. No fim, o que ele vê é o que
entra logo depois na mudança de velocidade do MPV, e a troca de velocidade
vale a partir dali. Por isso ele vê o som já processado: com a
normalização e o compressor ligados, um chiado de fundo pode subir acima do
limite, e aquela pausa não é pulada.

Este módulo não depende do wx nem do MPV, para poder ser testado sozinho.
"""

from __future__ import annotations


# Rótulo do filtro na cadeia do MPV; é também o nome dos metadados lidos.
SILENCE_DETECT_LABEL = "keytune_silence"
# Abaixo disso (pico de cada amostra) conta como silêncio. Fala e música
# ficam bem acima; o chiado de fundo de uma boa gravação costuma ficar abaixo.
SILENCE_THRESHOLD_DB = -45
# Pausas mais curtas que isso ficam como estão: são o respiro natural da fala.
SILENCE_MIN_DURATION_SECONDS = 0.6
# Velocidade durante o silêncio: o mesmo teto que o player já usa para a
# velocidade escolhida pelo usuário.
SKIP_SPEED = 4.0

_START_KEY = "lavfi.silence_start"
_END_KEY = "lavfi.silence_end"


def build_silence_detect_filter(enabled):
    """Filtro do MPV que marca os silêncios; vazio quando a opção está desligada."""
    if not enabled:
        return ""
    return (
        f"@{SILENCE_DETECT_LABEL}:lavfi=[silencedetect="
        f"n={SILENCE_THRESHOLD_DB}dB:d={SILENCE_MIN_DURATION_SECONDS:g}]"
    )


def chain_has_silence_detect(filter_chain):
    return f"@{SILENCE_DETECT_LABEL}:" in str(filter_chain or "")


def _as_seconds(value):
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def metadata_says_silence(metadata):
    """``True`` quando os metadados do ``silencedetect`` indicam um silêncio em curso.

    O MPV guarda as chaves do último relatório: depois do fim de um silêncio
    e do começo do seguinte, ``silence_end`` ainda é o do anterior. Por isso
    o silêncio está em curso quando o começo é mais novo que o fim.
    """
    if not isinstance(metadata, dict):
        return False
    start = _as_seconds(metadata.get(_START_KEY))
    if start is None:
        return False
    end = _as_seconds(metadata.get(_END_KEY))
    return end is None or end < start


def playback_speed(base_rate, in_silence):
    """Velocidade a aplicar: a do usuário, ou ``SKIP_SPEED`` durante o silêncio."""
    base_rate = float(base_rate)
    if in_silence:
        return max(base_rate, SKIP_SPEED)
    return base_rate


class SilenceTracker:
    """Decide, a partir dos metadados do filtro, se o player está num silêncio.

    Depois de um salto ou de uma nova mídia, o MPV pode devolver os metadados
    do trecho anterior (um silêncio que começou e ainda "não terminou"). Se o
    player acreditasse neles, aceleraria o som que vem depois do salto. Então,
    a cada salto, os metadados daquele momento viram a referência e só um
    relatório diferente dela conta. Se o mesmo silêncio for detectado de novo
    com os mesmos tempos, ele toca normal uma vez; os seguintes são pulados.
    """

    def __init__(self):
        self.enabled = False
        self.suspended = False
        # Segurado perto do fim de uma faixa que vai ter crossfade ou mistura
        # do AutoDJ: a 4x a transição começaria tarde ou nem começaria.
        self.held = False
        self.in_silence = False
        self._last_metadata = None
        self._stale_metadata = None

    def _evaluate(self, metadata):
        if not self.enabled or self.suspended or self.held:
            return False
        if metadata is None or metadata == self._stale_metadata:
            return False
        return metadata_says_silence(metadata)

    def feed(self, metadata):
        """Registra novos metadados; devolve ``True`` quando o estado mudou."""
        if metadata is not None:
            self._last_metadata = metadata
        return self._set_in_silence(self._evaluate(metadata))

    def mark_discontinuity(self):
        """Salto ou nova mídia: os metadados de agora são velhos; devolve ``True`` se o estado mudou."""
        self._stale_metadata = self._last_metadata
        return self._set_in_silence(False)

    def set_enabled(self, enabled):
        enabled = bool(enabled)
        if enabled == self.enabled:
            return False
        self.enabled = enabled
        if enabled:
            # Os metadados de antes de ligar não valem.
            self._stale_metadata = self._last_metadata
        return self._set_in_silence(False) if not enabled else False

    def set_suspended(self, suspended):
        self.suspended = bool(suspended)
        if self.suspended:
            return self._set_in_silence(False)
        return False

    def set_held(self, held):
        """Segura o pular silêncio até a próxima mídia; devolve ``True`` se o estado mudou."""
        held = bool(held)
        if held == self.held:
            return False
        self.held = held
        if held:
            return self._set_in_silence(False)
        # Ao soltar, o silêncio em curso só volta a contar no próximo relatório.
        self._stale_metadata = self._last_metadata
        return False

    def start_new_media(self):
        """Nova mídia: solta o que segurava a faixa anterior; devolve ``True`` se o estado mudou."""
        self.held = False
        return self.mark_discontinuity()

    def _set_in_silence(self, in_silence):
        in_silence = bool(in_silence)
        if in_silence == self.in_silence:
            return False
        self.in_silence = in_silence
        return True
