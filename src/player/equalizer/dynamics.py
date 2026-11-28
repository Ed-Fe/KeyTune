"""Compressor de dinâmica: um ajuste só, que vale para todas as abas, com ou sem equalizador.

Fica depois da curva do equalizador na cadeia do MPV. Os valores são do
``acompressor`` do FFmpeg: ``threshold`` e ``makeup`` são lineares
(0,178 ≈ −15 dB; 1,6 ≈ +4 dB).
"""

from ..i18n import _


COMPRESSOR_OFF = "off"
COMPRESSOR_LIGHT = "light"
COMPRESSOR_STRONG = "strong"
COMPRESSOR_NIGHT = "night"
DEFAULT_COMPRESSOR_MODE = COMPRESSOR_OFF
COMPRESSOR_MODES = (COMPRESSOR_OFF, COMPRESSOR_LIGHT, COMPRESSOR_STRONG, COMPRESSOR_NIGHT)

_COMPRESSOR_FILTERS = {
    # Segura só os picos e deixa a música respirar.
    COMPRESSOR_LIGHT: "acompressor=threshold=0.178:ratio=2:attack=20:release=250:knee=6:makeup=1.6",
    # Som denso e alto, como o de uma emissora de rádio.
    COMPRESSOR_STRONG: "acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5",
    # Para ouvir baixo: as partes quietas sobem e as explosões não estouram.
    COMPRESSOR_NIGHT: "acompressor=threshold=0.016:ratio=6:attack=10:release=400:knee=8:makeup=6",
}

_LIMITER = "alimiter=limit=0.97:attack=5:release=50:level=disabled"


def compressor_mode_labels():
    return {
        COMPRESSOR_OFF: _("Desligado"),
        COMPRESSOR_LIGHT: _("Leve"),
        COMPRESSOR_STRONG: _("Forte"),
        COMPRESSOR_NIGHT: _("Modo noturno"),
    }


def compressor_mode_descriptions():
    return {
        COMPRESSOR_OFF: _("O som fica com a dinâmica original da mídia."),
        COMPRESSOR_LIGHT: _("Segura os picos e deixa o volume mais uniforme, sem achatar a música."),
        COMPRESSOR_STRONG: _("Som denso e alto, como o de uma rádio."),
        COMPRESSOR_NIGHT: _("Para ouvir baixo: as partes quietas sobem e as mais altas não estouram."),
    }


def normalize_compressor_mode(mode):
    normalized = str(mode or "").strip().lower()
    return normalized if normalized in COMPRESSOR_MODES else DEFAULT_COMPRESSOR_MODE


def build_mpv_compressor_filter(mode):
    """Filtro do MPV para *mode*; vazio quando o compressor está desligado."""
    compressor = _COMPRESSOR_FILTERS.get(normalize_compressor_mode(mode))
    if not compressor:
        return ""
    # O ganho de compensação pode levar um pico acima do limite; o limiter o corta.
    return f"lavfi=[{compressor},{_LIMITER}]"
