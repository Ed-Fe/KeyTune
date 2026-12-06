"""Safe, platform-neutral concepts for naming files before a download."""

from __future__ import annotations

import re

from ..i18n import _

MAX_PATTERN_LENGTH = 160
TOKENS = {
    "número": "number", "numero": "number", "number": "number",
    "artista": "artist", "artist": "artist",
    "título": "title", "titulo": "title", "title": "title",
    "playlist": "playlist",
}
_TOKEN = re.compile(r"\{([^{}]+)\}")
_SEPARATOR = re.compile(r"\s+[-–—]\s+|\s*[_.,;:|]+\s*")
_BAD = re.compile(r'[<>:"/\\|?*\x00-\x1f\x7f-\x9f]')
_RESERVED = re.compile(r"^(?:CON|PRN|AUX|NUL|COM[1-9¹²³]|LPT[1-9¹²³])\s*(?:\.|$)", re.IGNORECASE)


class InvalidNamePattern(ValueError):
    pass


def default_pattern():
    # These are supported aliases, not freely translated field names.
    return _("{artista} - {título}")


def parse_pattern(pattern: str) -> set[str]:
    if not pattern.strip() or len(pattern.encode("utf-16-le", "surrogatepass")) // 2 > MAX_PATTERN_LENGTH:
        raise InvalidNamePattern(_("Digite um modelo de nome válido."))
    if "/" in pattern or "\\" in pattern or "%(" in pattern or any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in pattern):
        raise InvalidNamePattern(_("O modelo deve ter apenas o nome do arquivo, sem pastas."))
    fields = set()
    for match in _TOKEN.finditer(pattern):
        name = TOKENS.get(match[1].casefold())
        if name is None:
            raise InvalidNamePattern(_("O modelo tem um campo desconhecido."))
        fields.add(name)
    remainder = _TOKEN.sub("", pattern)
    if "{" in remainder or "}" in remainder:
        raise InvalidNamePattern(_("O modelo tem um campo desconhecido."))
    return fields


def _clean_name(text):
    text = " ".join(_BAD.sub("_", text).split()).strip(" .")
    return "_" + text if _RESERVED.match(text) else text


def _safe_truncate(text, limit=120):
    """Keep the basename small enough for Unicode filenames on either app."""
    return text.encode("utf-16-le", "surrogatepass")[: limit * 2].decode("utf-16-le", "ignore").rstrip(". ")


def preferred_stem(item, choice, legacy_stem):
    """Render only a basename; the downloader owns extension and collisions."""
    pattern = choice.name_pattern
    number = ""
    if choice.number_playlist and item.position:
        width = max(2, len(str(max(item.position, item.playlist_size))))
        number = f"{item.position:0{width}d}"

    if not pattern and not number:
        return legacy_stem

    base = legacy_stem
    fields = set()
    if pattern:
        fields = parse_pattern(pattern)
        values = {
            "number": number,
            "artist": item.artist.strip(),
            "title": item.name_title.strip() or legacy_stem or "KeyTune",
            "playlist": item.playlist.strip(),
        }
        # Keep the user's separator where it still joins two nonempty fields.
        start = 0
        pieces = []
        separator = ""
        for match in (*_SEPARATOR.finditer(pattern), None):
            segment = pattern[start:match.start() if match else len(pattern)]
            value = _TOKEN.sub(lambda token: values[TOKENS[token[1].casefold()]], segment).strip()
            if value:
                pieces.append((separator if pieces else "") + value)
            if match:
                separator = match.group()
                start = match.end()
        base = _clean_name("".join(pieces)) or legacy_stem or "KeyTune"

    if number and "number" not in fields:
        base = f"{number} - {base or 'KeyTune'}"
    return _safe_truncate(_clean_name(base))
