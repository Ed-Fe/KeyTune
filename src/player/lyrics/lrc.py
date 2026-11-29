"""Synchronized lyrics (LRC) parsing and timing.

Pure functions, with no network or wx dependency, so the panel and the tests
share the same rules. LRCLIB returns ``syncedLyrics`` in the LRC format:
``[mm:ss.xx]text`` per line. The parser also accepts the variants found in the
wild: several timestamps on one line (a repeated chorus), ``[mm:ss]`` without
fraction, ``[mm:ss:xx]``, an ``[offset:+/-ms]`` tag and the word-level
``<mm:ss.xx>`` tags of "enhanced" LRC, which are dropped from the text.
"""

import bisect
import re
from dataclasses import dataclass

_TIMESTAMP_RE = re.compile(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]")
_WORD_TIMESTAMP_RE = re.compile(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>")
_OFFSET_RE = re.compile(r"^\s*\[offset:\s*([+-]?\d+)\s*\]\s*$", re.IGNORECASE)


@dataclass(frozen=True)
class LyricLine:
    """One timed line: ``time`` in seconds from the start of the track."""

    time: float
    text: str


def _timestamp_seconds(minutes, seconds, fraction):
    value = int(minutes) * 60 + int(seconds)
    if fraction:
        # "5" is a tenth, "12" hundredths, "123" milliseconds.
        value += int(fraction) / (10 ** len(fraction))
    return float(value)


def parse_lrc(text):
    """Return the timed lines of *text*, sorted by time.

    Lines without a leading timestamp (metadata tags such as ``[ar:...]``,
    comments, blank lines) are skipped. An empty timed line is kept: it marks an
    instrumental break, so the current line clears when the singing stops.
    """
    if not text:
        return []

    offset_seconds = 0.0
    timed = []
    for order, raw_line in enumerate(str(text).replace("\r\n", "\n").replace("\r", "\n").split("\n")):
        offset_match = _OFFSET_RE.match(raw_line)
        if offset_match:
            # LRC: a positive offset shows the lyrics earlier.
            offset_seconds = int(offset_match.group(1)) / 1000.0
            continue

        stamps = []
        rest = raw_line.lstrip()
        while True:
            match = _TIMESTAMP_RE.match(rest)
            if not match:
                break
            stamps.append(_timestamp_seconds(*match.groups()))
            rest = rest[match.end():].lstrip()
        if not stamps:
            continue

        line_text = _WORD_TIMESTAMP_RE.sub("", rest)
        line_text = " ".join(line_text.split())
        for stamp in stamps:
            timed.append((stamp, order, line_text))

    timed.sort(key=lambda entry: (entry[0], entry[1]))
    return [LyricLine(max(0.0, stamp - offset_seconds), line_text) for stamp, _order, line_text in timed]


def line_index_at(lines, position_seconds):
    """Index of the line playing at *position_seconds*, or ``-1`` before the first."""
    if not lines or position_seconds is None:
        return -1
    times = [line.time for line in lines]
    return bisect.bisect_right(times, float(position_seconds)) - 1


def plain_text_from_lines(lines):
    """The lyrics as plain text, one line per timed line, without timestamps."""
    return "\n".join(line.text for line in lines)
