"""Normalização de volume: um ajuste só, que vale para todas as abas, com ou sem equalizador.

Usa o ``dynaudnorm`` (Dynamic Audio Normalizer) do FFmpeg, que funciona em
tempo real: olha um pouco à frente, mede o volume de cada trecho e ajusta o
ganho aos poucos, para que mídias gravadas baixo e alto toquem parecidas.

Por que não o ``loudnorm``: ele foi feito para duas passadas sobre o arquivo
inteiro; em tempo real, reamostra o áudio para 192 kHz e gastou cerca de 20
vezes mais processador que o ``dynaudnorm`` no mesmo trecho.

Parâmetros:

- ``f=100``: o volume é medido em trechos de 100 ms. O filtro entrega o som
  nesses trechos, então eles também decidem de quanto em quanto a posição da
  mídia anda e quanto som passa acelerado quando a fala volta depois de um
  silêncio pulado; com 250 ms, até um quarto de segundo do começo da fala
  poderia passar acelerado.
- ``g=51``: o ganho é suavizado sobre 51 trechos (cerca de 5 s), então ele
  muda devagar e não "bombeia" a música. Metade disso é o quanto o filtro lê
  à frente (cerca de 2,5 s de áudio) antes de o som começar; o padrão do
  filtro, trechos de 500 ms e ``g=31``, leria quase 8 s à frente, demais
  para rádios e streams.
- ``p=0.9``: o pico de cada trecho fica abaixo de 90% da escala, com folga
  para o compressor e o limitador que vêm depois.
- ``m=8``: o ganho máximo é de 8 vezes (cerca de +18 dB), para não levantar
  demais o chiado das partes quase em silêncio.
- ``r=0.2``: alvo de volume médio (RMS) de cerca de −14 dBFS, para que uma
  faixa muito comprimida não fique mais alta que as outras só por ter picos
  baixos.

Fica depois do efeito especial e antes do compressor na cadeia do MPV: o
compressor trabalha sobre um volume já uniforme e o limitador dele continua
sendo o último a agir.
"""

from ..i18n import _


DEFAULT_VOLUME_NORMALIZATION_ENABLED = False

_NORMALIZATION_FILTER = "dynaudnorm=f=100:g=51:p=0.9:m=8:r=0.2"


def volume_normalization_label():
    return _("Normalização de volume")


def volume_normalization_description(enabled):
    if enabled:
        return _("Mídias gravadas baixo e alto tocam com volume parecido.")
    return _("Cada mídia toca com o volume original.")


def build_mpv_normalization_filter(enabled):
    """Filtro do MPV para a normalização; vazio quando ela está desligada."""
    if not enabled:
        return ""
    return f"lavfi=[{_NORMALIZATION_FILTER}]"
