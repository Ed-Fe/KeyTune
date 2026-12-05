"""Inert HTML fixture parser for plugin_dev.mjs (standard library, no network)."""

import json
import re
import sys
from dataclasses import dataclass, field
from html.parser import HTMLParser

MAX_MESSAGE = 4 * 1024 * 1024
MAX_HTML = 512 * 1024
MAX_NODES = 25_000
MAX_DEPTH = 128
MAX_VALUE = 4_096
MAX_LIMIT = 200

VOID = set("area base br col embed hr img input link meta param source track wbr".split())
INERT = set("script style template".split())
IDENTIFIER = re.compile(r"[a-zA-Z_][\w-]*")
TAG = re.compile(r"(?:[a-zA-Z][\w-]*|\*)")
ATTR = re.compile(
    r"""\[\s*([a-zA-Z_][\w:-]*)(?:\s*(\^=|\$=|\*=|~=|=)\s*(?:"([^"]*)"|'([^']*)'|([^\s\]'"]+)))?\s*\]"""
)
FIELD_NAME = re.compile(r"[a-zA-Z][\w-]{0,31}", re.ASCII)
ATTR_NAME = re.compile(r"[a-zA-Z_][\w:-]{0,63}", re.ASCII)


@dataclass(eq=False, slots=True)
class Node:
    tag: str
    attrs: dict
    parent: "Node | None" = None
    parts: list = field(default_factory=list)

    def text(self):
        def walk(node):
            for part in node.parts:
                if isinstance(part, str):
                    yield part
                elif part.tag not in INERT:
                    yield from walk(part)
        return " ".join("".join(walk(self)).split())[:MAX_VALUE]


class Tree(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = Node("", {})
        self.open = [self.root]
        self.nodes = []
        self.node_count = 0

    def handle_starttag(self, tag, attrs):
        self.node_count += 1
        if self.node_count > MAX_NODES or len(self.open) >= MAX_DEPTH:
            raise ValueError("HTML fixture is too complex")
        parent = self.open[-1]
        node = Node(tag, {key: val if val is not None else "" for key, val in attrs}, parent)
        if not any(parent.tag in INERT for parent in self.open) and tag not in INERT:
            self.nodes.append(node)
        parent.parts.append(node)
        if tag not in VOID:
            self.open.append(node)

    def handle_endtag(self, tag):
        for index in range(len(self.open) - 1, 0, -1):
            if self.open[index].tag == tag:
                del self.open[index:]
                break

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_data(self, data):
        self.open[-1].parts.append(data)


def parse_compound(selector, index):
    tag = TAG.match(selector, index)
    tests = []
    if tag:
        index = tag.end()
        if tag[0] != "*":
            tests.append(("tag", tag[0].lower(), None))
    start = index
    while index < len(selector):
        character = selector[index]
        if character in "#.":
            identifier = IDENTIFIER.match(selector, index + 1)
            if not identifier:
                raise ValueError("Invalid id or class selector")
            tests.append((character, identifier[0], None))
            index = identifier.end()
        elif character == "[":
            attribute = ATTR.match(selector, index)
            if not attribute:
                raise ValueError("Invalid or unsupported attribute selector")
            name, operator, *candidates = attribute.groups()
            value = next((one for one in candidates if one is not None), None)
            tests.append((operator or "exists", name.lower(), value))
            index = attribute.end()
        else:
            break
    if not tag and index == start:
        raise ValueError("Invalid or unsupported CSS selector")
    return tests, index


def parse_selector(selector):
    if not isinstance(selector, str) or not 1 <= len(selector) <= 512:
        raise ValueError("Invalid selector length")
    selector = selector.strip()
    groups = []
    group = []
    relation = None
    index = 0
    while True:
        tests, index = parse_compound(selector, index)
        group.append((relation, tests))
        if len(group) > 16:
            raise ValueError("Selector has too many levels")
        before_space = index
        while index < len(selector) and selector[index].isspace():
            index += 1
        if index == len(selector):
            return [*groups, group]
        marker = selector[index]
        if marker == ",":
            groups.append(group)
            if len(groups) >= 16:
                raise ValueError("Selector group is too large")
            group, relation = [], None
        elif marker == ">":
            relation = "child"
        elif index > before_space and marker not in "+~:":
            relation = "descendant"
            continue
        else:
            raise ValueError("Invalid or unsupported CSS selector")
        index += 1
        while index < len(selector) and selector[index].isspace():
            index += 1


def match_test(node, test):
    operator, name, expected = test
    if operator == "tag":
        return node.tag == name
    if operator == "#":
        return node.attrs.get("id") == name
    if operator == ".":
        return name in node.attrs.get("class", "").split()
    value = node.attrs.get(name)
    if value is None:
        return False
    if operator == "exists":
        return True
    if operator == "=":
        return value == expected
    if not expected:
        return False
    if operator == "^=":
        return value.startswith(expected)
    if operator == "$=":
        return value.endswith(expected)
    if operator == "*=":
        return expected in value
    return expected in value.split()


def select(request):
    if not isinstance(request, dict):
        raise ValueError("Expected a selector options object")
    html = request.get("html")
    if not isinstance(html, str) or len(html.encode()) > MAX_HTML:
        raise ValueError("HTML fixture must be UTF-8 and at most 512 KiB")
    limit = request.get("limit", 50)
    if type(limit) is not int or not 1 <= limit <= MAX_LIMIT:
        raise ValueError("Match limit must be between 1 and 200")
    fields = request.get("fields", {"text": "text"})
    if not isinstance(fields, dict) or not 1 <= len(fields) <= 12:
        raise ValueError("Select from one to twelve named fields")
    for name, value in fields.items():
        if not FIELD_NAME.fullmatch(name) or not isinstance(value, str) or (
            value != "text" and not (value.startswith("attr:") and ATTR_NAME.fullmatch(value[5:]))
        ):
            raise ValueError("Invalid field; use text or attr:name")
    groups = parse_selector(request.get("selector"))
    tree = Tree()
    tree.feed(html)
    tree.close()
    # Linear node visits per selector level. Avoid ancestor backtracking on nested input.
    states = [({}, {}) for _ in groups]
    result = []
    for node in tree.nodes:
        selected = False
        for group, (matches_by_node, ancestors_by_node) in zip(groups, states):
            parent = matches_by_node.get(node.parent, 0)
            ancestors = ancestors_by_node.get(node.parent, 0) | parent
            mask = 0
            for position, (relation, tests) in enumerate(group):
                if position and not (parent if relation == "child" else ancestors) & (1 << (position - 1)):
                    continue
                if all(match_test(node, test) for test in tests):
                    mask |= 1 << position
            matches_by_node[node] = mask
            ancestors_by_node[node] = ancestors
            selected |= bool(mask & (1 << (len(group) - 1)))
        if selected:
            content = node.text() if "text" in fields.values() else ""
            result.append({
                name: content if value == "text" else (
                    node.attrs[value[5:].lower()][:MAX_VALUE] if value[5:].lower() in node.attrs else None
                )
                for name, value in fields.items()
            })
            if len(result) >= limit:
                break
    return result


if __name__ == "__main__":
    try:
        payload = sys.stdin.buffer.read(MAX_MESSAGE + 1)
        if len(payload) > MAX_MESSAGE:
            raise ValueError("Selector request exceeds the size limit")
        response = {"items": select(json.loads(payload))}
    except (ValueError, TypeError, RecursionError, UnicodeError) as error:
        response = {"error": str(error)}
    # JSON safely represents entities/attributes without evaluating any markup.
    print(json.dumps(response))
