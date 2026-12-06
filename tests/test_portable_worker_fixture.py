import io
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from player.plugins import portable_worker_fixture as worker


class PortableWorkerFixtureTests(unittest.TestCase):
    def test_only_expected_fixture_can_succeed(self):
        sent = io.BytesIO()
        received = io.BytesIO(worker._encode_frame(worker._CALL) + worker._encode_frame(worker._RESULT))
        self.assertEqual(worker._fixture_exchange(sent, received), worker._RESULT["value"])
        self.assertIn(b'fixture: no network', sent.getvalue())
        self.assertIn(worker._SOURCE, sent.getvalue())

    def test_capability_and_shape_enforced(self):
        for call in [
            dict(worker._CALL, id=True),
            dict(worker._CALL, method="html.select"),
            dict(worker._CALL, args={"method": "GET", "url": "https://not-a-fixture.example/"}),
            ["unexpected"],
        ]:
            with self.subTest(call=call), self.assertRaises(worker.FixtureFailed):
                worker._fixture_exchange(io.BytesIO(), io.BytesIO(worker._encode_frame(call)))

    def test_malformed_and_trailing_frames_fail_closed(self):
        accepted_call = worker._encode_frame(worker._CALL)
        accepted_result = worker._encode_frame(worker._RESULT)
        for received in [
            b'{"id":1,"id":2}\n', b'{"n":NaN}\n', b"\xff\n", b"{}",
            (b"x" * (worker._MAX_FRAME + 1)) + b"\n",
            accepted_call + accepted_result + b" ",
            accepted_call + b'{"type":"result","value":{}}\n',
        ]:
            with self.subTest(input=received[:25]), self.assertRaises(worker.FixtureFailed):
                worker._fixture_exchange(io.BytesIO(), io.BytesIO(received))

    def test_only_fixed_numeric_launcher_diagnostics_are_reported(self):
        self.assertEqual(
            worker._launcher_diagnostic(io.BytesIO(b"KTFS 14 5\r\n"), 125),
            "Isolated fixture failed at isolated process creation (code 0x00000005).",
        )
        self.assertEqual(
            worker._launcher_diagnostic(io.BytesIO(b"unexpected path or diagnostics"), 125),
            "Isolated fixture launcher exited with status 0x0000007d.",
        )

    def test_launcher_receives_only_profile_and_system_paths(self):
        profile = {"SystemRoot": r"C:\Windows", "LOCALAPPDATA": r"C:\Users\ci\AppData\Local"}
        self.assertEqual(
            worker._launcher_environment(dict(profile, CI_TOKEN="never inherited", PATH="not needed")),
            profile,
        )
        with self.assertRaises(worker.FixtureFailed):
            worker._launcher_environment({"SystemRoot": profile["SystemRoot"]})

    def test_missing_windows_launcher_fails_closed(self):
        with self.assertRaises(worker.FixtureFailed):
            worker.run_windows_fixture(Path("does-not-exist.exe"))


if __name__ == "__main__":
    unittest.main()
