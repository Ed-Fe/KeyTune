from __future__ import annotations

import base64
import hashlib
import json
import os
import pathlib
import socket
import struct
import sys
import tempfile
import threading
import unittest
from types import SimpleNamespace
from unittest.mock import patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music import cdp
from player.youtube_music.auth import (
    _cookies_to_netscape_text,
    export_cookies_via_browser_login,
)


_WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def _server_read_client_frame(connection):
    """Lê um frame de texto mascarado (cliente → servidor) e devolve o texto."""
    header = _recv_exact(connection, 2)
    length = header[1] & 0x7F
    if length == 126:
        length = struct.unpack(">H", _recv_exact(connection, 2))[0]
    elif length == 127:
        length = struct.unpack(">Q", _recv_exact(connection, 8))[0]
    mask = _recv_exact(connection, 4)  # cliente sempre mascara
    payload = _recv_exact(connection, length) if length else b""
    unmasked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return unmasked.decode("utf-8")


def _server_send_text_frame(connection, text):
    """Envia um frame de texto NÃO mascarado (servidor → cliente)."""
    payload = text.encode("utf-8")
    header = bytearray([0x81])
    length = len(payload)
    if length < 126:
        header.append(length)
    elif length < 65536:
        header.append(126)
        header += struct.pack(">H", length)
    else:
        header.append(127)
        header += struct.pack(">Q", length)
    connection.sendall(bytes(header) + payload)


def _recv_exact(connection, count):
    buffer = b""
    while len(buffer) < count:
        chunk = connection.recv(count - len(buffer))
        if not chunk:
            raise AssertionError("conexão fechada cedo demais no servidor de teste")
        buffer += chunk
    return buffer


class _FakeCDPServer:
    """Servidor WebSocket mínimo que responde ao ``Storage.getCookies`` com cookies fixos."""

    def __init__(self, cookies):
        self._cookies = cookies
        self._listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._listener.bind(("127.0.0.1", 0))
        self._listener.listen(1)
        self.port = self._listener.getsockname()[1]
        self.ws_url = f"ws://127.0.0.1:{self.port}/devtools/browser/abc"
        self._thread = threading.Thread(target=self._serve, daemon=True)

    def start(self):
        self._thread.start()

    def _serve(self):
        try:
            connection, _address = self._listener.accept()
        except OSError:
            return
        with connection:
            request = b""
            while b"\r\n\r\n" not in request:
                chunk = connection.recv(4096)
                if not chunk:
                    return
                request += chunk
            key = ""
            for line in request.decode("latin-1").split("\r\n"):
                if line.lower().startswith("sec-websocket-key:"):
                    key = line.split(":", 1)[1].strip()
            accept = base64.b64encode(
                hashlib.sha1((key + _WS_GUID).encode("ascii")).digest()
            ).decode("ascii")
            connection.sendall(
                (
                    "HTTP/1.1 101 Switching Protocols\r\n"
                    "Upgrade: websocket\r\n"
                    "Connection: Upgrade\r\n"
                    f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
                ).encode("ascii")
            )
            # Lê o getCookies e responde.
            request_text = _server_read_client_frame(connection)
            message = json.loads(request_text)
            response = {"id": message.get("id"), "result": {"cookies": self._cookies}}
            _server_send_text_frame(connection, json.dumps(response))
            # Consome o Browser.close sem reclamar.
            try:
                _server_read_client_frame(connection)
            except Exception:
                pass

    def close(self):
        try:
            self._listener.close()
        except OSError:
            pass


class CDPClientTests(unittest.TestCase):
    def test_parse_ws_url_splits_host_port_and_path(self):
        host, port, path = cdp._parse_ws_url("ws://127.0.0.1:9222/devtools/browser/xyz")
        self.assertEqual(host, "127.0.0.1")
        self.assertEqual(port, 9222)
        self.assertEqual(path, "/devtools/browser/xyz")

    def test_read_youtube_cookies_speaks_the_devtools_protocol(self):
        # O payload passa de 125 bytes, exercitando o comprimento estendido (126).
        cookies = [
            {"name": f"COOKIE_{index}", "value": "x" * 20, "domain": ".youtube.com"}
            for index in range(6)
        ]
        server = _FakeCDPServer(cookies)
        server.start()
        self.addCleanup(server.close)
        with patch.object(cdp, "_ws_debugger_url", return_value=server.ws_url):
            result = cdp.read_youtube_cookies(server.port, timeout_seconds=10)
        self.assertEqual([cookie["name"] for cookie in result], [c["name"] for c in cookies])

    def test_read_youtube_cookies_raises_cdp_error_when_browser_never_opens(self):
        # Nenhum servidor escutando: _ws_debugger_url estoura rápido.
        with self.assertRaises(cdp.CDPError):
            cdp.read_youtube_cookies(_an_unused_port(), timeout_seconds=1)


class CookiesToNetscapeTests(unittest.TestCase):
    def test_marks_http_only_and_subdomain_cookies(self):
        text = _cookies_to_netscape_text(
            [
                {
                    "name": "SID",
                    "value": "segredo",
                    "domain": ".youtube.com",
                    "secure": True,
                    "httpOnly": True,
                    "path": "/",
                    "expires": 0,
                },
                {"name": "", "value": "ignorado", "domain": ".youtube.com"},
            ]
        )
        self.assertIn("# Netscape HTTP Cookie File", text)
        self.assertIn("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tsegredo", text)
        # O cookie sem nome é descartado.
        self.assertNotIn("ignorado", text)


class _FakeProcess:
    """Processo falso: fica "vivo" (poll None) na 1ª verificação e "fechado" depois.

    Assim o laço de login lê os cookies uma vez (janela aberta) e, se não achar a
    sessão, encerra na verificação seguinte sem esperar o deadline inteiro.
    """

    def __init__(self):
        self.terminated = False
        self._poll_calls = 0

    def wait(self, timeout=None):
        return 0

    def terminate(self):
        self.terminated = True

    def kill(self):
        self.terminated = True

    def poll(self):
        self._poll_calls += 1
        return None if self._poll_calls == 1 else 0


class ExportCookiesViaBrowserLoginTests(unittest.TestCase):
    def _run_with_cookies(self, cdp_cookies, output_path):
        created_profiles = []
        real_mkdtemp = tempfile.mkdtemp

        def tracking_mkdtemp(*args, **kwargs):
            path = real_mkdtemp(*args, **kwargs)
            created_profiles.append(path)
            return path

        with patch(
            "player.youtube_music.auth._find_login_browser",
            return_value=("C:/fake/edge.exe", "Microsoft Edge"),
        ), patch(
            "player.youtube_music.auth.subprocess.Popen",
            return_value=_FakeProcess(),
        ), patch(
            "player.youtube_music.auth._free_tcp_port", return_value=54321
        ), patch(
            "player.youtube_music.auth.tempfile.mkdtemp", side_effect=tracking_mkdtemp
        ), patch.object(
            cdp, "read_youtube_cookies", return_value=cdp_cookies
        ), patch.object(
            cdp, "close_browser", return_value=None
        ):
            return export_cookies_via_browser_login(output_path, timeout_seconds=1), created_profiles

    def test_keeps_youtube_cookies_requires_login_info_and_cleans_profile(self):
        cdp_cookies = [
            {"name": "LOGIN_INFO", "value": "a:b", "domain": ".youtube.com", "httpOnly": True},
            {"name": "SAPISID", "value": "segredo", "domain": ".youtube.com"},
            {"name": "SID", "value": "x", "domain": ".youtube.com"},
            {"name": "OTHER", "value": "de-outro-site", "domain": ".example.com"},
        ]
        with tempfile.TemporaryDirectory() as temp_dir:
            output_path = os.path.join(temp_dir, "cookies.txt")
            saved_path, profiles = self._run_with_cookies(cdp_cookies, output_path)

            self.assertEqual(saved_path, os.path.abspath(output_path))
            content = pathlib.Path(saved_path).read_text(encoding="utf-8")
            self.assertIn("LOGIN_INFO", content)
            self.assertIn("segredo", content)
            self.assertNotIn("de-outro-site", content)
            # O perfil temporário foi apagado.
            self.assertTrue(profiles)
            for profile in profiles:
                self.assertFalse(os.path.exists(profile))

    def test_raises_when_login_info_is_missing(self):
        cdp_cookies = [
            {"name": "SAPISID", "value": "segredo", "domain": ".youtube.com"},
            {"name": "SID", "value": "x", "domain": ".youtube.com"},
        ]
        with tempfile.TemporaryDirectory() as temp_dir:
            output_path = os.path.join(temp_dir, "cookies.txt")
            with self.assertRaisesRegex(RuntimeError, "LOGIN_INFO"):
                self._run_with_cookies(cdp_cookies, output_path)
            self.assertFalse(os.path.exists(output_path))

    def test_raises_when_cdp_read_fails_and_still_cleans_profile(self):
        created_profiles = []
        real_mkdtemp = tempfile.mkdtemp

        def tracking_mkdtemp(*args, **kwargs):
            path = real_mkdtemp(*args, **kwargs)
            created_profiles.append(path)
            return path

        with tempfile.TemporaryDirectory() as temp_dir:
            output_path = os.path.join(temp_dir, "cookies.txt")
            with patch(
                "player.youtube_music.auth._find_login_browser",
                return_value=("C:/fake/edge.exe", "Microsoft Edge"),
            ), patch(
                "player.youtube_music.auth.subprocess.Popen", return_value=_FakeProcess()
            ), patch(
                "player.youtube_music.auth._free_tcp_port", return_value=54321
            ), patch(
                "player.youtube_music.auth.tempfile.mkdtemp", side_effect=tracking_mkdtemp
            ), patch.object(
                cdp, "read_youtube_cookies", side_effect=cdp.CDPError("boom")
            ), patch.object(
                cdp, "close_browser", return_value=None
            ):
                with self.assertRaisesRegex(RuntimeError, "porta de depuração"):
                    export_cookies_via_browser_login(output_path, timeout_seconds=1)

            self.assertTrue(created_profiles)
            for profile in created_profiles:
                self.assertFalse(os.path.exists(profile))


def _an_unused_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as temp_socket:
        temp_socket.bind(("127.0.0.1", 0))
        return int(temp_socket.getsockname()[1])


if __name__ == "__main__":
    unittest.main()
