"""Idiomas das rádios: junta as grafias do diretório num idioma só.

No Radio Browser o idioma é texto livre, escrito por quem cadastrou a rádio.
O mesmo idioma aparece como "portuguese", "brazilian portuguese", "português",
"pt-br" e até como o nome de um país ("brasil"). Aqui cada grafia vira um código
de idioma (ISO 639) e cada código, um nome legível no idioma da interface. O que
não dá para reconhecer fica como o diretório escreveu, num grupo próprio.
"""

import re
import unicodedata
from dataclasses import dataclass

from ..i18n import _


@dataclass(frozen=True)
class RadioLanguageVariant:
    """Uma grafia do idioma no diretório e quantas rádios a usam."""

    name: str
    station_count: int = 0


@dataclass(frozen=True)
class RadioLanguageGroup:
    """Um idioma da lista: o nome legível e todas as grafias que o diretório usa para ele."""

    key: str
    title: str
    variants: tuple = ()

    @property
    def station_count(self):
        # Uma rádio com duas grafias do mesmo idioma conta duas vezes; é uma estimativa.
        return sum(variant.station_count for variant in self.variants)

    @property
    def station_count_is_estimate(self):
        return len(self.variants) > 1

    @property
    def variant_names(self):
        return tuple(variant.name for variant in self.variants)


def _language_titles():
    """Nome de cada idioma reconhecido, no idioma da interface."""
    return {
        "af": _("Africâner"),
        "am": _("Amárico"),
        "ar": _("Árabe"),
        "az": _("Azerbaijano"),
        "be": _("Bielorrusso"),
        "bg": _("Búlgaro"),
        "bn": _("Bengali"),
        "bs": _("Bósnio"),
        "ca": _("Catalão"),
        "cs": _("Tcheco"),
        "cy": _("Galês"),
        "da": _("Dinamarquês"),
        "de": _("Alemão"),
        "el": _("Grego"),
        "en": _("Inglês"),
        "eo": _("Esperanto"),
        "es": _("Espanhol"),
        "et": _("Estoniano"),
        "eu": _("Basco"),
        "fa": _("Persa"),
        "fi": _("Finlandês"),
        "fil": _("Filipino"),
        "fr": _("Francês"),
        "fy": _("Frísio"),
        "ga": _("Irlandês"),
        "gl": _("Galego"),
        "gn": _("Guarani"),
        "gsw": _("Alemão suíço"),
        "he": _("Hebraico"),
        "hi": _("Hindi"),
        "hr": _("Croata"),
        "ht": _("Crioulo haitiano"),
        "hu": _("Húngaro"),
        "hy": _("Armênio"),
        "id": _("Indonésio"),
        "is": _("Islandês"),
        "it": _("Italiano"),
        "ja": _("Japonês"),
        "ka": _("Georgiano"),
        "kk": _("Cazaque"),
        "km": _("Khmer"),
        "ko": _("Coreano"),
        "ku": _("Curdo"),
        "la": _("Latim"),
        "lb": _("Luxemburguês"),
        "lt": _("Lituano"),
        "lv": _("Letão"),
        "mk": _("Macedônio"),
        "ml": _("Malaiala"),
        "mn": _("Mongol"),
        "mr": _("Marati"),
        "ms": _("Malaio"),
        "mt": _("Maltês"),
        "nds": _("Baixo-alemão"),
        "ne": _("Nepalês"),
        "nl": _("Holandês"),
        "no": _("Norueguês"),
        "oc": _("Occitano"),
        "pa": _("Punjabi"),
        "pl": _("Polonês"),
        "ps": _("Pashto"),
        "pt": _("Português"),
        "qu": _("Quíchua"),
        "ro": _("Romeno"),
        "ru": _("Russo"),
        "si": _("Cingalês"),
        "sk": _("Eslovaco"),
        "sl": _("Esloveno"),
        "so": _("Somali"),
        "sq": _("Albanês"),
        "sr": _("Sérvio"),
        "sv": _("Sueco"),
        "sw": _("Suaíli"),
        "ta": _("Tâmil"),
        "te": _("Telugo"),
        "th": _("Tailandês"),
        "tr": _("Turco"),
        "uk": _("Ucraniano"),
        "ur": _("Urdu"),
        "uz": _("Uzbeque"),
        "vi": _("Vietnamita"),
        "yue": _("Cantonês"),
        "zh": _("Chinês"),
    }


# Palavras (sem acento e em minúsculas) que o diretório usa para cada idioma:
# o nome em inglês, o nome no próprio idioma, em português e grafias comuns.
_LANGUAGE_WORDS = {
    "af": ("afrikaans", "africaner", "afrikaner"),
    "am": ("amharic", "amarico"),
    "ar": ("arabic", "arabe", "arab", "arabi", "arabish"),
    "az": ("azerbaijani", "azeri", "azerbaijano", "azerbaycan"),
    "be": ("belarusian", "byelorussian", "bielorrusso"),
    "bg": ("bulgarian", "bulgaro", "balgarski"),
    "bn": ("bengali", "bangla"),
    "bs": ("bosnian", "bosnio", "bosanski"),
    "ca": ("catalan", "catala", "catalao", "valencian"),
    "cs": ("czech", "cestina", "tcheco", "checo"),
    "cy": ("welsh", "cymraeg", "gales"),
    "da": ("danish", "dansk", "dinamarques"),
    "de": ("german", "deutsch", "alemao", "aleman"),
    "el": ("greek", "ellinika", "grego", "griego"),
    "en": ("english", "ingles", "inglese", "englisch", "anglais", "eng", "engish", "englsh"),
    "eo": ("esperanto",),
    "es": ("spanish", "espanol", "espanhol", "castellano", "castilian", "castelhano", "spansk"),
    "et": ("estonian", "eesti", "estoniano"),
    "eu": ("basque", "euskara", "euskera", "basco", "vasco"),
    "fa": ("persian", "farsi", "persa", "dari"),
    "fi": ("finnish", "suomi", "finlandes"),
    "fil": ("filipino", "tagalog", "pilipino"),
    "fr": ("french", "francais", "frances", "francese", "franzosisch"),
    "fy": ("frisian", "frysk", "frisio"),
    "ga": ("irish", "gaeilge", "irlandes"),
    "gl": ("galician", "galego", "gallego"),
    "gn": ("guarani",),
    "gsw": ("schweizerdeutsch",),
    "he": ("hebrew", "ivrit", "hebraico", "hebreo"),
    "hi": ("hindi",),
    "hr": ("croatian", "hrvatski", "croata"),
    "ht": ("haitian", "kreyol"),
    "hu": ("hungarian", "magyar", "hungaro"),
    "hy": ("armenian", "armenio", "hayeren"),
    "id": ("indonesian", "indonesio"),
    "is": ("icelandic", "islenska", "islandes"),
    "it": ("italian", "italiano", "italiana"),
    "ja": ("japanese", "nihongo", "japones"),
    "ka": ("georgian", "georgiano", "kartuli"),
    "kk": ("kazakh", "cazaque"),
    "km": ("khmer", "cambodian"),
    "ko": ("korean", "coreano", "hangul"),
    "ku": ("kurdish", "kurdi", "curdo", "kurmanji", "sorani"),
    "la": ("latim",),
    "lb": ("luxembourgish", "letzebuergesch", "luxemburgues"),
    "lt": ("lithuanian", "lietuviu", "lituano"),
    "lv": ("latvian", "latviesu", "letao"),
    "mk": ("macedonian", "makedonski", "macedonio"),
    "ml": ("malayalam",),
    "mn": ("mongolian", "mongol"),
    "mr": ("marathi",),
    "ms": ("malay", "melayu", "malaio"),
    "mt": ("maltese", "malti", "maltes"),
    "nds": ("plattdeutsch", "plattdutsch"),
    "ne": ("nepali", "nepales"),
    "nl": ("dutch", "nederlands", "holandes", "flemish", "vlaams", "neerlandes"),
    "no": ("norwegian", "norsk", "noruegues", "bokmal", "nynorsk"),
    "oc": ("occitan", "occitano"),
    "pa": ("punjabi", "panjabi"),
    "pl": ("polish", "polski", "polones", "polaco"),
    "ps": ("pashto", "pushto"),
    "pt": ("portuguese", "portugues", "portugese", "portuguesa"),
    "qu": ("quechua", "quichua"),
    "ro": ("romanian", "romana", "romeno", "rumano", "moldovan"),
    "ru": ("russian", "russkiy", "russo", "ruso", "russkij"),
    "si": ("sinhala", "sinhalese"),
    "sk": ("slovak", "slovencina", "eslovaco"),
    "sl": ("slovenian", "slovene", "slovenscina", "esloveno"),
    "so": ("somali",),
    "sq": ("albanian", "shqip", "albanes"),
    "sr": ("serbian", "srpski", "servio"),
    "sv": ("swedish", "svenska", "sueco"),
    "sw": ("swahili", "kiswahili", "suaili"),
    "ta": ("tamil",),
    "te": ("telugu",),
    "th": ("thai", "tailandes"),
    "tr": ("turkish", "turkce", "turco"),
    "uk": ("ukrainian", "ukrainska", "ucraniano"),
    "ur": ("urdu",),
    "uz": ("uzbek", "uzbeque"),
    "vi": ("vietnamese", "vietnamita"),
    "yue": ("cantonese", "cantones"),
    "zh": ("chinese", "mandarin", "chines", "putonghua", "zhongwen"),
}

# Grafias de duas palavras que não se resolvem palavra por palavra.
_LANGUAGE_PHRASES = {
    "swiss german": "gsw",
    "low german": "nds",
    "schweizer deutsch": "gsw",
    "latin language": "la",
    "classical latin": "la",
}

# Países e gentílicos que o diretório às vezes põe no lugar do idioma. Só valem
# quando nenhuma outra palavra da grafia nomeia um idioma: "brazilian portuguese"
# é português pela palavra "portuguese", e "spanish brasil" continua só espanhol.
_PLACE_WORDS = {
    "brazilian": "pt",
    "brasileiro": "pt",
    "brasileira": "pt",
    "brasil": "pt",
    "brazil": "pt",
    "portugal": "pt",
    "indonesia": "id",
    "kazakhstan": "kk",
}

# Códigos que o diretório usa sozinhos ("pt", "pt-br", "por") e que não são o de dois letras.
_CODE_ALIASES = {
    "fil": "fil",
    "gsw": "gsw",
    "nds": "nds",
    "yue": "yue",
    "iw": "he",
    "in": "id",
    "nb": "no",
    "nn": "no",
    "tl": "fil",
    "eng": "en",
    "por": "pt",
    "spa": "es",
    "fra": "fr",
    "fre": "fr",
    "deu": "de",
    "ger": "de",
    "ita": "it",
    "rus": "ru",
    "ara": "ar",
    "zho": "zh",
    "chi": "zh",
    "jpn": "ja",
    "nld": "nl",
    "dut": "nl",
    "pol": "pl",
    "tur": "tr",
    "ell": "el",
    "gre": "el",
}

_CODE_PATTERN = re.compile(r"^([a-z]{2,3})(?:[-_][a-z0-9]{2,4})?$")
_WORD_TO_CODE = {word: code for code, words in _LANGUAGE_WORDS.items() for word in words}


def _plain(text):
    """Sem acentos, em minúsculas e com espaços simples."""
    decomposed = unicodedata.normalize("NFKD", str(text or ""))
    without_marks = "".join(char for char in decomposed if not unicodedata.combining(char))
    return " ".join(without_marks.casefold().split())


def _known_code(code):
    code = _CODE_ALIASES.get(code, code)
    return code if code in _LANGUAGE_WORDS else ""


def language_codes_for(name, iso_639=""):
    """Os idiomas que a grafia *name* nomeia, na ordem em que aparecem.

    Uma grafia como "portuguese/english" nomeia dois. Sem nenhum reconhecido,
    vale o ``iso_639`` que o diretório deu, se ele for conhecido; senão, nada.
    """
    plain_name = _plain(name)
    code_match = _CODE_PATTERN.match(plain_name)
    if code_match:
        code = _known_code(code_match.group(1))
        if code:
            return (code,)

    codes = []
    for phrase, code in _LANGUAGE_PHRASES.items():
        if phrase in plain_name:
            # As palavras da expressão não contam de novo: "swiss german" não é alemão também.
            plain_name = plain_name.replace(phrase, " ")
            if code not in codes:
                codes.append(code)
    words = re.split(r"[^a-z]+", plain_name)
    for word in words:
        code = _WORD_TO_CODE.get(word)
        if code and code not in codes:
            codes.append(code)
    if not codes:
        for word in words:
            code = _PLACE_WORDS.get(word)
            if code and code not in codes:
                codes.append(code)
    if codes:
        return tuple(codes)

    fallback = _known_code(_plain(iso_639))
    return (fallback,) if fallback else ()


def language_title(code, titles=None):
    """*titles* é o dicionário já montado, para quem pede muitos nomes de uma vez."""
    return (titles if titles is not None else _language_titles()).get(code, "")


def _unknown_title(name):
    text = " ".join(str(name or "").split())
    return text[:1].upper() + text[1:]


def group_radio_languages(entries):
    """Junta as entradas de ``/json/languages`` num grupo por idioma.

    Cada entrada é um dicionário com ``name``, ``iso_639`` e ``stationcount``.
    A grafia que nomeia dois idiomas entra nos dois. Os grupos saem do que tem
    mais rádios para o que tem menos; no empate, em ordem alfabética.
    """
    titles = _language_titles()
    groups = {}
    order = []

    def add(key, title, variant):
        group = groups.get(key)
        if group is None:
            groups[key] = (title, [variant])
            order.append(key)
            return
        if variant.name not in (known.name for known in group[1]):
            group[1].append(variant)

    for entry in entries or ():
        if not isinstance(entry, dict):
            continue
        # O nome vai como veio (sem as pontas) para a busca exata do diretório;
        # espaços repetidos no meio fariam a busca não achar nada.
        name = str(entry.get("name") or "").strip()
        if not name:
            continue
        try:
            count = max(0, int(entry.get("stationcount") or 0))
        except (TypeError, ValueError):
            count = 0
        variant = RadioLanguageVariant(name=name, station_count=count)
        codes = language_codes_for(name, str(entry.get("iso_639") or ""))
        if codes:
            for code in codes:
                add(f"code:{code}", language_title(code, titles), variant)
        else:
            add(f"name:{_plain(name)}", _unknown_title(name), variant)

    result = []
    for key in order:
        title, variants = groups[key]
        variants = sorted(variants, key=lambda variant: (-variant.station_count, _plain(variant.name)))
        result.append(RadioLanguageGroup(key=key, title=title, variants=tuple(variants)))
    result.sort(key=lambda group: (-group.station_count, _plain(group.title)))
    return result


def describe_station_languages(language_text):
    """O campo de idioma de uma rádio ("brazilian portuguese,english") com nomes legíveis."""
    known_titles = _language_titles()
    titles = []
    for part in str(language_text or "").split(","):
        part = " ".join(part.split())
        if not part:
            continue
        codes = language_codes_for(part)
        part_titles = [language_title(code, known_titles) for code in codes] if codes else [_unknown_title(part)]
        for title in part_titles:
            if title and title not in titles:
                titles.append(title)
    return ", ".join(titles)
