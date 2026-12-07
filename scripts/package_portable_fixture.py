"""Build the repository's fixed offline portable-plugin fixture, without publishing it."""

from argparse import ArgumentParser
import hashlib
from io import BytesIO
from pathlib import Path
from zipfile import ZIP_STORED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "examples" / "plugins" / "portable-source"


def build_fixture():
    result = BytesIO()
    with ZipFile(result, "w") as archive:
        for name, path in (
            ("keytune-plugin.json", SOURCE / "keytune-plugin.preview.json"),
            ("plugin.mjs", SOURCE / "plugin.mjs"),
        ):
            # The ZIP timestamp, attributes, and text bytes do not depend on the OS.
            entry = ZipInfo(name)
            entry.create_system = 3
            entry.external_attr = 0o100644 << 16
            content = path.read_text(encoding="utf-8").encode("utf-8")
            archive.writestr(entry, content, compress_type=ZIP_STORED)
    return result.getvalue()


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    payload = build_fixture()
    with args.output.open("xb") as destination:
        destination.write(payload)
    print(hashlib.sha256(payload).hexdigest())


if __name__ == "__main__":
    main()
