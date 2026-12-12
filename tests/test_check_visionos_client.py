"""O aviso semanal que compara o cliente visionOS do KeyTune com o do yt-dlp."""

from __future__ import annotations

import io
import pathlib
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(PROJECT_ROOT / "scripts"))

import check_visionos_client as check  # noqa: E402

KEYTUNE = check.keytune_visionos_client(check.KEYTUNE_CLIENT.read_text(encoding="utf-8"))


def ytdlp_source(**changes):
    client = {field: KEYTUNE[field] for field in check.FIELDS}
    client.update(changes)
    return f"""
class YoutubeBaseInfoExtractor:
    INNERTUBE_CLIENTS = {{
        'web': {{'INNERTUBE_CONTEXT': {{'client': {{'clientName': 'WEB'}}}}, 'PO_TOKEN': _Policy()}},
        # "Made for kids" videos aren't available with this client
        'visionos': {{
            'INNERTUBE_CONTEXT': {{'client': {client!r}}},
            'INNERTUBE_CONTEXT_CLIENT_NAME': {KEYTUNE[check.CLIENT_ID]},
            'REQUIRE_JS_PLAYER': False,
        }},
    }}
"""


class VisionosClientCheckTests(unittest.TestCase):
    def run_check(self, source):
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "_base.py"
            path.write_text(source, encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                status = check.main(["--yt-dlp-source", str(path)])
        return status, out.getvalue(), err.getvalue()

    def test_keytune_constant_is_read_whole(self):
        self.assertEqual(set(KEYTUNE), {*check.FIELDS, check.CLIENT_ID})
        self.assertEqual(KEYTUNE["clientName"], "VISIONOS")
        self.assertIsInstance(KEYTUNE[check.CLIENT_ID], int)

    def test_same_values_need_nothing(self):
        status, out, _err = self.run_check(ytdlp_source())
        self.assertEqual(status, 0)
        self.assertIn("matches", out)

    def test_a_new_version_in_ytdlp_is_reported(self):
        status, out, _err = self.run_check(ytdlp_source(clientVersion="1.03"))
        self.assertEqual(status, 1)
        self.assertIn("| `clientVersion` | `1.02` | `1.03` |", out)
        self.assertIn("visionos.mjs", out)

    def test_ytdlp_dropping_the_client_cannot_be_compared(self):
        status, _out, err = self.run_check("INNERTUBE_CLIENTS = {'web': {}}\n")
        self.assertEqual(status, 2)
        self.assertIn("no longer defines a visionos client", err)

    def test_an_entry_that_is_no_longer_a_literal_cannot_be_compared(self):
        source = "INNERTUBE_CLIENTS = {'visionos': build_client('VISIONOS')}\n"
        status, _out, err = self.run_check(source)
        self.assertEqual(status, 2)
        self.assertIn("no longer a plain literal", err)


if __name__ == "__main__":
    unittest.main()
