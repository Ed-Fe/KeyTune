"""Synthetic local tests for the standalone proof. Never supply an external plugin."""
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import threading
import unittest
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[2]
EXAMPLE = ROOT / "examples/plugins/portable-source"
SAMPLE = (EXAMPLE / "plugin.mjs").read_bytes()
HTML = (EXAMPLE / "fixtures/search.html").read_text(encoding="utf-8")
LISTING = (EXAMPLE / "fixtures/browse.json").read_text(encoding="utf-8")
SPEC = importlib.util.spec_from_file_location("fixture_demo", EXAMPLE / "demo.py")
DEMO = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(DEMO)
RUNNER = Path(sys.argv.pop(1)).resolve()
ERROR = {"type": "error", "code": "plugin_failed"}
MAX_FRAME = 512 * 1024 + 128


def entry(expression):
    return f"""export const createPlugin = (api) => ({{
        sources: {{archive: {{async search(a) {{ {expression} }} }} }}
    }});""".encode()


def fixture(method, args):
    if method == "http.request" and args.get("method") == "GET":
        address = urlsplit(args["url"])
        if address.scheme == "https" and address.netloc == "archive.example":
            if address.path == "/search":
                return HTML
            if address.path == "/category":
                return LISTING
    if method == "html.select" and args.get("html") == HTML:
        parser = DEMO.LinkParser("a.media-card", "a[data-next]", "data-id")
        parser.feed(HTML)
        parser.close()
        if args.get("selector") == "a.media-card":
            return [{"title": x["title"], "link": x["url"]} for x in parser.items]
        if args.get("selector") == "a[data-next]":
            return [{"link": parser.next}] if parser.next else []
    raise ValueError("Not a registered fixture")


def execute(source, operation="search", args=None, *, wrong_id=False, silent=False):
    invocation = {"source": "archive", "operation": operation, "args": args or {"query": "música"}}
    calls = []
    frames = []
    timed_out = threading.Event()
    with subprocess.Popen([str(RUNNER)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        def kill():
            timed_out.set()
            proc.kill()
        timer = threading.Timer(4.0, kill)
        timer.start()
        try:
            proc.stdin.write(str(len(source)).encode() + b"\n" + source + b"\n")
            proc.stdin.write(json.dumps(invocation).encode() + b"\n")
            proc.stdin.flush()
            while True:
                line = proc.stdout.readline(MAX_FRAME)
                if not line:
                    break
                if len(line) == MAX_FRAME:
                    raise RuntimeError("Invalid oversized runner frame")
                frame = json.loads(line)
                if frame["type"] != "call":
                    frames.append(frame)
                    continue
                calls.append(frame)
                if silent:
                    continue
                try:
                    value = fixture(frame["method"], frame["args"])
                    if frame["method"] == "http.request":
                        value = {"status": 200, "body": value}
                    reply = {"id": frame["id"] + bool(wrong_id), "ok": True, "value": value}
                except ValueError:
                    reply = {"id": frame["id"], "ok": False}
                proc.stdin.write(json.dumps(reply, ensure_ascii=False).encode("utf-8") + b"\n")
                proc.stdin.flush()
            status = proc.wait()
            return status, frames, calls, timed_out.is_set()
        finally:
            timer.cancel()
            if proc.poll() is None:
                proc.kill()


def execute_view(source, state=None):
    request = json.dumps({"mode": "view", "input": state or {}}, ensure_ascii=False).encode("utf-8")
    return subprocess.run([str(RUNNER)], input=str(len(source)).encode() + b"\n" +
                          source + b"\n" + request + b"\n",
                          capture_output=True, timeout=4, check=False)


class RunnerProof(unittest.TestCase):
    def test_shared_render_state_and_no_host_apis(self):
        result = execute_view(b"""export function render({values}) {
            return {version:1,id:'fixture',title:values.title,controls:[
                {id:'result',kind:'label',label:typeof fetch + '/' + typeof require}
            ]};
        }""", {"event": None, "values": {"title": "Canção"}})
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), {"type": "result", "value": {
            "version": 1, "id": "fixture", "title": "Canção", "controls": [
                {"id": "result", "kind": "label", "label": "undefined/undefined"}]}})

    def test_view_disallows_async_imports_and_oversized_results(self):
        for source in (
            b"export async function render(){return {};}",
            b"import {x} from './other'; export function render(){return x;}",
            b"export function render(){return {x:'x'.repeat(33000)};}",
        ):
            with self.subTest(source=source):
                result = execute_view(source)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(json.loads(result.stdout), ERROR)

    def test_search_and_browse_real_entry_module(self):
        search = execute(SAMPLE)
        browse = execute(SAMPLE, "browse", {"categoryId": "history"})
        for status, frames, calls, timeout in (search, browse):
            self.assertEqual(status, 0)
            self.assertFalse(timeout)
            self.assertEqual([x["type"] for x in frames], ["result"])
            self.assertTrue(calls)
            self.assertEqual([item["id"] for item in frames[0]["value"]["items"]], ["lecture-01", "lecture-02"])
        self.assertEqual(search[1], browse[1])
        self.assertEqual([call["method"] for call in search[2]], ["http.request", "html.select", "html.select"])

    def test_no_platform_capabilities_beyond_explicit_host_calls(self):
        source = entry("""return {browser: typeof fetch, node: typeof process,
            file: typeof require, os: typeof os, std: typeof std, timer: typeof setTimeout};""")
        status, result, calls, timeout = execute(source)
        self.assertEqual(status, 0)
        self.assertFalse(timeout)
        self.assertFalse(calls)
        self.assertTrue(all(value == "undefined" for value in result[0]["value"].values()))

    def test_static_and_dynamic_imports_are_denied(self):
        for source in (b'import * as os from "os";\n' + SAMPLE,
                       entry('await import("os"); return {};')):
            with self.subTest(source=source[:20]):
                self.assertEqual(execute(source), (1, [ERROR], [], False))

    def test_execution_budget_and_unresolved_promise(self):
        for source in (entry("for (;;) {};"), entry("return new Promise(() => {});"),
                       entry("return {x: 'x'.repeat(32 * 1024 * 1024)};")):
            with self.subTest(source=source[-50:]):
                self.assertEqual(execute(source), (1, [ERROR], [], False))

    def test_no_inherited_exports_and_no_raw_exception_in_protocol(self):
        caught = execute(entry('throw new Error("secret source data");'))
        self.assertEqual(caught, (1, [ERROR], [], False))
        source = b'export const createPlugin = () => ({sources:{archive:Object.create({search(){return {}}})}});'
        self.assertEqual(execute(source), (1, [ERROR], [], False))

    def test_unmatched_host_reply_fails_even_when_guest_catches_error(self):
        source = entry('try { await api.http.request({url:"https://archive.example/search",method:"GET"}); } catch (_) {} return {};')
        status, frames, calls, timeout = execute(source, wrong_id=True)
        self.assertEqual((status, frames, timeout), (1, [ERROR], False))
        self.assertEqual(len(calls), 1)

    def test_independent_watchdog_kills_stalled_rpc(self):
        status, frames, calls, timeout = execute(SAMPLE, silent=True)
        self.assertTrue(timeout)
        self.assertNotEqual(status, 0)
        self.assertFalse(frames)
        self.assertEqual(len(calls), 1)

    def test_call_quota(self):
        source = entry('for(let i=0;i<33;i++) await api.http.request({url:"https://archive.example/search",method:"GET"}); return {};')
        status, frames, calls, timeout = execute(source)
        self.assertEqual((status, frames, timeout), (1, [ERROR], False))
        self.assertEqual(len(calls), 32)


if __name__ == "__main__":
    unittest.main(verbosity=2)
