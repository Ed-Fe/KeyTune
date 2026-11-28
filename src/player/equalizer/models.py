import ast
import re
import uuid
from dataclasses import dataclass, field

from ..i18n import _


EQUALIZER_SCREEN_ID = "equalizer"
EQUALIZER_GAIN_MIN_DB = -12.0
EQUALIZER_GAIN_MAX_DB = 12.0
DEFAULT_EQUALIZER_PRESET_KEY = "flat"
DEFAULT_EQUALIZER_PRESET_ID = f"builtin:{DEFAULT_EQUALIZER_PRESET_KEY}"
DEFAULT_EQUALIZER_PREAMP_DB = 0.0
FALLBACK_EQUALIZER_FREQUENCIES_HZ = [60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0]
PRESET_SOURCE_BUILTIN = "builtin"
PRESET_SOURCE_CUSTOM = "custom"


BUILTIN_PRESET_LABELS = {
    "flat": _("Padrão"),
    "classical": _("Clássico"),
    "club": _("Club"),
    "dance": _("Dance"),
    "fullbass": _("Graves profundos"),
    "fullbasstreble": _("Graves e agudos"),
    "fulltreble": _("Agudos realçados"),
    "headphones": _("Fones de ouvido"),
    "largehall": _("Sala ampla"),
    "live": _("Ao vivo"),
    "party": _("Festa"),
    "pop": _("Pop"),
    "reggae": _("Reggae"),
    "rock": _("Rock"),
    "ska": _("Ska"),
    "soft": _("Suave"),
    "softrock": _("Rock suave"),
    "techno": _("Techno"),
    "fmradio": _("Rádio FM"),
    "fmradiowarm": _("Rádio FM encorpado"),
    "amradio": _("Rádio AM"),
    "telephone": _("Telefone"),
    "vinyl": _("Vinil antigo"),
    "neighborparty": _("Festa no vizinho"),
    "carsound": _("Som automotivo"),
    "8bit": _("8 bits"),
}

# Presets escondidos até o código Konami ser digitado na janela principal.
SECRET_PRESET_KEYS = frozenset({"8bit"})

BUILTIN_PRESET_DESCRIPTIONS = {
    "flat": _("Curva neutra, útil para manter o som original da mídia."),
    "classical": _("Realça definição e brilho sem exagerar nos graves."),
    "club": _("Empurra graves e agudos para uma escuta mais animada."),
    "dance": _("Dá mais impacto ao grave e mais brilho ao topo."),
    "fullbass": _("Prioriza subgraves e graves para dar mais peso à batida."),
    "fullbasstreble": _("Curva em V com graves fortes e agudos brilhantes."),
    "fulltreble": _("Destaca detalhes, pratos, vozes e brilho geral."),
    "headphones": _("Equilíbrio pensado para fones com sensação de clareza."),
    "largehall": _("Cria uma sensação mais aberta e ampla no som."),
    "live": _("Tenta trazer presença de palco e mais ambiência."),
    "party": _("Curva divertida para volumes casuais e músicas animadas."),
    "pop": _("Favorece voz, brilho e graves limpos para pop moderno."),
    "reggae": _("Dá mais corpo aos graves com médios mais relaxados."),
    "rock": _("Realça ataque de guitarras, caixa e presença geral."),
    "ska": _("Mantém baixo firme com médios e agudos vivos."),
    "soft": _("Escuta suave para reduzir agressividade em faixas brilhantes."),
    "softrock": _("Mistura equilíbrio com leve presença de voz e brilho."),
    "techno": _("Enfatiza batida, subgrave e brilho eletrônico."),
    "fmradio": _(
        "Imita o som de uma rádio FM: corta o extremo dos graves e dos agudos, "
        "realça grave e presença e comprime a música para soar alta e constante."
    ),
    "fmradiowarm": _(
        "Rádio FM mais suave: a mesma faixa de frequências, com compressão leve "
        "que preserva a batida e mais corpo nos graves e médios graves."
    ),
    "amradio": _("Rádio AM antiga: som mono, fino e abafado, só com os médios."),
    "telephone": _("Como se a música tocasse do outro lado da linha."),
    "vinyl": _("Som quente de disco antigo, com graves cheios e sem o brilho do topo."),
    "neighborparty": _("A música abafada atrás da parede, como a festa do vizinho."),
    "carsound": _("Grave exagerado de carro de som, com a música comprimida."),
    "8bit": _("Segredo da KeyTune FM 87.9: a música como num videogame antigo."),
}

BUILTIN_PRESET_TABLE = {
    "flat": {
        "preamp_db": 0.0,
        "band_gains_db": [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    },
    "classical": {
        "preamp_db": -1.0,
        "band_gains_db": [-1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0, 1.5, 1.0, 0.5],
    },
    "club": {
        "preamp_db": -1.5,
        "band_gains_db": [3.0, 2.5, 1.0, 0.0, -0.5, 0.5, 2.0, 2.5, 2.0, 1.0],
    },
    "dance": {
        "preamp_db": -2.0,
        "band_gains_db": [3.5, 3.0, 1.0, -0.5, -1.0, 0.0, 2.0, 3.0, 2.5, 1.5],
    },
    "fullbass": {
        "preamp_db": -2.0,
        "band_gains_db": [4.0, 3.0, 1.5, 0.0, -1.0, -1.5, -2.0, -2.5, -2.0, -1.5],
    },
    "fullbasstreble": {
        "preamp_db": -1.5,
        "band_gains_db": [3.0, 2.0, 0.5, -1.0, -1.5, -0.5, 1.5, 3.0, 2.5, 2.0],
    },
    "fulltreble": {
        "preamp_db": -2.0,
        "band_gains_db": [-2.5, -2.0, -1.5, -0.5, 0.5, 1.5, 3.0, 4.0, 3.5, 3.0],
    },
    "headphones": {
        "preamp_db": -1.5,
        "band_gains_db": [1.5, 1.0, 0.0, -0.5, 0.0, 1.0, 2.0, 2.5, 2.0, 1.5],
    },
    "largehall": {
        "preamp_db": -1.0,
        "band_gains_db": [2.0, 1.5, 0.5, -0.5, -1.0, 0.5, 1.5, 2.0, 1.5, 1.0],
    },
    "live": {
        "preamp_db": -1.0,
        "band_gains_db": [1.0, 0.5, 0.0, 0.5, 1.0, 1.5, 1.5, 1.0, 0.5, 0.0],
    },
    "party": {
        "preamp_db": -2.0,
        "band_gains_db": [3.0, 2.5, 0.5, -0.5, -1.0, 0.0, 1.0, 3.0, 2.5, 1.5],
    },
    "pop": {
        "preamp_db": -1.0,
        "band_gains_db": [1.5, 1.0, 0.0, -0.5, 0.5, 1.5, 1.0, 1.0, 0.5, 0.0],
    },
    "reggae": {
        "preamp_db": -1.5,
        "band_gains_db": [3.0, 2.5, 1.0, -0.5, -1.0, 0.0, 0.5, 1.0, 0.5, 0.0],
    },
    "rock": {
        "preamp_db": -1.5,
        "band_gains_db": [2.0, 1.0, -0.5, -1.5, -0.5, 1.5, 2.5, 2.0, 1.5, 1.0],
    },
    "ska": {
        "preamp_db": -1.0,
        "band_gains_db": [1.5, 1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 2.0, 1.5, 1.0],
    },
    "soft": {
        "preamp_db": -0.5,
        "band_gains_db": [1.0, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0],
    },
    "softrock": {
        "preamp_db": -1.0,
        "band_gains_db": [1.5, 1.0, 0.5, 0.0, 0.0, 1.0, 1.5, 1.5, 1.0, 0.5],
    },
    "techno": {
        "preamp_db": -2.0,
        "band_gains_db": [4.0, 3.0, 1.0, -1.0, -1.0, 0.5, 2.5, 3.5, 3.0, 1.5],
    },
    # Os presets de rádio FM vão além da curva: limitam a faixa como uma
    # transmissão FM (cerca de 40 Hz a 15 kHz) e comprimem a dinâmica como o
    # processador de áudio de uma emissora. Valores do acompressor do FFmpeg:
    # threshold e makeup são lineares (0,089 ≈ −21 dB; 2,8 ≈ +9 dB).
    "fmradio": {
        "preamp_db": -2.0,
        "band_gains_db": [3.0, 2.0, -1.0, -1.5, 0.0, 2.0, 3.0, 1.5, -2.0, -4.0],
        "pre_filters": ("highpass=f=40", "lowpass=f=15000"),
        "post_filters": ("acompressor=threshold=0.089:ratio=4:attack=5:release=60:knee=4:makeup=2.8",),
    },
    # Variante encorpada: ataque lento deixa passar o golpe da batida, a razão
    # menor evita o som "achatado" e a curva puxa mais graves e médios graves.
    "fmradiowarm": {
        "preamp_db": -2.0,
        "band_gains_db": [3.5, 3.0, 1.5, 0.0, -0.5, 0.5, 1.0, 0.5, -1.5, -3.0],
        "pre_filters": ("highpass=f=30", "lowpass=f=15000"),
        "post_filters": ("acompressor=threshold=0.125:ratio=2.5:attack=25:release=250:knee=6:makeup=2",),
    },
    # Ambientes: a curva só dá o tempero; quem faz o som são os filtros de
    # faixa (dois em série para um corte mais íngreme) e a mistura em mono.
    "amradio": {
        "preamp_db": -2.0,
        "band_gains_db": [-4.0, -2.0, 0.0, 2.0, 3.0, 2.0, -2.0, -4.0, -4.0, -4.0],
        "pre_filters": ("highpass=f=150", "highpass=f=150", "lowpass=f=4500", "lowpass=f=4500", "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1"),
        "post_filters": ("acompressor=threshold=0.1:ratio=4:attack=5:release=100:knee=4:makeup=2.5",),
    },
    "telephone": {
        "preamp_db": -2.0,
        "band_gains_db": [-4.0, -4.0, -2.0, 2.0, 4.0, 2.0, -4.0, -4.0, -4.0, -4.0],
        "pre_filters": ("highpass=f=300", "highpass=f=300", "lowpass=f=3400", "lowpass=f=3400", "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1"),
        "post_filters": ("acompressor=threshold=0.1:ratio=3:attack=5:release=100:knee=4:makeup=2",),
    },
    "vinyl": {
        "preamp_db": -1.5,
        "band_gains_db": [1.0, 2.0, 1.5, 0.5, 0.0, -0.5, -1.5, -3.0, -4.0, -4.0],
        # Sem vibrato: o do FFmpeg solta picos sem limite em sons sustentados,
        # o que soava como mau contato na caixa de som.
        "pre_filters": ("highpass=f=40", "lowpass=f=9000"),
    },
    "neighborparty": {
        "preamp_db": -4.0,
        "band_gains_db": [3.0, 2.0, 0.0, -2.0, -4.0, -4.0, -4.0, -4.0, -4.0, -4.0],
        "pre_filters": ("lowpass=f=350", "lowpass=f=350", "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1"),
        "post_filters": ("aecho=0.8:0.6:45:0.35",),
    },
    "carsound": {
        "preamp_db": -3.0,
        "band_gains_db": [4.0, 3.0, 0.0, -2.0, -1.5, 0.0, 1.0, 1.5, 1.0, 0.0],
        "pre_filters": ("bass=g=8:f=70:w=0.8",),
        "post_filters": ("acompressor=threshold=0.1:ratio=4:attack=10:release=150:knee=4:makeup=2",),
    },
    # Poucos bits e amostras repetidas: o chiado áspero dos consoles antigos.
    "8bit": {
        "preamp_db": -1.0,
        "band_gains_db": [-2.0, 0.0, 1.0, 2.0, 2.0, 2.0, 1.0, -1.0, -3.0, -4.0],
        "pre_filters": ("acrusher=bits=6:samples=6:mix=1:mode=lin:aa=0.3",),
    },
}


@dataclass
class EqualizerPreset:
    preset_id: str
    name: str
    preamp_db: float = DEFAULT_EQUALIZER_PREAMP_DB
    band_gains_db: list[float] = field(default_factory=list)
    source: str = PRESET_SOURCE_CUSTOM
    builtin_key: str | None = None
    description: str = ""
    # Filtros extras de presets embutidos (faixa e dinâmica); não são salvos
    # em presets personalizados, que guardam só pré-amplificação e bandas.
    pre_filters: tuple[str, ...] = ()
    post_filters: tuple[str, ...] = ()

    @property
    def is_builtin(self):
        return self.source == PRESET_SOURCE_BUILTIN

    def to_dict(self):
        return {
            "id": self.preset_id,
            "name": self.name,
            "preamp_db": self.preamp_db,
            "band_gains_db": list(self.band_gains_db),
        }

    @classmethod
    def from_dict(cls, data, *, fallback_band_count=None):
        preset_name = str(data.get("name") or _("Preset personalizado")).strip() or _("Preset personalizado")
        preset_id = str(data.get("id") or "").strip()
        if not preset_id.startswith(f"{PRESET_SOURCE_CUSTOM}:"):
            preset_id = generate_custom_preset_id()

        raw_bands = data.get("band_gains_db")
        if not isinstance(raw_bands, list):
            raw_bands = []

        band_count = len(raw_bands)
        if fallback_band_count is not None and fallback_band_count > 0:
            band_count = fallback_band_count
        elif band_count <= 0:
            band_count = len(FALLBACK_EQUALIZER_FREQUENCIES_HZ)

        return cls(
            preset_id=preset_id,
            name=preset_name,
            preamp_db=clamp_gain_db(data.get("preamp_db", DEFAULT_EQUALIZER_PREAMP_DB)),
            band_gains_db=normalize_band_gains(raw_bands, expected_count=band_count),
            source=PRESET_SOURCE_CUSTOM,
        )


@dataclass
class EqualizerCatalog:
    band_frequencies_hz: list[float] = field(default_factory=list)
    builtin_presets: list[EqualizerPreset] = field(default_factory=list)

    @property
    def supported(self):
        return bool(self.band_frequencies_hz and self.builtin_presets)


def generate_custom_preset_id():
    return f"{PRESET_SOURCE_CUSTOM}:{uuid.uuid4()}"


def normalize_equalizer_text(value):
    if isinstance(value, (bytes, bytearray)):
        return bytes(value).decode("utf-8", errors="replace")

    text = str(value or "")
    if len(text) >= 3 and text[0] in ("b", "B") and text[1] in ("'", '"') and text[-1] == text[1]:
        try:
            literal_value = ast.literal_eval(text)
        except (SyntaxError, ValueError):
            literal_value = None

        if isinstance(literal_value, (bytes, bytearray)):
            return bytes(literal_value).decode("utf-8", errors="replace")

    return text


def normalize_builtin_preset_key(preset_key):
    normalized_key = normalize_equalizer_text(preset_key).strip().lower()
    return re.sub(r"[^a-z0-9]+", "", normalized_key)


def build_builtin_preset_id(preset_key):
    normalized_key = normalize_builtin_preset_key(preset_key)
    return f"{PRESET_SOURCE_BUILTIN}:{normalized_key}"


def normalize_equalizer_preset_id(preset_id):
    normalized_preset_id = str(preset_id or "").strip()
    if not normalized_preset_id.startswith(f"{PRESET_SOURCE_BUILTIN}:"):
        return normalized_preset_id

    _source, raw_key = normalized_preset_id.split(":", 1)
    return build_builtin_preset_id(raw_key)


def clamp_gain_db(value):
    try:
        numeric_value = float(value)
    except (TypeError, ValueError):
        numeric_value = DEFAULT_EQUALIZER_PREAMP_DB

    return max(EQUALIZER_GAIN_MIN_DB, min(EQUALIZER_GAIN_MAX_DB, round(numeric_value, 1)))


def normalize_band_gains(values, *, expected_count):
    normalized_values = []
    if isinstance(values, list):
        normalized_values = [clamp_gain_db(value) for value in values]

    if expected_count <= 0:
        return normalized_values

    if len(normalized_values) < expected_count:
        normalized_values.extend([0.0] * (expected_count - len(normalized_values)))
    elif len(normalized_values) > expected_count:
        normalized_values = normalized_values[:expected_count]

    return normalized_values


def normalize_custom_presets(custom_presets, *, expected_band_count):
    normalized_presets = []
    for preset in custom_presets or []:
        if not isinstance(preset, EqualizerPreset):
            continue

        normalized_presets.append(
            EqualizerPreset(
                preset_id=preset.preset_id if preset.preset_id.startswith(f"{PRESET_SOURCE_CUSTOM}:") else generate_custom_preset_id(),
                name=preset.name,
                preamp_db=clamp_gain_db(preset.preamp_db),
                band_gains_db=normalize_band_gains(preset.band_gains_db, expected_count=expected_band_count),
                source=PRESET_SOURCE_CUSTOM,
                description=preset.description,
            )
        )

    return normalized_presets


def create_custom_preset(name, preamp_db, band_gains_db, *, preset_id=None):
    normalized_name = str(name or "").strip() or _("Preset personalizado")
    normalized_bands = normalize_band_gains(
        list(band_gains_db or []),
        expected_count=len(list(band_gains_db or [])) or len(FALLBACK_EQUALIZER_FREQUENCIES_HZ),
    )
    return EqualizerPreset(
        preset_id=preset_id or generate_custom_preset_id(),
        name=normalized_name,
        preamp_db=clamp_gain_db(preamp_db),
        band_gains_db=normalized_bands,
        source=PRESET_SOURCE_CUSTOM,
    )


def format_frequency_label(frequency_hz):
    try:
        numeric_frequency = float(frequency_hz)
    except (TypeError, ValueError):
        return _("Frequência")

    if numeric_frequency >= 1000:
        rounded_khz = numeric_frequency / 1000
        if rounded_khz.is_integer():
            return f"{int(rounded_khz)} kHz"
        return f"{rounded_khz:.1f} kHz"

    if numeric_frequency.is_integer():
        return f"{int(numeric_frequency)} Hz"
    return f"{numeric_frequency:.0f} Hz"
