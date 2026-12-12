from __future__ import annotations

import base64
import hashlib
import json
import os
import pathlib
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC_ROOT = PROJECT_ROOT / "src"
if str(SRC_ROOT) not in sys.path:
    sys.path.insert(0, str(SRC_ROOT))

from player.youtube_music import browser_login, cdp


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

    def __init__(self, cookies, *, error=False):
        self._cookies = cookies
        self._error = error
        self.received_methods = []
        self._listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._listener.bind(("127.0.0.1", 0))
        self._listener.listen(1)
        self.port = self._listener.getsockname()[1]
        self.path = "/devtools/browser/abc"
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
            message = json.loads(_server_read_client_frame(connection))
            self.received_methods.append(message.get("method"))
            # Um evento antes da resposta, como o navegador manda às vezes.
            try:
                _server_send_text_frame(connection, json.dumps({"method": "Target.targetCreated", "params": {}}))
            except OSError:
                return
            if self._error:
                response = {"id": message.get("id"), "error": {"code": -32000, "message": "nope"}}
            else:
                response = {"id": message.get("id"), "result": {"cookies": self._cookies}}
            try:
                _server_send_text_frame(connection, json.dumps(response))
            except OSError:
                return  # o cliente já desistiu (teste do navegador morto)
            try:
                self.received_methods.append(json.loads(_server_read_client_frame(connection)).get("method"))
            except Exception:
                pass

    def close(self):
        try:
            self._listener.close()
        except OSError:
            pass


class CDPClientTests(unittest.TestCase):
    def _serve(self, cookies, **kwargs):
        server = _FakeCDPServer(cookies, **kwargs)
        server.start()
        self.addCleanup(server.close)
        return server

    def test_reads_the_cookies_and_closes_the_browser(self):
        # O payload passa de 125 bytes, exercitando o comprimento estendido (126).
        cookies = [
            {"name": f"COOKIE_{index}", "value": "x" * 20, "domain": ".youtube.com"}
            for index in range(6)
        ]
        server = self._serve(cookies)
        result = cdp.read_cookies_and_close(server.port, server.path, timeout_seconds=10)
        self.assertEqual([cookie["name"] for cookie in result], [c["name"] for c in cookies])
        server._thread.join(5)
        self.assertEqual(server.received_methods, ["Storage.getCookies", "Browser.close"])

    def test_an_error_reply_is_a_cdp_error_not_an_empty_session(self):
        server = self._serve([], error=True)
        with self.assertRaises(cdp.CDPError):
            cdp.read_cookies_and_close(server.port, server.path, timeout_seconds=10)

    def test_a_dead_browser_fails_right_away(self):
        server = self._serve([])
        with self.assertRaises(cdp.CDPError):
            cdp.read_cookies_and_close(server.port, server.path, timeout_seconds=10, is_alive=lambda: False)

    def test_nothing_listening_is_a_cdp_error(self):
        with self.assertRaises(cdp.CDPError):
            cdp.read_cookies_and_close(_an_unused_port(), "/devtools/browser/abc", timeout_seconds=1)


class CookiesToNetscapeTests(unittest.TestCase):
    def test_marks_http_only_and_subdomain_cookies(self):
        text = browser_login.cookies_to_netscape_text(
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
    """Processo falso do navegador: ``wait`` termina na hora ou estoura o tempo."""

    def __init__(self, *, never_exits=False, dies=False):
        self.never_exits = never_exits
        self.terminated = False
        self.returncode = 1 if dies else None

    def wait(self, timeout=None):
        if self.never_exits and not self.terminated:
            raise subprocess.TimeoutExpired("browser", timeout)
        self.returncode = 0
        return 0

    def poll(self):
        return self.returncode

    def terminate(self):
        self.terminated = True

    def kill(self):
        self.terminated = True


_SESSION_COOKIES = [
    {"name": "LOGIN_INFO", "value": "a:b", "domain": ".youtube.com", "httpOnly": True},
    {"name": "SAPISID", "value": "segredo", "domain": ".youtube.com"},
    {"name": "SID", "value": "x", "domain": ".youtube.com"},
    {"name": "SID", "value": "do-google", "domain": ".google.com"},
    {"name": "OTHER", "value": "de-outro-site", "domain": ".example.com"},
    {"name": "FAKE", "value": "imitacao", "domain": ".evilyoutube.com"},
]


class ExportCookiesViaBrowserLoginTests(unittest.TestCase):
    def setUp(self):
        self.temp_root = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(self.temp_root, ignore_errors=True))
        self.launched = []
        self.processes = []
        self.created_profiles = []
        # O que o navegador headless escreve no DevToolsActivePort do perfil.
        self.devtools_active_port = "54321\n/devtools/browser/abc\n"
        patches = [
            patch.object(browser_login, "find_login_browser", return_value=("C:/fake/chrome.exe", "Google Chrome")),
            patch.object(browser_login, "_launch_browser", side_effect=self._fake_launch),
            patch.object(browser_login, "_EARLY_EXIT_SECONDS", 0.0),
            patch.object(browser_login, "_PROFILE_REMOVE_DELAY_SECONDS", 0.0),
            patch.object(browser_login, "_POLL_INTERVAL_SECONDS", 0.01),
            patch.object(browser_login, "_PROFILE_RELEASE_TIMEOUT_SECONDS", 0.2),
            patch.object(browser_login, "_HEADLESS_READ_TIMEOUT_SECONDS", 0.5),
            patch.object(browser_login.tempfile, "gettempdir", return_value=self.temp_root),
            patch.object(browser_login.tempfile, "mkdtemp", side_effect=self._tracking_mkdtemp),
        ]
        for active_patch in patches:
            active_patch.start()
            self.addCleanup(active_patch.stop)
        self.next_process_options = []

    def _tracking_mkdtemp(self, prefix=""):
        path = os.path.join(self.temp_root, f"{prefix}{len(self.created_profiles)}")
        os.makedirs(path)
        pathlib.Path(path, "Cookies").write_text("sessão do Google", encoding="utf-8")
        self.created_profiles.append(path)
        return path

    def _fake_launch(self, args):
        self.launched.append(list(args))
        options = self.next_process_options.pop(0) if self.next_process_options else {}
        process = _FakeProcess(**options)
        if "--headless=new" in args and self.devtools_active_port is not None and process.returncode is None:
            profile = next(arg for arg in args if arg.startswith("--user-data-dir=")).split("=", 1)[1]
            pathlib.Path(profile, "DevToolsActivePort").write_text(self.devtools_active_port, encoding="utf-8")
        self.processes.append(process)
        return process

    def _export(self, output_path, **kwargs):
        return browser_login.export_cookies_via_browser_login(output_path, timeout_seconds=1, **kwargs)

    def _assert_profiles_removed(self):
        self.assertTrue(self.created_profiles)
        for profile in self.created_profiles:
            self.assertFalse(os.path.exists(profile))
        self.assertFalse(browser_login._active_profile_dirs)

    def test_two_phases_keep_only_the_youtube_session_and_remove_the_profile(self):
        output_path = os.path.join(self.temp_root, "out", "cookies.txt")
        alive_during_read = []

        def fake_read(port, path, **kwargs):
            alive_during_read.append(kwargs["is_alive"]())
            return _SESSION_COOKIES

        with patch.object(cdp, "read_cookies_and_close", side_effect=fake_read) as read:
            saved_path = self._export(output_path)

        self.assertEqual(saved_path, os.path.abspath(output_path))
        content = pathlib.Path(saved_path).read_text(encoding="utf-8")
        self.assertIn("LOGIN_INFO", content)
        self.assertIn("segredo", content)
        for foreign in ("do-google", "de-outro-site", "imitacao"):
            self.assertNotIn(foreign, content)

        # Fase 1: janela visível, sem porta de depuração.
        self.assertEqual(len(self.launched), 2)
        login_args, read_args = self.launched
        self.assertFalse(any("remote-debugging" in arg for arg in login_args))
        self.assertFalse(any(arg.startswith("--headless") for arg in login_args))
        self.assertIn("https://music.youtube.com/", login_args)
        self.assertIn("--disable-background-mode", login_args)
        # Fase 2: mesmo perfil, headless, porta escolhida pelo navegador, about:blank.
        profile_arg = next(arg for arg in login_args if arg.startswith("--user-data-dir="))
        self.assertIn(profile_arg, read_args)
        self.assertIn("--headless=new", read_args)
        self.assertIn("--remote-debugging-port=0", read_args)
        self.assertEqual(read_args[-1], "about:blank")
        # O endereço vem do DevToolsActivePort do próprio perfil.
        read.assert_called_once()
        self.assertEqual(read.call_args.args, (54321, "/devtools/browser/abc"))
        self.assertEqual(alive_during_read, [True])
        self._assert_profiles_removed()

    def test_a_session_without_both_login_cookies_is_a_cancel(self):
        cases = {
            "sem SAPISID": [{"name": "LOGIN_INFO", "value": "a:b", "domain": ".youtube.com"}],
            "sem LOGIN_INFO": [{"name": "SAPISID", "value": "segredo", "domain": ".youtube.com"}],
            "LOGIN_INFO de outro domínio": [
                {"name": "SAPISID", "value": "segredo", "domain": ".youtube.com"},
                {"name": "LOGIN_INFO", "value": "a:b", "domain": ".google.com"},
            ],
        }
        for label, cookies in cases.items():
            with self.subTest(label):
                output_path = os.path.join(self.temp_root, "cookies.txt")
                with patch.object(cdp, "read_cookies_and_close", return_value=cookies):
                    with self.assertRaises(browser_login.BrowserLoginCancelledError):
                        self._export(output_path)
                self.assertFalse(os.path.exists(output_path))
                self._assert_profiles_removed()

    def test_devtools_failure_is_reported_and_the_profile_removed(self):
        output_path = os.path.join(self.temp_root, "cookies.txt")
        with patch.object(cdp, "read_cookies_and_close", side_effect=cdp.CDPError("boom")):
            with self.assertRaisesRegex(RuntimeError, "não conseguiu pegar a sessão"):
                self._export(output_path)
        self.assertFalse(os.path.exists(output_path))
        self._assert_profiles_removed()

    def test_a_stale_devtools_file_is_never_read(self):
        # Um DevToolsActivePort que já estava no perfil não é deste navegador: é apagado
        # antes da fase 2, e sem o anúncio novo nada é lido.
        original_mkdtemp = self._tracking_mkdtemp

        def mkdtemp_with_stale_file(prefix=""):
            path = original_mkdtemp(prefix)
            pathlib.Path(path, "DevToolsActivePort").write_text("60000\n/devtools/browser/old\n", encoding="utf-8")
            return path

        self.devtools_active_port = None
        self.next_process_options = [{}, {"never_exits": True}]
        with patch.object(browser_login.tempfile, "mkdtemp", side_effect=mkdtemp_with_stale_file), patch.object(
            cdp, "read_cookies_and_close"
        ) as read:
            with self.assertRaisesRegex(RuntimeError, "não conseguiu pegar a sessão"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self._assert_profiles_removed()

    def test_failure_message_says_what_happened_and_what_to_do(self):
        self.devtools_active_port = None
        self.next_process_options = [{}, {"never_exits": True}]
        with self.assertRaises(RuntimeError) as raised:
            self._export(os.path.join(self.temp_root, "cookies.txt"))
        message = str(raised.exception)
        self.assertIn("Google Chrome", message)
        self.assertIn("não respondeu", message)
        self.assertIn("Exportar do navegador instalado", message)
        self.assertIn("cookies.txt", message)

    def test_headless_browser_that_never_opens_devtools_times_out(self):
        self.devtools_active_port = None
        self.next_process_options = [{}, {"never_exits": True}]
        with patch.object(cdp, "read_cookies_and_close") as read:
            with self.assertRaisesRegex(RuntimeError, "não conseguiu pegar a sessão"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self.assertTrue(self.processes[1].terminated)
        self._assert_profiles_removed()

    def test_headless_browser_that_dies_fails_fast(self):
        self.next_process_options = [{}, {"dies": True}]
        with patch.object(browser_login, "_HEADLESS_READ_TIMEOUT_SECONDS", 60), patch.object(
            cdp, "read_cookies_and_close"
        ) as read:
            started = time.monotonic()
            with self.assertRaisesRegex(RuntimeError, "não conseguiu pegar a sessão"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        self.assertLess(time.monotonic() - started, 10)
        read.assert_not_called()
        self._assert_profiles_removed()

    def test_browser_still_holding_the_profile_is_reported(self):
        # Um navegador que segue em segundo plano mantém a trava do perfil.
        original_launch = self._fake_launch

        def launch_and_keep_lock(args):
            process = original_launch(args)
            if "--headless=new" not in args:
                profile = next(arg for arg in args if arg.startswith("--user-data-dir=")).split("=", 1)[1]
                pathlib.Path(profile, "SingletonLock").write_text("", encoding="utf-8")
            return process

        with patch.object(browser_login, "_launch_browser", side_effect=launch_and_keep_lock), patch.object(
            cdp, "read_cookies_and_close"
        ) as read:
            with self.assertRaisesRegex(RuntimeError, "segundo plano"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self.assertEqual(len(self.launched), 1)
        self._assert_profiles_removed()

    def test_a_released_windows_lockfile_does_not_block_the_read(self):
        original_launch = self._fake_launch

        def launch_and_leave_lockfile(args):
            process = original_launch(args)
            if "--headless=new" not in args:
                profile = next(arg for arg in args if arg.startswith("--user-data-dir=")).split("=", 1)[1]
                pathlib.Path(profile, "lockfile").write_text("", encoding="utf-8")
            return process

        with patch.object(browser_login, "_launch_browser", side_effect=launch_and_leave_lockfile), patch.object(
            cdp, "read_cookies_and_close", return_value=_SESSION_COOKIES
        ):
            self._export(os.path.join(self.temp_root, "cookies.txt"))
        self.assertEqual(len(self.launched), 2)
        self._assert_profiles_removed()

    def test_a_lockfile_still_held_by_windows_blocks_the_read(self):
        original_launch = self._fake_launch
        real_remove = browser_login.os.remove

        def launch_and_leave_lockfile(args):
            process = original_launch(args)
            if "--headless=new" not in args:
                profile = next(arg for arg in args if arg.startswith("--user-data-dir=")).split("=", 1)[1]
                pathlib.Path(profile, "lockfile").write_text("", encoding="utf-8")
            return process

        def remove_held_lockfile(path):
            # No Windows, o lockfile de um navegador vivo não pode ser apagado.
            if os.path.basename(path) == "lockfile":
                raise PermissionError("arquivo em uso")
            real_remove(path)

        with patch.object(browser_login, "_launch_browser", side_effect=launch_and_leave_lockfile), patch.object(
            browser_login.os, "remove", side_effect=remove_held_lockfile
        ), patch.object(cdp, "read_cookies_and_close") as read:
            with self.assertRaisesRegex(RuntimeError, "segundo plano"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self.assertEqual(len(self.launched), 1)

    def test_cancel_closes_the_login_window_and_reads_nothing(self):
        session = browser_login.BrowserLoginSession()
        self.addCleanup(session.close)
        self.next_process_options = [{"never_exits": True}]

        def launch_then_cancel(args):
            process = self._fake_launch(args)
            original_wait = process.wait

            def wait(timeout=None):
                if not process.terminated:
                    session.cancel()  # o KeyTune fecha enquanto a pessoa está no navegador
                return original_wait(timeout)

            process.wait = wait
            return process

        with patch.object(browser_login, "_launch_browser", side_effect=launch_then_cancel):
            with self.assertRaises(browser_login.BrowserLoginCancelledError):
                session.wait_for_sign_in(1)
        self.assertTrue(self.processes[0].terminated)
        with patch.object(cdp, "read_cookies_and_close") as read:
            with self.assertRaises(browser_login.BrowserLoginCancelledError):
                session.export_cookies(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self.assertEqual(len(self.launched), 1)

    def test_login_timeout_closes_the_browser_and_skips_the_read(self):
        self.next_process_options = [{"never_exits": True}]
        with patch.object(cdp, "read_cookies_and_close") as read:
            with self.assertRaisesRegex(RuntimeError, "tempo para entrar"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self.assertTrue(self.processes[0].terminated)
        self._assert_profiles_removed()

    def test_browser_that_exits_right_away_is_reported(self):
        with patch.object(browser_login, "_EARLY_EXIT_SECONDS", 60.0), patch.object(
            cdp, "read_cookies_and_close"
        ) as read:
            with self.assertRaisesRegex(RuntimeError, "fechou logo ao abrir"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        read.assert_not_called()
        self._assert_profiles_removed()

    def test_browser_that_cannot_start_gives_a_translated_error(self):
        with patch.object(browser_login, "_launch_browser", side_effect=OSError("acesso negado")):
            with self.assertRaisesRegex(RuntimeError, "Não consegui abrir o Google Chrome"):
                self._export(os.path.join(self.temp_root, "cookies.txt"))
        self._assert_profiles_removed()

    def test_session_registers_its_profile_until_closed(self):
        session = browser_login.BrowserLoginSession()
        key = os.path.normcase(os.path.abspath(session.profile_dir))
        self.assertIn(key, browser_login._active_profile_dirs)
        # A limpeza de sobras, de outra thread, não toca num login em andamento.
        browser_login.cleanup_leftover_login_profiles()
        self.assertTrue(os.path.isdir(session.profile_dir))
        session.close()
        session.close()
        self.assertNotIn(key, browser_login._active_profile_dirs)
        self.assertFalse(os.path.exists(session.profile_dir))


class ProfileCleanupTests(unittest.TestCase):
    def setUp(self):
        self.temp_root = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(self.temp_root, ignore_errors=True))
        for active_patch in (
            patch.object(browser_login.tempfile, "gettempdir", return_value=self.temp_root),
            patch.object(browser_login, "_PROFILE_REMOVE_DELAY_SECONDS", 0.0),
        ):
            active_patch.start()
            self.addCleanup(active_patch.stop)

    def test_cleanup_removes_leftovers_but_keeps_an_active_login_and_other_folders(self):
        leftover = os.path.join(self.temp_root, "ytmusic_login_old")
        active = os.path.join(self.temp_root, "ytmusic_login_now")
        unrelated = os.path.join(self.temp_root, "outra_pasta")
        for folder in (leftover, active, unrelated):
            os.makedirs(os.path.join(folder, "Default"))
        with patch.object(
            browser_login, "_active_profile_dirs", {os.path.normcase(os.path.abspath(active))}
        ):
            removed = browser_login.cleanup_leftover_login_profiles()
        self.assertEqual(removed, 1)
        self.assertFalse(os.path.exists(leftover))
        self.assertTrue(os.path.exists(active))
        self.assertTrue(os.path.exists(unrelated))

    def test_profile_removal_retries_while_files_are_locked(self):
        profile = os.path.join(self.temp_root, "ytmusic_login_locked")
        os.makedirs(profile)
        real_rmtree = browser_login.shutil.rmtree
        attempts = []

        def flaky_rmtree(path, **kwargs):
            attempts.append(path)
            if len(attempts) < 3:
                raise PermissionError("arquivo em uso")
            real_rmtree(path, **kwargs)

        with patch.object(browser_login.shutil, "rmtree", side_effect=flaky_rmtree):
            self.assertTrue(browser_login._remove_profile_dir(profile))
        self.assertEqual(len(attempts), 3)
        self.assertFalse(os.path.exists(profile))


def _an_unused_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as temp_socket:
        temp_socket.bind(("127.0.0.1", 0))
        return int(temp_socket.getsockname()[1])


if __name__ == "__main__":
    unittest.main()
