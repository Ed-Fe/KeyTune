"""Cliente mínimo do Chrome DevTools Protocol (CDP), sem dependências externas.

O app instalado não traz Playwright nem uma biblioteca de WebSocket, então aqui vai
só o necessário para ler os cookies de um navegador Chromium headless: descobrir a
URL do WebSocket pelo endpoint HTTP ``/json/version``, abrir o WebSocket na mão
(handshake + frames mascarados), chamar ``Storage.getCookies`` e fechar com
``Browser.close``. Serve para Edge, Chrome e Brave.

Nada aqui registra valores de cookie; só nomes/contagens cabem em log, e isso fica a
cargo de quem chama.
"""
import base64
import json
import os
import socket
import struct
import time
import urllib.request


class CDPError(RuntimeError):
    pass


def _ws_debugger_url(port, deadline):
    """Pergunta ao navegador (endpoint HTTP) a URL do WebSocket do navegador."""
    url = f"http://127.0.0.1:{int(port)}/json/version"
    last_error = None
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=2) as response:
                data = json.loads(response.read().decode("utf-8", "replace"))
            ws_url = str(data.get("webSocketDebuggerUrl") or "").strip()
            if ws_url:
                return ws_url
        except Exception as exc:  # o navegador ainda está subindo
            last_error = exc
        time.sleep(0.3)
    raise CDPError(f"O navegador não abriu a porta de depuração a tempo. {last_error or ''}".strip())


def _parse_ws_url(ws_url):
    rest = ws_url.split("://", 1)[-1]
    host_port, _slash, path = rest.partition("/")
    host, _colon, port = host_port.partition(":")
    return host or "127.0.0.1", int(port or 80), "/" + path


class _WebSocket:
    """WebSocket cliente mínimo (RFC 6455) sobre um socket, só com frames de texto."""

    def __init__(self, host, port, path, timeout=10):
        self._sock = socket.create_connection((host, port), timeout=timeout)
        self._sock.settimeout(timeout)
        self._buffer = b""
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        handshake = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {host}:{port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self._sock.sendall(handshake.encode("ascii"))
        response = self._read_until(b"\r\n\r\n")
        if b" 101 " not in response.split(b"\r\n", 1)[0]:
            raise CDPError("O navegador recusou a conexão de depuração (sem upgrade para WebSocket).")

    def _read_until(self, marker):
        while marker not in self._buffer:
            chunk = self._sock.recv(4096)
            if not chunk:
                raise CDPError("A conexão de depuração caiu durante o handshake.")
            self._buffer += chunk
        head, _sep, rest = self._buffer.partition(marker)
        self._buffer = rest
        return head + marker

    def _recv_exact(self, n):
        while len(self._buffer) < n:
            chunk = self._sock.recv(65536)
            if not chunk:
                raise CDPError("A conexão de depuração caiu durante a leitura.")
            self._buffer += chunk
        data, self._buffer = self._buffer[:n], self._buffer[n:]
        return data

    def send_text(self, text):
        payload = text.encode("utf-8")
        header = bytearray([0x81])  # FIN + opcode texto
        length = len(payload)
        mask = os.urandom(4)
        if length < 126:
            header.append(0x80 | length)
        elif length < 65536:
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        header += mask
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self._sock.sendall(bytes(header) + masked)

    def recv_text(self):
        while True:
            first_two = self._recv_exact(2)
            opcode = first_two[0] & 0x0F
            masked = bool(first_two[1] & 0x80)
            length = first_two[1] & 0x7F
            if length == 126:
                length = struct.unpack(">H", self._recv_exact(2))[0]
            elif length == 127:
                length = struct.unpack(">Q", self._recv_exact(8))[0]
            mask = self._recv_exact(4) if masked else b""
            payload = self._recv_exact(length) if length else b""
            if masked and payload:
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
            if opcode == 0x8:  # close
                raise CDPError("O navegador fechou a conexão de depuração.")
            if opcode in (0x9, 0xA):  # ping/pong: ignora
                continue
            return payload.decode("utf-8", "replace")

    def close(self):
        try:
            self._sock.close()
        except OSError:
            pass


def read_youtube_cookies(port, *, timeout_seconds=30, close_after=True):
    """Conecta no navegador e devolve a lista de cookies (dicts do CDP).

    Cada cookie tem name, value, domain, path, secure, httpOnly, expires. Com
    ``close_after`` (padrão), fecha o navegador com ``Browser.close`` ao final;
    passe ``close_after=False`` para só ler, deixando o navegador aberto (útil
    para consultar repetidamente enquanto a pessoa faz o login). Levanta
    ``CDPError`` em caso de falha.
    """
    deadline = time.monotonic() + max(5, int(timeout_seconds))
    ws_url = _ws_debugger_url(port, deadline)
    host, ws_port, path = _parse_ws_url(ws_url)
    ws = _WebSocket(host, ws_port, path, timeout=max(2, int(timeout_seconds)))
    try:
        try:
            ws.send_text(json.dumps({"id": 1, "method": "Storage.getCookies"}))
            cookies = []
            while time.monotonic() < deadline:
                message = json.loads(ws.recv_text())
                if message.get("id") == 1:
                    if "error" in message:
                        raise CDPError("O navegador recusou o Storage.getCookies.")
                    cookies = (message.get("result") or {}).get("cookies") or []
                    break
        except CDPError:
            raise
        except (OSError, ValueError) as exc:
            # socket.timeout (OSError) ou JSON inválido/truncado viram CDPError, para quem
            # chama só precisar tratar CDPError (como promete a docstring).
            raise CDPError(f"Falha lendo os cookies pelo DevTools: {exc}") from exc
        if close_after:
            try:
                ws.send_text(json.dumps({"id": 2, "method": "Browser.close"}))
            except Exception:
                pass
        return cookies
    finally:
        ws.close()


def close_browser(port, *, timeout_seconds=5):
    """Pede ao navegador para fechar (``Browser.close``). Silencioso se já caiu."""
    deadline = time.monotonic() + max(2, int(timeout_seconds))
    try:
        ws_url = _ws_debugger_url(port, deadline)
        host, ws_port, path = _parse_ws_url(ws_url)
        ws = _WebSocket(host, ws_port, path, timeout=max(2, int(timeout_seconds)))
    except CDPError:
        return
    try:
        ws.send_text(json.dumps({"id": 1, "method": "Browser.close"}))
    finally:
        ws.close()
