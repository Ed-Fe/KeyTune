"""Efeitos especiais: um de cada vez, para todas as abas, com ou sem equalizador.

Ficam depois da curva do equalizador e antes do compressor na cadeia do MPV.
"""

from ..i18n import _
from .spatial import build_8d_graph


EFFECT_NONE = "none"
EFFECT_8D = "8d"
EFFECT_CONCERT_HALL = "hall"
DEFAULT_EFFECT = EFFECT_NONE
EFFECTS = (EFFECT_NONE, EFFECT_8D, EFFECT_CONCERT_HALL)

# Efeitos passados ao MPV como um grafo inteiro, e não uma fila de filtros.
_EFFECT_GRAPHS = {
    EFFECT_8D: build_8d_graph(),
}

_EFFECT_FILTERS = {
    # Três reflexões que somem aos poucos, como num salão de show.
    EFFECT_CONCERT_HALL: ("aecho=0.8:0.85:60|90|130:0.35|0.25|0.15",),
}


def effect_labels():
    return {
        EFFECT_NONE: _("Nenhum"),
        EFFECT_8D: _("Áudio 8D"),
        EFFECT_CONCERT_HALL: _("Salão de show"),
    }


def effect_descriptions():
    return {
        EFFECT_NONE: _("Sem efeito especial."),
        EFFECT_8D: _("O som dá a volta na cabeça: frente, direita, trás e esquerda. Use fone de ouvido."),
        EFFECT_CONCERT_HALL: _("Eco de salão grande, como num show ao vivo."),
    }


def normalize_effect(effect):
    normalized = str(effect or "").strip().lower()
    return normalized if normalized in EFFECTS else DEFAULT_EFFECT


def build_mpv_effect_filter(effect):
    """Filtro do MPV para *effect*; vazio sem efeito."""
    effect = normalize_effect(effect)
    graph = _EFFECT_GRAPHS.get(effect)
    if graph:
        # Os colchetes e o ";" do grafo confundiriam a lista de filtros do
        # MPV; o prefixo %tamanho% passa o texto inteiro sem interpretar.
        return f"lavfi=graph=%{len(graph.encode('utf-8'))}%{graph}"
    filters = _EFFECT_FILTERS.get(effect)
    if not filters:
        return ""
    return f"lavfi=[{','.join(filters)}]"
