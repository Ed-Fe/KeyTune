"""Importar e exportar assinaturas em OPML, o formato que todo aplicativo de podcast entende."""

import time
import xml.etree.ElementTree as ElementTree
from email.utils import formatdate

from ..constants import APP_TITLE
from .media import feed_key, normalize_feed_url
from .models import PodcastShow


class OpmlError(Exception):
    """O arquivo não é um OPML que dê para ler."""


def _declares_doctype(content):
    """Procura ``<!DOCTYPE``/``<!ENTITY`` também em arquivos UTF-16 ou com BOM."""
    for encoding in ("utf-8", "utf-16", "utf-32"):
        try:
            text = content.decode(encoding)
        except UnicodeDecodeError:
            continue
        upper = text.upper()
        if "<!DOCTYPE" in upper or "<!ENTITY" in upper:
            return True
    return b"<!DOCTYPE" in content.upper() or b"<!ENTITY" in content.upper()


def parse_opml(content):
    """Os podcasts de um OPML, na ordem do arquivo e sem repetir feed.

    Cada ``outline`` com ``xmlUrl`` é um podcast, em qualquer nível (há
    aplicativos que agrupam as assinaturas em pastas).
    """
    if isinstance(content, str):
        content = content.encode("utf-8")
    if _declares_doctype(content):
        # Um OPML não tem DOCTYPE nem entidades; recusá-los evita a expansão sem fim.
        raise OpmlError("entities are not allowed")
    try:
        root = ElementTree.fromstring(content)
    except ElementTree.ParseError as exc:
        raise OpmlError(str(exc)) from exc
    if root.tag.lower() != "opml":
        raise OpmlError("not an OPML document")

    shows = []
    seen = set()
    for outline in root.iter("outline"):
        feed_url = normalize_feed_url(outline.get("xmlUrl") or outline.get("xmlurl") or outline.get("url"))
        key = feed_key(feed_url)
        if not key or key in seen:
            continue
        seen.add(key)
        title = (outline.get("title") or outline.get("text") or "").strip()
        show = PodcastShow.from_dict(
            {
                "title": title or feed_url,
                "feed_url": feed_url,
                "website": (outline.get("htmlUrl") or "").strip(),
                "description": (outline.get("description") or "").strip(),
            }
        )
        if show is not None:
            shows.append(show)
    return shows


def build_opml(shows, *, title=None, now=None):
    """O OPML 2.0 das assinaturas, como texto UTF-8 pronto para gravar."""
    root = ElementTree.Element("opml", version="2.0")
    head = ElementTree.SubElement(root, "head")
    ElementTree.SubElement(head, "title").text = title or f"{APP_TITLE} podcasts"
    ElementTree.SubElement(head, "dateCreated").text = formatdate(now if now is not None else time.time(), usegmt=True)
    body = ElementTree.SubElement(root, "body")
    for show in shows:
        attributes = {"type": "rss", "text": show.title, "title": show.title, "xmlUrl": show.feed_url}
        if show.website:
            attributes["htmlUrl"] = show.website
        ElementTree.SubElement(body, "outline", attributes)
    ElementTree.indent(root, space="  ")
    return '<?xml version="1.0" encoding="UTF-8"?>\n' + ElementTree.tostring(root, encoding="unicode") + "\n"
