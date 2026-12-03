"""Cliente mínimo do Chrome DevTools Protocol (CDP), sem dependências externas.

O app instalado não traz Playwright nem uma biblioteca de WebSocket, então aqui vai
só o necessário para ler os cookies de um navegador Chromium headless: abrir o
WebSocket na mão (handshake + frames mascarados) no endereço que o próprio navegador
anunciou, chamar ``Storage.getCookies`` e fechar com ``Browser.close``. Quem descobre o
endereço (pelo arquivo ``DevToolsActivePort`` do perfil) é ``browser_login``.

Nada aqui registra valores de cookie. As mensagens de erro são em inglês porque só
vão para o log.
"""
import base64
import json
import os
import socket
import struct
import time


class CDPError(RuntimeError):
    pass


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
            raise CDPError("The browser refused the DevTools connection (no WebSocket upgrade).")

    def _read_until(self, marker):
        while marker not in self._buffer:
            chunk = self._sock.recv(4096)
            if not chunk:
                raise CDPError("The DevTools connection dropped during the handshake.")
            self._buffer += chunk
        head, _sep, rest = self._buffer.partition(marker)
        self._buffer = rest
        return head + marker

    def _recv_exact(self, n):
        while len(self._buffer) < n:
            chunk = self._sock.recv(65536)
            if not chunk:
                raise CDPError("The DevTools connection dropped while reading.")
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
                raise CDPError("The browser closed the DevTools connection.")
            if opcode in (0x9, 0xA):  # ping/pong: ignora
                continue
            return payload.decode("utf-8", "replace")

    def close(self):
        try:
            self._sock.close()
        except OSError:
            pass


def read_cookies_and_close(port, path, *, timeout_seconds=30, is_alive=None):
    """Lê todos os cookies do navegador em ``ws://127.0.0.1:{port}{path}`` e o fecha.

    Devolve a lista de cookies do CDP (name, value, domain, path, secure, httpOnly,
    expires); filtrar é com quem chama. Depois da leitura, pede ``Browser.close``.
    ``is_alive``, se dado, é consultado enquanto espera: se o navegador morrer, a
    leitura falha na hora em vez de esperar o prazo. Levanta ``CDPError``.
    """
    deadline = time.monotonic() + max(2, float(timeout_seconds))
    try:
        ws = _WebSocket("127.0.0.1", int(port), str(path), timeout=max(2, min(10, float(timeout_seconds))))
    except CDPError:
        raise
    except OSError as exc:
        raise CDPError(f"Could not connect to DevTools: {exc}") from exc
    try:
        try:
            ws.send_text(json.dumps({"id": 1, "method": "Storage.getCookies"}))
            cookies = None
            while time.monotonic() < deadline:
                if is_alive is not None and not is_alive():
                    raise CDPError("The browser exited before answering Storage.getCookies.")
                message = json.loads(ws.recv_text())
                if message.get("id") == 1:
                    if "error" in message:
                        raise CDPError("The browser refused Storage.getCookies.")
                    cookies = (message.get("result") or {}).get("cookies") or []
                    break
            if cookies is None:
                # Sem resposta a tempo não é o mesmo que "nenhum cookie".
                raise CDPError("The browser did not answer Storage.getCookies in time.")
        except CDPError:
            raise
        except (OSError, ValueError) as exc:
            # socket.timeout (OSError) ou JSON inválido/truncado viram CDPError.
            raise CDPError(f"Reading cookies over DevTools failed: {exc}") from exc
        try:
            ws.send_text(json.dumps({"id": 2, "method": "Browser.close"}))
        except Exception:
            pass
        return cookies
    finally:
        ws.close()
