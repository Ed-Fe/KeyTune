"""Estrutura das notas em Markdown, sem depender da interface gráfica."""

from __future__ import annotations

import re
from dataclasses import dataclass, field

_TOPIC = re.compile(r"^[ \t]{0,3}(#{3,6})[ \t]+(.+?)(?:[ \t]+#+)?[ \t]*$")
_VERSION = re.compile(r"^[ \t]{0,3}#{1,2}[ \t]+")
_FENCE = re.compile(r"^[ \t]{0,3}(`{3,}|~{3,})")


@dataclass
class Topic:
    title: str
    lines: list[str] = field(default_factory=list)
    children: list[Topic] = field(default_factory=list)

    @property
    def body(self) -> str:
        return "\n".join(self.lines).strip()


def parse_topics(markdown: str) -> Topic:
    document = Topic("")
    stack = [(0, document)]
    fence = ""
    for line in markdown.splitlines():
        marker = _FENCE.match(line)
        if marker:
            run = marker[1]
            if not fence:
                fence = run
            elif run[0] == fence[0] and len(run) >= len(fence) and not line[marker.end():].strip():
                fence = ""
            stack[-1][1].lines.append(line)
            continue
        heading = _TOPIC.match(line) if not fence else None
        if heading and heading[2].strip():
            level = len(heading[1])
            while stack[-1][0] >= level:
                stack.pop()
            topic = Topic(heading[2].strip())
            stack[-1][1].children.append(topic)
            stack.append((level, topic))
        elif fence or not _VERSION.match(line):
            stack[-1][1].lines.append(line)
    return document
