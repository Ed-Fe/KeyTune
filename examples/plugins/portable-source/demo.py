"""Reference fixture runner for the proposed portable-source contract. No network I/O."""

import json
import re
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlencode, urljoin, urlsplit, urlunsplit

HERE = Path(__file__).parent
MAX_BYTES = 512 * 1024
MAX_ITEMS = 50
ID = re.compile(r"[a-zA-Z0-9._-]{1,128}")
ANCHOR_SELECTOR = re.compile(r"a(?:(?:\.([a-zA-Z0-9_-]+))|(?:\[([a-zA-Z0-9_-]+)\]))")


def origin(value):
    try:
        url = urlsplit(value)
        if (
            url.scheme != "https" or not url.hostname or url.username is not None
            or url.password is not None or url.port not in (None, 443)
        ):
            return None
        return url.hostname
    except (ValueError, TypeError):
        return None


def same_origin_link(base, value):
    if (
        not isinstance(value, str) or not value or len(value) > 2048
        or any(ord(char) <= 32 or ord(char) == 127 or char == "\\" for char in value)
    ):
        return None
    try:
        result = urlsplit(urljoin(base, value))
        host = origin(base)
        if host is None or origin(result.geturl()) != host:
            return None
        return urlunsplit(("https", host, result.path or "/", result.query, ""))
    except ValueError:
        return None


def listing_request(source, operation, query):
    if source.get("source_api") != 1 or operation not in ("search", "browse"):
        raise ValueError("Unsupported source operation")
    if not isinstance(query, str) or not 0 < len(query.strip()) <= 200:
        raise ValueError("Invalid query")
    template = source[operation]
    base = source["listing_origin"]
    path = template["path"]
    if not path.startswith("/") or path.startswith("//") or "?" in path or "#" in path:
        raise ValueError("Expected an absolute path on the listing origin")
    link = same_origin_link(base, path)
    if link is None:
        raise ValueError("Invalid listing URL")
    return link + "?" + urlencode({template["query_parameter"]: query.strip()})


class LinkParser(HTMLParser):
    def __init__(self, item_selector, next_selector, id_attribute):
        super().__init__(convert_charrefs=True)
        self.item_selector = self.selector(item_selector)
        self.next_selector = self.selector(next_selector)
        self.id_attribute = id_attribute
        self.items = []
        self.pending = None
        self.next = None
        self.in_hidden = None

    @staticmethod
    def selector(pattern):
        match = ANCHOR_SELECTOR.fullmatch(pattern)
        if match is None:
            raise ValueError("Fixture supports a.class and a[attribute] selectors")
        css_class, attribute = match.groups()
        if css_class:
            return lambda attrs: css_class in (attrs.get("class") or "").split()
        return lambda attrs: attribute in attrs

    def handle_starttag(self, tag, attrs):
        if self.in_hidden:
            return
        if tag in {"script", "style", "template"}:
            self.in_hidden = tag
        if tag != "a":
            return
        self.pending = None
        attrs = dict(attrs)
        if self.next is None and self.next_selector(attrs):
            self.next = attrs.get("href")
        if self.item_selector(attrs) and len(self.items) < 2 * MAX_ITEMS:
            self.pending = {"id": attrs.get(self.id_attribute), "url": attrs.get("href"), "parts": []}

    def handle_data(self, data):
        if self.pending is not None and not self.in_hidden:
            self.pending["parts"].append(data)

    def handle_endtag(self, tag):
        if self.in_hidden:
            if tag == self.in_hidden:
                self.in_hidden = None
            return
        if tag == "a" and self.pending is not None:
            pending = self.pending
            self.pending = None
            pending["title"] = "".join(pending.pop("parts"))
            self.items.append(pending)


def normalize(source, operation, final_url, body):
    base = source["listing_origin"]
    if origin(final_url) != origin(base) or origin(base) is None:
        raise ValueError("Unexpected response origin")
    if len(body) > MAX_BYTES:
        raise ValueError("Response too large")
    if operation not in ("search", "browse"):
        raise ValueError("Unsupported source operation")
    template = source[operation]
    if template["format"] == "html":
        parser = LinkParser(template["item_selector"], template["next_selector"], template["id_attribute"])
        parser.feed(body.decode("utf-8"))
        parser.close()
        rows, next_url = parser.items, parser.next
    elif template["format"] == "json":
        document = json.loads(body)
        if not isinstance(document, dict) or not isinstance(document.get("items"), list):
            raise ValueError("Invalid listing format")
        rows, next_url = document["items"], document.get("next")
    else:
        raise ValueError("Unknown listing format")

    items, seen = [], set()
    for row in rows[:2 * MAX_ITEMS]:
        if not isinstance(row, dict):
            continue
        identifier, title = row.get("id"), row.get("title")
        url = same_origin_link(final_url, row.get("url"))
        if not isinstance(identifier, str) or not ID.fullmatch(identifier) or identifier in seen:
            continue
        if not isinstance(title, str) or not (title := " ".join(title.split())) or not url:
            continue
        seen.add(identifier)
        items.append({"id": identifier, "title": title[:300], "page_url": url})
        if len(items) >= MAX_ITEMS:
            break
    # Fixture/internal form only. The production host must wrap this in a scoped cursor.
    return {"items": items, "next_request": same_origin_link(final_url, next_url)}


def main():
    source = json.loads((HERE / "source.json").read_text(encoding="utf-8"))
    for operation, query, fixture in (("search", "música", "search.html"), ("browse", "history", "browse.json")):
        url = listing_request(source, operation, query)
        data = normalize(source, operation, url, (HERE / "fixtures" / fixture).read_bytes())
        print(json.dumps({"operation": operation, "request": url, **data}, ensure_ascii=False))


if __name__ == "__main__":
    main()
