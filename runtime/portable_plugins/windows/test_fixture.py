"""Run the trusted launcher from a Windows staging directory (see README)."""
import argparse
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "src"))
from player.plugins.portable_worker_fixture import run_windows_fixture, run_windows_view_fixture

parser = argparse.ArgumentParser()
parser.add_argument("launcher", type=Path)
args = parser.parse_args()
assert run_windows_fixture(args.launcher) == {"body": "fixture: no network"}
assert run_windows_view_fixture(args.launcher)["title"] == "Canção"
print("Windows isolated source and view fixtures passed.")
