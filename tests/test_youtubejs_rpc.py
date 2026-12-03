"""O protocolo do worker Node de verdade (lib/rpc.mjs): ids, pistas e tempo de cada pedido."""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import sys
import threading
import time
import unittest


PROJECT_ROOT = pathlib.Path(__file__).resolve().parents[1]
PROBE = PROJECT_ROOT / "tests" / "fixtures" / "rpc_probe.mjs"
RESULT_PREFIX = "KEYTUNE_YOUTUBEJS_RESULT="


@unittest.skipUnless(shutil.which("node"), "precisa do Node.js")
class RpcProtocolTests(unittest.TestCase):
    def setUp(self):
        self.process = subprocess.Popen(
            [shutil.which("node"), str(PROBE)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
        )
        self.answers = []
        self.lines = []
        self.started = time.monotonic()
        threading.Thread(target=self._read, daemon=True).start()
        self.addCleanup(self._stop)

    def _stop(self):
        self.process.kill()
        self.process.wait()
        self.process.stdin.close()
        self.process.stdout.close()

    def _read(self):
        for line in self.process.stdout:
            if line.startswith(RESULT_PREFIX):
                answer = json.loads(line[len(RESULT_PREFIX):])
                answer["at"] = time.monotonic() - self.started
                self.answers.append(answer)
            else:
                self.lines.append(line.strip())

    def send(self, request_id, action, **fields):
        self.process.stdin.write(json.dumps({"id": request_id, "action": action, **fields}) + "\n")
        self.process.stdin.flush()

    # Generoso de propósito: o primeiro Node do Windows no CI pode levar vários segundos só para
    # abrir (o antivírus confere o node.exe). A espera acaba assim que as respostas chegam, e os
    # testes de tempo comparam os instantes das respostas, não este prazo.
    def wait_for(self, count, timeout=30):
        deadline = time.monotonic() + timeout
        while len(self.answers) < count and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertGreaterEqual(len(self.answers), count, self.lines)
        return {answer["id"]: answer for answer in self.answers}

    def test_every_answer_carries_the_id_of_its_request(self):
        self.send(7, "fast", value="a")
        self.send(8, "boom")

        answers = self.wait_for(2)

        self.assertEqual(answers[7]["value"], "a")
        self.assertIn("falhou de propósito", answers[8]["error"])

    def test_an_unknown_action_is_an_error_not_a_crash(self):
        self.send(1, "nao_existe")
        self.send(2, "fast", value="ainda vivo")

        answers = self.wait_for(2)

        self.assertIn("Ação desconhecida", answers[1]["error"])
        self.assertEqual(answers[2]["value"], "ainda vivo")

    def test_a_request_without_a_lane_does_not_wait_for_a_slow_one(self):
        self.send(1, "slow", value="lento")
        self.send(2, "stray")

        answers = self.wait_for(2)

        self.assertLess(answers[2]["at"], answers[1]["at"])

    def test_requests_in_one_lane_keep_their_order(self):
        self.send(1, "slow", value="primeiro")
        self.send(2, "fast", value="segundo")

        answers = self.wait_for(2)

        self.assertLess(answers[1]["at"], answers[2]["at"])

    def test_a_handler_that_never_answers_gives_up_and_frees_its_lane(self):
        self.send(1, "hang")
        self.send(2, "fast", value="depois")

        answers = self.wait_for(2)

        self.assertIn("demorou demais", answers[1]["error"])
        self.assertEqual(answers[2]["value"], "depois")

    def test_a_request_that_waited_too_long_in_its_lane_is_refused_without_running(self):
        for request_id in range(1, 6):
            self.send(request_id, "slow", value=request_id)

        answers = self.wait_for(5)

        self.assertEqual(answers[1]["value"], 1)
        self.assertIn("ocupado", answers[5]["error"])

    def test_a_live_link_gives_the_video_id(self):
        script = (
            "import('./src/player/youtube_music/youtubejs/lib/text.mjs')"
            ".then((text) => console.log(text.videoIdFrom('https://www.youtube.com/live/jfKfPfyJRdk?si=x')))"
        )
        completed = subprocess.run(
            [shutil.which("node"), "-e", script], cwd=PROJECT_ROOT, capture_output=True, text=True, timeout=20
        )

        self.assertEqual(completed.stdout.strip(), "jfKfPfyJRdk")

    def test_a_stray_rejection_does_not_take_the_process_down(self):
        self.send(1, "stray")
        answers = self.wait_for(1)
        self.send(2, "fast", value="vivo")
        answers = self.wait_for(2)

        self.assertEqual(answers[1]["value"], "continua de pé")
        self.assertEqual(answers[2]["value"], "vivo")
        self.assertIsNone(self.process.poll())


if __name__ == "__main__":
    unittest.main()
